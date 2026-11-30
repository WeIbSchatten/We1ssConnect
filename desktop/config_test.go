package main

import (
	"encoding/json"
	"reflect"
	"strings"
	"testing"

	"github.com/xtls/xray-core/infra/conf/serial"
)

// The shared code's phone config: a TUN inbound and the rule that sends its DNS to dns-out.
const phoneJSON = `{
  "inbounds": [{"tag": "tun-in", "protocol": "tun", "settings": {"name": "phone"}}],
  "outbounds": [{"tag": "proxy", "protocol": "freedom"}, {"tag": "direct", "protocol": "freedom"},
    {"tag": "dns-out", "protocol": "dns"}],
  "routing": {"rules": [{"type": "field", "inboundTag": ["tun-in"], "port": "53", "outboundTag": "dns-out"}]}
}`

func build(t *testing.T, opt configOptions) map[string]any {
	t.Helper()
	out, err := desktopConfig(phoneJSON, "/geo", opt)
	if err != nil {
		t.Fatalf("desktopConfig: %v", err)
	}
	var c map[string]any
	if err := json.Unmarshal([]byte(out), &c); err != nil {
		t.Fatal(err)
	}
	return c
}

func inbounds(t *testing.T, c map[string]any) []map[string]any {
	t.Helper()
	var list []map[string]any
	for _, in := range c["inbounds"].([]any) {
		list = append(list, in.(map[string]any))
	}
	return list
}

func tunOf(t *testing.T, c map[string]any) map[string]any {
	t.Helper()
	in := inbounds(t, c)
	if len(in) != 1 || in[0]["protocol"] != "tun" || in[0]["tag"] != "tun-in" {
		t.Fatalf("want one tun inbound tagged tun-in, got %v", in)
	}
	return in[0]["settings"].(map[string]any)
}

func strs(v any) []string {
	var out []string
	for _, s := range v.([]any) {
		out = append(out, s.(string))
	}
	return out
}

func TestProxyModeKeepsSocksAndHTTP(t *testing.T) {
	in := inbounds(t, build(t, configOptions{Mode: "proxy", GOOS: "windows"}))
	if len(in) != 2 || in[0]["protocol"] != "socks" || in[0]["port"] != float64(10808) ||
		in[1]["protocol"] != "http" || in[1]["port"] != float64(10809) {
		t.Fatalf("proxy inbounds = %v", in)
	}
}

func TestVPNModeHasOneTunInbound(t *testing.T) {
	s := tunOf(t, build(t, configOptions{Mode: "vpn", GOOS: "linux"}))
	if got := strs(s["gateway"]); !reflect.DeepEqual(got, []string{"172.19.0.1/30"}) {
		t.Errorf("gateway = %v", got)
	}
	if got := strs(s["dns"]); !reflect.DeepEqual(got, []string{"172.19.0.2"}) {
		t.Errorf("dns = %v", got)
	}
	if got := strs(s["autoSystemRoutingTable"]); !reflect.DeepEqual(got, []string{"0.0.0.0/0"}) {
		t.Errorf("routes = %v", got)
	}
}

func TestVPNModeRoutesIPv6OnlyWhenOn(t *testing.T) {
	s := tunOf(t, build(t, configOptions{Mode: "vpn", GOOS: "linux", IPv6: true}))
	if got := strs(s["gateway"]); !reflect.DeepEqual(got, []string{"172.19.0.1/30", "fdfe:dcba:9876::1/126"}) {
		t.Errorf("gateway = %v", got)
	}
	if got := strs(s["autoSystemRoutingTable"]); !reflect.DeepEqual(got, []string{"0.0.0.0/0", "::/0"}) {
		t.Errorf("routes = %v", got)
	}
}

func TestWindowsVPNModeBlocksDNSLeaks(t *testing.T) {
	cases := []struct {
		ipv6 bool
		want []string
	}{
		{false, []string{"dns", "misconfigtun"}},
		{true, []string{"dns"}},
	}
	for _, tc := range cases {
		s := tunOf(t, build(t, configOptions{Mode: "vpn", GOOS: "windows", IPv6: tc.ipv6}))
		if got := strs(s["autoSystemWfpBlockLeak"]); !reflect.DeepEqual(got, tc.want) {
			t.Errorf("ipv6=%v: wfp = %v, want %v", tc.ipv6, got, tc.want)
		}
		if _, ok := s["autoSystemDnsToGateway"]; ok {
			t.Errorf("ipv6=%v: autoSystemDnsToGateway is Linux only", tc.ipv6)
		}
	}
}

func TestLinuxVPNModeTakesOverDNSOnlyWithResolved(t *testing.T) {
	for _, resolved := range []bool{true, false} {
		s := tunOf(t, build(t, configOptions{Mode: "vpn", GOOS: "linux", ResolvedDNS: resolved}))
		got, _ := s["autoSystemDnsToGateway"].(bool)
		if got != resolved {
			t.Errorf("resolved=%v: autoSystemDnsToGateway = %v", resolved, got)
		}
		if _, ok := s["autoSystemWfpBlockLeak"]; ok {
			t.Errorf("resolved=%v: WFP is Windows only", resolved)
		}
	}
}

func TestVPNConfigPassesXraysOwnCheck(t *testing.T) {
	for _, goos := range []string{"windows", "linux"} {
		out, err := desktopConfig(phoneJSON, "/geo", configOptions{Mode: "vpn", GOOS: goos, IPv6: true, ResolvedDNS: true})
		if err != nil {
			t.Fatal(err)
		}
		if _, err := serial.LoadJSONConfig(strings.NewReader(out)); err != nil {
			t.Errorf("%s: Xray rejects the config: %v", goos, err)
		}
	}
}

func TestBlackholeConfigKeepsTheTunAndDropsEverything(t *testing.T) {
	vpn, err := desktopConfig(phoneJSON, "/geo", configOptions{Mode: "vpn", GOOS: "windows"})
	if err != nil {
		t.Fatal(err)
	}
	out, err := blackholeConfig(vpn)
	if err != nil {
		t.Fatal(err)
	}
	var c map[string]any
	if err := json.Unmarshal([]byte(out), &c); err != nil {
		t.Fatal(err)
	}
	before := tunOf(t, build(t, configOptions{Mode: "vpn", GOOS: "windows"}))
	if after := tunOf(t, c); !reflect.DeepEqual(after, before) {
		t.Errorf("tun settings changed: %v", after)
	}
	outs := c["outbounds"].([]any)
	if len(outs) != 1 || outs[0].(map[string]any)["protocol"] != "blackhole" {
		t.Errorf("outbounds = %v", outs)
	}
	if r, ok := c["routing"]; ok {
		t.Errorf("routing kept: %v", r)
	}
}

func TestIPv6FollowsTheSharedDNSQueryStrategy(t *testing.T) {
	cases := map[string]bool{
		`{"dns":{"queryStrategy":"UseIP"}}`:   true,
		`{"dns":{"queryStrategy":"UseIPv4"}}`: false,
		`{"outbounds":[]}`:                    false,
	}
	for phone, want := range cases {
		if got := wantsIPv6(phone); got != want {
			t.Errorf("%s: wantsIPv6 = %v, want %v", phone, got, want)
		}
	}
}
