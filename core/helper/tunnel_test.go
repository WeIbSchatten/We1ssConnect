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
	vpn.renewDNS = false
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

	// Linux loses its routes with the old tunnel, so every start has to set them anew.
	asked, vpn.renewDNS = nil, true
	for range 2 {
		if err := vpn.Start(config, ""); err != nil {
			t.Fatal(err)
		}
	}
	if want := []string{"172.19.0.1", "172.19.0.1"}; !slices.Equal(asked, want) {
		t.Fatalf("DNS after a reconnect = %v, want %v", asked, want)
	}

	vpn.takeDNS = func(string) (func(), error) { return nil, errors.New("refused") }
	stops := fake.stops
	if err := vpn.Start(config, ""); err == nil || fake.stops != stops+1 {
		t.Fatalf("a tunnel without its DNS: %v, stopped %v", err, fake.stops != stops)
	}
}

// busyEngine refuses to start until packets came, as macOS does after a tunnel closed.
type busyEngine struct {
	fakeEngine
	busy int
}

func (b *busyEngine) Start(config, target string) error {
	if b.busy > 0 {
		return errors.New("failed to start proxy > resource busy")
	}
	return b.fakeEngine.Start(config, target)
}

func TestAReconnectWaitsForTheOldTunnelToGo(t *testing.T) {
	engine := &busyEngine{busy: 3}
	vpn := newTunnel(engine)
	vpn.takeDNS = func(string) (func(), error) { return func() {}, nil }
	vpn.pause = 0
	vpn.nudge = func(gateway string) {
		if gateway == "172.19.0.1" {
			engine.busy--
		}
	}
	const config = `{"inbounds":[{"settings":{"gateway":["172.19.0.1/30"]}}]}`
	if err := vpn.Start(config, ""); err != nil || engine.starts != 1 {
		t.Fatalf("start = %v after %d starts, want one that worked", err, engine.starts)
	}
	engine.busy = 1000
	if err := vpn.Start("{}", ""); err == nil {
		t.Fatal("a tunnel that never comes free must be an error")
	}
}
