package main

import (
	"errors"
	"testing"
	"time"
)

type statusLog struct{ states, errs []string }

func (l *statusLog) set(state string, err error) {
	l.states = append(l.states, state)
	msg := ""
	if err != nil {
		msg = err.Error()
	}
	l.errs = append(l.errs, msg)
}

func (l *statusLog) last() (string, string) {
	return l.states[len(l.states)-1], l.errs[len(l.errs)-1]
}

type proxyLog struct{ calls []bool }

func (p *proxyLog) set(on bool) error { p.calls = append(p.calls, on); return nil }

func newTestSession(eng *fakeEngine, launchErr error) (*session, *statusLog, *proxyLog) {
	log, px := &statusLog{}, &proxyLog{}
	s := &session{
		setStatus: log.set,
		proxy:     px.set,
		local:     eng,
		launch: func() (engine, error) {
			if launchErr != nil {
				return nil, launchErr
			}
			return eng, nil
		},
		configFor: func(phone, mode string) (string, error) {
			return desktopConfig(phone, "/geo", configOptions{Mode: mode, GOOS: "windows"})
		},
		probeEvery: 0, // no background probe in tests
	}
	return s, log, px
}

func TestVPNStartFailureWithKillSwitchLoadsTheBlackhole(t *testing.T) {
	f := &fakeEngine{startErrs: []error{errors.New("server config broken")}}
	s, log, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "vpn", true)
	if len(f.configs) != 2 {
		t.Fatalf("starts = %d, want the real config then the blackhole", len(f.configs))
	}
	want, _ := blackholeConfig(f.configs[0])
	if f.configs[1] != want {
		t.Errorf("second config is not the blackhole of the first")
	}
	if st, msg := log.last(); st != "blocked" || msg != "server config broken" {
		t.Errorf("status %q %q, want blocked with the error", st, msg)
	}
}

func TestVPNStartFailureWithoutKillSwitchStops(t *testing.T) {
	f := &fakeEngine{startErrs: []error{errors.New("boom")}}
	s, log, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "vpn", false)
	if f.stops != 1 || len(f.configs) != 1 {
		t.Errorf("stops %d, starts %d", f.stops, len(f.configs))
	}
	if st, _ := log.last(); st != "error" {
		t.Errorf("status %q", st)
	}
}

func TestDisconnectWhileBlockedStopsTheHelper(t *testing.T) {
	f := &fakeEngine{startErrs: []error{errors.New("x")}}
	s, log, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "vpn", true)
	s.stop()
	if f.stops != 1 {
		t.Errorf("stops = %d", f.stops)
	}
	if st, _ := log.last(); st != "disconnected" {
		t.Errorf("status %q", st)
	}
}

func TestKillSwitchOffWhileBlockedTakesTheTunnelDown(t *testing.T) {
	f := &fakeEngine{startErrs: []error{errors.New("lost")}}
	s, log, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "vpn", true)
	s.setKillSwitch(false)
	if f.stops != 1 {
		t.Errorf("stops = %d", f.stops)
	}
	if st, msg := log.last(); st != "error" || msg != "lost" {
		t.Errorf("status %q %q, want error with the last message", st, msg)
	}
}

func TestServerSwitchInVPNModeOnlySetsTheTarget(t *testing.T) {
	f := &fakeEngine{}
	s, _, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "vpn", true)
	if err := s.setTarget("server-2"); err != nil {
		t.Fatal(err)
	}
	if f.starts != 1 || f.stops != 0 || f.target != "server-2" {
		t.Errorf("starts %d stops %d target %q", f.starts, f.stops, f.target)
	}
}

func TestDeclinedElevationLeavesTheProxyAlone(t *testing.T) {
	for _, launchErr := range []error{errDeclined, errNoPkexec} {
		f := &fakeEngine{}
		s, log, px := newTestSession(f, launchErr)
		s.start(phoneJSON, "", "vpn", true)
		if len(px.calls) != 0 || f.starts != 0 {
			t.Errorf("%v: proxy calls %v, starts %d", launchErr, px.calls, f.starts)
		}
		if st, msg := log.last(); st != "error" || msg != launchErr.Error() {
			t.Errorf("%v: status %q %q", launchErr, st, msg)
		}
	}
}

func TestProxyModeIgnoresTheKillSwitch(t *testing.T) {
	f := &fakeEngine{startErrs: []error{errors.New("bad")}}
	s, log, px := newTestSession(f, nil)
	s.start(phoneJSON, "", "proxy", true)
	if len(f.configs) != 1 || f.stops != 1 {
		t.Errorf("starts %d stops %d: proxy mode must not hold a blackhole", len(f.configs), f.stops)
	}
	if st, _ := log.last(); st != "error" {
		t.Errorf("status %q", st)
	}
	for _, on := range px.calls {
		if on {
			t.Errorf("system proxy turned on after a failed start")
		}
	}
}

func TestProbe(t *testing.T) {
	var p probe
	steps := []struct {
		ok      bool
		state   string
		changed bool
	}{
		{false, "", false}, {false, "", false}, {false, "blocked", true},
		{false, "", false}, {true, "connected", true}, {true, "", false},
		{false, "", false}, {true, "", false}, {false, "", false}, {false, "", false},
	}
	for i, st := range steps {
		state, changed := p.record(st.ok)
		if state != st.state || changed != st.changed {
			t.Errorf("step %d (ok=%v): %q %v, want %q %v", i, st.ok, state, changed, st.state, st.changed)
		}
	}
}

func TestKillSwitchOffAfterAnEarlierErrorKeepsAWorkingTunnel(t *testing.T) {
	f := &fakeEngine{startErrs: []error{errors.New("old proxy failure")}}
	s, log, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "proxy", false)
	s.start(phoneJSON, "", "vpn", true)
	stops := f.stops
	s.setKillSwitch(false)
	if f.stops != stops {
		t.Errorf("a working tunnel was stopped")
	}
	if st, _ := log.last(); st != "connected" {
		t.Errorf("status %q, want connected", st)
	}
}

func TestConfigErrorDuringReconnectDoesNotStickOnConnecting(t *testing.T) {
	f := &fakeEngine{}
	s, log, _ := newTestSession(f, nil)
	s.start(phoneJSON, "", "vpn", true)
	s.configFor = func(string, string) (string, error) { return "", errors.New("bad config") }
	s.start(phoneJSON, "", "vpn", true)
	if st, msg := log.last(); st != "error" || msg != "bad config" {
		t.Errorf("status %q %q, want error", st, msg)
	}
}

func TestStopDuringTheAdminPromptStopsTheLaunchedHelper(t *testing.T) {
	f := &fakeEngine{}
	s, log, _ := newTestSession(f, nil)
	entered, release := make(chan struct{}), make(chan struct{})
	s.launch = func() (engine, error) {
		close(entered)
		<-release
		return f, nil
	}
	done := make(chan struct{})
	go func() { s.start(phoneJSON, "", "vpn", true); close(done) }()
	<-entered
	stopped := make(chan struct{})
	go func() { s.stop(); close(stopped) }()
	select {
	case <-stopped:
	case <-time.After(2 * time.Second):
		t.Fatal("Stop waited for the admin prompt")
	}
	close(release)
	<-done
	if f.starts != 0 || f.stops != 1 {
		t.Errorf("starts %d stops %d: the late helper must be stopped, not started", f.starts, f.stops)
	}
	if st, _ := log.last(); st != "disconnected" {
		t.Errorf("status %q", st)
	}
}

func TestHTTPGetWhileDisconnectedDoesNotGoDirect(t *testing.T) {
	a := &App{sess: &session{}}
	if _, err := a.HTTPGet("http://127.0.0.1:1/", 100); !errors.Is(err, errNotConnected) {
		t.Errorf("err = %v, want errNotConnected", err)
	}
}
