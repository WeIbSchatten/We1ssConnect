package helper

import (
	"errors"
	"slices"
	"testing"
)

func TestTheSystemDNSFollowsTheTunnel(t *testing.T) {
	const config = `{"inbounds":[{"protocol":"tun","settings":{"gateway":["fdfe::1/126","172.19.0.1/30"]}}]}`
	var asked []string
	fake := &fakeEngine{}
	vpn := newTunnel(fake)
	vpn.takeDNS = func(server string) (func(), error) {
		asked = append(asked, server)
		return func() { asked = append(asked, "released") }, nil
	}
	// A reconnect replaces Xray and must not let the DNS go meanwhile.
	for range 2 {
		if err := vpn.Start(config, ""); err != nil {
			t.Fatal(err)
		}
	}
	for range 2 {
		if err := vpn.Stop(); err != nil {
			t.Fatal(err)
		}
	}
	if want := []string{"172.19.0.1", "released"}; !slices.Equal(asked, want) {
		t.Fatalf("DNS = %v, want %v", asked, want)
	}

	vpn.takeDNS = func(string) (func(), error) { return nil, errors.New("refused") }
	stops := fake.stops
	if err := vpn.Start(config, ""); err == nil || fake.stops != stops+1 {
		t.Fatalf("a tunnel without its DNS: %v, stopped %v", err, fake.stops != stops)
	}
}
