package helper

import (
	"context"
	"net"
	"net/netip"
	"strings"
	"sync/atomic"
	"syscall"

	"github.com/xtls/xray-core/transport/internet"
)

// resolveOutsideTheTunnel has this process look names up itself, at the DNS servers of the real
// network. With the system's DNS in the tunnel, the address of a server given by name would be
// asked through the tunnel, which first needs that very address. Xray does this on Windows only.
func resolveOutsideTheTunnel(servers func() []string) {
	dialer := &net.Dialer{Control: func(network, address string, c syscall.RawConn) error {
		// Xray's own rules for sockets: they keep it on the physical interface.
		for _, control := range internet.Controllers {
			if err := control(network, address, c); err != nil {
				return err
			}
		}
		return nil
	}}
	var turn atomic.Uint32
	net.DefaultResolver.PreferGo = true
	net.DefaultResolver.Dial = func(ctx context.Context, network, address string) (net.Conn, error) {
		// Go asks again when a server does not answer, and then it is the next one's turn.
		if found := servers(); len(found) > 0 {
			address = net.JoinHostPort(found[int(turn.Add(1)-1)%len(found)], "53")
		}
		return dialer.DialContext(ctx, network, address)
	}
}

var tunnelNets = []netip.Prefix{
	netip.MustParsePrefix("172.19.0.0/30"),
	netip.MustParsePrefix("fdfe:dcba:9876::/126"),
}

// realServers drops what is no address, what leads into the tunnel, and repeats.
func realServers(found []string) []string {
	var out []string
	seen := map[netip.Addr]bool{}
	for _, text := range found {
		addr, err := netip.ParseAddr(text)
		if err != nil || seen[addr] || tunnelNets[0].Contains(addr) || tunnelNets[1].Contains(addr) {
			continue
		}
		seen[addr] = true
		out = append(out, addr.String())
	}
	return out
}

// resolvConfServers reads the "nameserver" lines of a resolv.conf.
func resolvConfServers(text string) []string {
	var found []string
	for line := range strings.Lines(text) {
		if fields := strings.Fields(line); len(fields) > 1 && fields[0] == "nameserver" {
			found = append(found, fields[1])
		}
	}
	return realServers(found)
}

// scutilServers reads "nameserver[0] : 192.168.1.1" out of `scutil --dns`, which lists the servers of
// every interface.
func scutilServers(text string) []string {
	var found []string
	for line := range strings.Lines(text) {
		if name, server, ok := strings.Cut(line, " : "); ok && strings.HasPrefix(strings.TrimSpace(name), "nameserver[") {
			found = append(found, strings.TrimSpace(server))
		}
	}
	return realServers(found)
}
