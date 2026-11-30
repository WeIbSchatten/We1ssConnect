package main

import (
	"encoding/json"
	"errors"
)

// Local ports the system proxy points at.
const (
	socksPort = 10808
	httpPort  = 10809
)

// The TUN's addresses in VPN mode. Its DNS is the gateway plus one, which Xray's
// Linux DNS takeover hands to the system resolver and Windows' WFP rule requires.
const (
	tunGateway4 = "172.19.0.1/30"
	tunGateway6 = "fdfe:dcba:9876::1/126"
	tunDNS      = "172.19.0.2"
	tunName     = "We1ssConnect"
)

type configOptions struct {
	Mode        string // "proxy" or "vpn"
	GOOS        string
	IPv6        bool
	ResolvedDNS bool // Linux: systemd-resolved manages DNS, so Xray may take it over
}

// desktopConfig turns the config the shared code builds for the phone (TUN inbound) into one
// for the desktop: SOCKS and HTTP on localhost for the system proxy, or a system-wide TUN.
func desktopConfig(phoneJSON, geoDir string, opt configOptions) (string, error) {
	var c map[string]any
	if err := json.Unmarshal([]byte(phoneJSON), &c); err != nil {
		return "", err
	}
	if _, ok := c["outbounds"]; !ok {
		return "", errors.New("config has no outbounds")
	}
	// "tun-in" keeps the tag the shared routing rules refer to.
	if opt.Mode == "vpn" {
		c["inbounds"] = []any{map[string]any{"tag": "tun-in", "protocol": "tun", "port": 0, "settings": tunSettings(opt)}}
	} else {
		sniffing := map[string]any{"enabled": true, "destOverride": []string{"http", "tls", "quic"}, "routeOnly": true}
		c["inbounds"] = []any{
			map[string]any{
				"tag": "tun-in", "protocol": "socks", "listen": "127.0.0.1", "port": socksPort,
				"settings": map[string]any{"udp": true, "auth": "noauth"}, "sniffing": sniffing,
			},
			map[string]any{
				"tag": "http-in", "protocol": "http", "listen": "127.0.0.1", "port": httpPort, "sniffing": sniffing,
			},
		}
	}
	c["env"] = map[string]any{"xray.location.asset": geoDir}
	out, err := json.Marshal(c)
	return string(out), err
}

func tunSettings(opt configOptions) map[string]any {
	gateway := []string{tunGateway4}
	routes := []string{"0.0.0.0/0"}
	if opt.IPv6 {
		gateway = append(gateway, tunGateway6)
		routes = append(routes, "::/0")
	}
	s := map[string]any{
		"name": tunName, "mtu": 1500, "gateway": gateway, "dns": []string{tunDNS},
		"autoSystemRoutingTable": routes,
	}
	switch opt.GOOS {
	case "windows":
		// Without IPv6 routes into the TUN, "misconfigtun" stops IPv6 from going around it.
		leak := []string{"dns"}
		if !opt.IPv6 {
			leak = append(leak, "misconfigtun")
		}
		s["autoSystemWfpBlockLeak"] = leak
	case "linux":
		if opt.ResolvedDNS {
			s["autoSystemDnsToGateway"] = true
		}
	}
	return s
}

// blackholeConfig keeps a VPN config's TUN, and with it the routes, while every packet is
// dropped: the kill switch holds the line when the real config cannot start.
func blackholeConfig(vpnJSON string) (string, error) {
	var c map[string]any
	if err := json.Unmarshal([]byte(vpnJSON), &c); err != nil {
		return "", err
	}
	keep := map[string]any{
		"inbounds":  c["inbounds"],
		"outbounds": []any{map[string]any{"tag": "block", "protocol": "blackhole"}},
	}
	if env, ok := c["env"]; ok {
		keep["env"] = env
	}
	out, err := json.Marshal(keep)
	return string(out), err
}
