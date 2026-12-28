package helper

import (
	"errors"
	"fmt"
	"net"
	"os"
	"strings"

	"github.com/vishvananda/netlink"
	"golang.org/x/sys/unix"
)

// dnsTable is the number of the routing table and of the rules that lead port 53 into the tunnel.
const dnsTable = 10053

// takeSystemDNS leads every DNS query into the tunnel, whoever sends it and whatever server it
// names. Xray hands systemd-resolved over, but a server in resolv.conf is asked directly, and one in
// the local network, such as a router, has a route of its own past the tunnel. Sockets bound to a
// network card, as those of Xray are, do not match the tunnel's route and stay outside.
func takeSystemDNS(address string) (func(), error) {
	// What a killed helper left.
	dropDNSRules()
	link, err := linkWith(address)
	if err != nil {
		return nil, err
	}
	setting := "/proc/sys/net/%s/conf/" + link.Attrs().Name + "/%s"
	// The answers come from the address of the real server, which a strict check expects elsewhere.
	if err := os.WriteFile(fmt.Sprintf(setting, "ipv4", "rp_filter"), []byte("2"), 0); err != nil {
		return nil, err
	}
	if err := leadDNSInto(link, netlink.FAMILY_V4, "0.0.0.0/0"); err != nil {
		dropDNSRules()
		return nil, err
	}
	// Without IPv6 in the system there is nothing to lead.
	if off, err := os.ReadFile(fmt.Sprintf(setting, "ipv6", "disable_ipv6")); err == nil && strings.TrimSpace(string(off)) == "0" {
		if err := leadDNSInto(link, netlink.FAMILY_V6, "::/0"); err != nil {
			dropDNSRules()
			return nil, err
		}
	}
	return dropDNSRules, nil
}

// renewDNS: the route goes away with its tunnel, and a reconnect makes a new one.
const renewDNS = true

func linkWith(address string) (netlink.Link, error) {
	links, err := netlink.LinkList()
	if err != nil {
		return nil, err
	}
	for _, link := range links {
		addresses, _ := netlink.AddrList(link, netlink.FAMILY_V4)
		for _, a := range addresses {
			if a.IP.String() == address {
				return link, nil
			}
		}
	}
	return nil, errors.New("no tunnel with the address " + address)
}

func leadDNSInto(link netlink.Link, family int, everything string) error {
	_, all, _ := net.ParseCIDR(everything)
	route := netlink.Route{LinkIndex: link.Attrs().Index, Dst: all, Table: dnsTable, Scope: netlink.SCOPE_LINK}
	if family == netlink.FAMILY_V6 {
		route.Scope = netlink.SCOPE_UNIVERSE
	}
	if err := netlink.RouteReplace(&route); err != nil {
		return fmt.Errorf("the route for DNS: %w", err)
	}
	for _, rule := range dnsRules(family) {
		if err := netlink.RuleAdd(rule); err != nil && !errors.Is(err, unix.EEXIST) {
			return fmt.Errorf("the rule for DNS: %w", err)
		}
	}
	return nil
}

func dnsRules(family int) []*netlink.Rule {
	var rules []*netlink.Rule
	for _, protocol := range []int{unix.IPPROTO_UDP, unix.IPPROTO_TCP} {
		rule := netlink.NewRule()
		rule.Family, rule.Table, rule.Priority = family, dnsTable, dnsTable
		rule.IPProto, rule.Dport = protocol, netlink.NewRulePortRange(53, 53)
		rules = append(rules, rule)
	}
	return rules
}

func dropDNSRules() {
	for _, family := range []int{netlink.FAMILY_V4, netlink.FAMILY_V6} {
		for _, rule := range dnsRules(family) {
			_ = netlink.RuleDel(rule)
		}
	}
}

// systemServers are the servers systemd-resolved asks; without it Go reads resolv.conf itself.
func systemServers() []string {
	text, _ := os.ReadFile("/run/systemd/resolve/resolv.conf")
	return resolvConfServers(string(text))
}
