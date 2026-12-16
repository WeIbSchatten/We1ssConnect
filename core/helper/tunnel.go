package helper

import (
	"encoding/json"
	"net/netip"
	"strings"
	"sync"
	"time"
)

// tunnel is the Engine of VPN mode: Xray, and the system's DNS for as long as it runs.
type tunnel struct {
	Engine
	takeDNS func(server string) (func(), error)
	pause   time.Duration

	mu      sync.Mutex
	release func()
}

func newTunnel(e Engine) *tunnel {
	return &tunnel{Engine: e, takeDNS: takeSystemDNS, pause: 100 * time.Millisecond}
}

func (t *tunnel) Start(config, target string) error {
	err := t.Engine.Start(config, target)
	// macOS lets a closed tunnel go a moment later, and the next one has the same name.
	for tries := 0; tries < 30 && err != nil && strings.HasSuffix(err.Error(), "resource busy"); tries++ {
		time.Sleep(t.pause)
		err = t.Engine.Start(config, target)
	}
	if err != nil {
		return err
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	if t.release != nil {
		// Reconnects and the kill switch replace Xray under the same tunnel address.
		return nil
	}
	release, err := t.takeDNS(tunGateway(config))
	if err != nil {
		// Rather no tunnel than one that the system's DNS goes around.
		_ = t.Engine.Stop()
		return err
	}
	t.release = release
	return nil
}

func (t *tunnel) Stop() error {
	t.mu.Lock()
	if t.release != nil {
		t.release()
		t.release = nil
	}
	t.mu.Unlock()
	return t.Engine.Stop()
}

// tunGateway is the far end of the tunnel: routed into it and answered by Xray's DNS.
func tunGateway(config string) string {
	var c struct {
		Inbounds []struct{ Settings struct{ Gateway []string } }
	}
	_ = json.Unmarshal([]byte(config), &c)
	for _, in := range c.Inbounds {
		for _, gateway := range in.Settings.Gateway {
			if p, err := netip.ParsePrefix(gateway); err == nil && p.Addr().Is4() {
				return p.Addr().String()
			}
		}
	}
	return ""
}
