package main

import (
	"errors"
	"fmt"
	"sync"
	"time"
)

// pingURL is the shared code's PING_URL; the probe asks it through the tunnel.
const pingURL = "https://www.gstatic.com/generate_204"

// probeFailures in a row mark the server as lost.
const probeFailures = 3

// probe turns tunnel checks into blocked / connected changes.
type probe struct {
	fails   int
	blocked bool
}

func (p *probe) record(ok bool) (string, bool) {
	if ok {
		p.fails = 0
		if p.blocked {
			p.blocked = false
			return "connected", true
		}
		return "", false
	}
	p.fails++
	if !p.blocked && p.fails >= probeFailures {
		p.blocked = true
		return "blocked", true
	}
	return "", false
}

// session owns one connection: which engine runs Xray, the system proxy in proxy mode, and the
// kill switch in VPN mode. The App wires it to Wails; tests wire it to fakes.
type session struct {
	setStatus  func(state string, err error)
	proxy      func(on bool) error
	local      engine
	launch     func() (engine, error)
	configFor  func(phone, mode string) (string, error)
	probeEvery time.Duration

	mu         sync.Mutex
	eng        engine
	mode       string
	target     string
	killSwitch bool
	lastErr    error
	stopProbe  chan struct{}
	// gen changes on every start and stop, so a helper that finishes launching late is dropped.
	gen int
}

func (s *session) start(phone, target, mode string, killSwitch bool) {
	s.mu.Lock()
	s.gen++
	gen := s.gen
	s.stopProbeLocked()
	s.lastErr = nil
	s.setStatus("connecting", nil)
	reuse := mode == "vpn" && s.mode == "vpn" && s.eng != nil
	if !reuse {
		s.stopLocked()
	}
	s.mode, s.target, s.killSwitch = mode, target, killSwitch && mode == "vpn"
	cfg, err := s.configFor(phone, mode)
	if err != nil {
		// Without a config there is nothing to hold the TUN with.
		s.killSwitch = false
		s.failLocked(err)
		s.mu.Unlock()
		return
	}
	switch {
	case mode != "vpn":
		s.eng = s.local
	case !reuse:
		// The admin prompt can take a minute; Stop and status reads must not wait for it.
		s.mu.Unlock()
		eng, err := s.launch()
		s.mu.Lock()
		if s.gen != gen {
			if eng != nil {
				_ = eng.Stop()
			}
			s.mu.Unlock()
			return
		}
		if err != nil {
			s.eng = nil
			s.lastErr = err
			s.setStatus("error", err)
			s.mu.Unlock()
			return
		}
		s.eng = eng
	}
	defer s.mu.Unlock()
	if err := s.eng.Start(cfg, target); err != nil {
		s.failLocked(err)
		if s.killSwitch {
			s.holdLocked(cfg, err)
		}
		return
	}
	if mode == "proxy" {
		if err := s.proxy(true); err != nil {
			s.failLocked(fmt.Errorf("system proxy: %w", err))
			return
		}
	}
	s.setStatus("connected", nil)
	s.startProbeLocked()
}

// failLocked ends the connection with an error, unless the kill switch will hold the tunnel.
func (s *session) failLocked(err error) {
	s.lastErr = err
	if s.killSwitch && s.eng != nil {
		return
	}
	s.stopLocked()
	s.setStatus("error", err)
}

// holdLocked keeps the TUN and its routes with every packet dropped: nothing goes direct.
func (s *session) holdLocked(cfg string, cause error) {
	bh, err := blackholeConfig(cfg)
	if err == nil {
		err = s.eng.Start(bh, "")
	}
	if err != nil {
		s.killSwitch = false
		s.failLocked(errors.Join(cause, err))
		return
	}
	s.setStatus("blocked", cause)
}

func (s *session) stopLocked() {
	s.stopProbeLocked()
	if s.eng != nil {
		_ = s.eng.Stop()
		s.eng = nil
	}
	if s.mode == "proxy" {
		_ = s.proxy(false)
	}
}

func (s *session) stop() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.gen++
	s.stopLocked()
	s.mode = ""
	s.setStatus("disconnected", nil)
}

func (s *session) setKillSwitch(on bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	on = on && s.mode == "vpn"
	if s.killSwitch == on {
		return
	}
	s.killSwitch = on
	if on {
		s.startProbeLocked()
		return
	}
	s.stopProbeLocked()
	if s.eng != nil && s.lastErr != nil {
		s.stopLocked()
		s.setStatus("error", s.lastErr)
	}
}

func (s *session) setTarget(target string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.eng == nil {
		return errors.New("not connected")
	}
	s.target = target
	return s.eng.SetTarget(target)
}

func (s *session) current() engine {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.eng
}

func (s *session) startProbeLocked() {
	if !s.killSwitch || s.probeEvery <= 0 || s.eng == nil || s.stopProbe != nil {
		return
	}
	done := make(chan struct{})
	s.stopProbe = done
	go s.runProbe(s.eng, done)
}

func (s *session) stopProbeLocked() {
	if s.stopProbe != nil {
		close(s.stopProbe)
		s.stopProbe = nil
	}
}

func (s *session) runProbe(eng engine, done chan struct{}) {
	var p probe
	tick := time.NewTicker(s.probeEvery)
	defer tick.Stop()
	for {
		select {
		case <-done:
			return
		case <-tick.C:
		}
		tag, _ := eng.BalancerTarget()
		_, err := eng.Delay(pingURL, tag, 5000)
		state, changed := p.record(err == nil)
		if !changed {
			continue
		}
		s.mu.Lock()
		if s.stopProbe == done {
			if state == "blocked" {
				s.lastErr = errors.New("server unreachable")
				s.setStatus("blocked", s.lastErr)
			} else {
				s.lastErr = nil
				s.setStatus("connected", nil)
			}
		}
		s.mu.Unlock()
	}
}
