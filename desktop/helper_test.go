package main

import (
	"errors"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

type fakeEngine struct {
	config, target string
	starts, stops  int
	startErr       error
	startErrs      []error // consumed one per Start, before startErr
	configs        []string
}

func (f *fakeEngine) Start(config, target string) error {
	f.starts++
	f.config, f.target = config, target
	f.configs = append(f.configs, config)
	if len(f.startErrs) > 0 {
		err := f.startErrs[0]
		f.startErrs = f.startErrs[1:]
		return err
	}
	return f.startErr
}
func (f *fakeEngine) Stop() error                           { f.stops++; return nil }
func (f *fakeEngine) SetTarget(target string) error         { f.target = target; return nil }
func (f *fakeEngine) Traffic() (string, error)              { return `{"up":1,"down":2}`, nil }
func (f *fakeEngine) Observation() (string, error)          { return "[]", nil }
func (f *fakeEngine) BalancerTarget() (string, error)       { return f.target, nil }
func (f *fakeEngine) Delay(string, string, int) (int64, error) { return 42, nil }
func (f *fakeEngine) Running() bool                         { return f.starts > f.stops }

const testToken = "0123456789abcdef0123456789abcdef"

func TestHelperRefusesRequestsWithoutTheToken(t *testing.T) {
	for _, auth := range []string{"", "Bearer wrong", "Basic " + testToken, testToken} {
		f := &fakeEngine{}
		srv := httptest.NewServer(helperHandler(f, testToken, func() {}))
		req, _ := http.NewRequest(http.MethodPost, srv.URL+"/start", strings.NewReader(`{"config":"{}","target":""}`))
		if auth != "" {
			req.Header.Set("Authorization", auth)
		}
		res, err := http.DefaultClient.Do(req)
		if err != nil {
			t.Fatal(err)
		}
		res.Body.Close()
		srv.Close()
		if res.StatusCode != http.StatusUnauthorized || f.starts != 0 {
			t.Errorf("auth %q: status %d, starts %d; want 401 and no start", auth, res.StatusCode, f.starts)
		}
	}
}

func TestClientStartReachesTheEngine(t *testing.T) {
	f := &fakeEngine{}
	srv := httptest.NewServer(helperHandler(f, testToken, func() {}))
	defer srv.Close()
	c := &helperEngine{base: srv.URL, token: testToken, client: srv.Client()}
	if err := c.Start(`{"inbounds":[]}`, "server-7"); err != nil {
		t.Fatal(err)
	}
	if f.config != `{"inbounds":[]}` || f.target != "server-7" {
		t.Errorf("engine got config %q target %q", f.config, f.target)
	}
	if d, err := c.Delay("https://example.com", "server-7", 5000); d != 42 || err != nil {
		t.Errorf("Delay = %d, %v", d, err)
	}
}

func TestClientReportsAStartError(t *testing.T) {
	f := &fakeEngine{startErr: errors.New("tun: access denied")}
	srv := httptest.NewServer(helperHandler(f, testToken, func() {}))
	defer srv.Close()
	c := &helperEngine{base: srv.URL, token: testToken, client: srv.Client()}
	if err := c.Start("{}", ""); err == nil || !strings.Contains(err.Error(), "tun: access denied") {
		t.Errorf("Start error = %v, want the engine's message", err)
	}
}

func TestStopEndsTheHelper(t *testing.T) {
	f := &fakeEngine{}
	ended := false
	srv := httptest.NewServer(helperHandler(f, testToken, func() { ended = true }))
	defer srv.Close()
	c := &helperEngine{base: srv.URL, token: testToken, client: srv.Client()}
	if err := c.Stop(); err != nil {
		t.Fatal(err)
	}
	if f.stops != 1 || !ended {
		t.Errorf("stops %d, ended %v", f.stops, ended)
	}
}

func TestHelperListensOnLoopbackOnly(t *testing.T) {
	ln, err := listenHelper(0)
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	if host := ln.Addr().String(); !strings.HasPrefix(host, "127.0.0.1:") {
		t.Errorf("listening on %s", host)
	}
}

func TestDeclinedElevation(t *testing.T) {
	cases := []struct {
		goos string
		code int
		want error
	}{
		{"windows", 1223, errDeclined},
		{"linux", 126, errDeclined},
		{"linux", 127, errDeclined},
		{"linux", 1, nil},
		{"windows", 5, nil},
	}
	for _, tc := range cases {
		err := elevationError(tc.goos, tc.code)
		if tc.want == nil {
			if err == nil || errors.Is(err, errDeclined) {
				t.Errorf("%s %d: %v, want another error", tc.goos, tc.code, err)
			}
		} else if !errors.Is(err, tc.want) {
			t.Errorf("%s %d: %v, want %v", tc.goos, tc.code, err, tc.want)
		}
	}
}

func TestClientRefusesAPortSquatterWithoutSendingTheToken(t *testing.T) {
	var sawToken bool
	squatter := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if strings.Contains(r.Header.Get("Authorization"), testToken) {
			sawToken = true
		}
		_, _ = w.Write([]byte(`{"value":"deadbeef"}`))
	}))
	defer squatter.Close()
	c := &helperEngine{base: squatter.URL, token: testToken, client: squatter.Client()}
	if c.proven() {
		t.Error("a server without the token passed as the helper")
	}
	if sawToken {
		t.Error("the token was sent before the helper proved it holds it")
	}

	real := httptest.NewServer(helperHandler(&fakeEngine{}, testToken, func() {}))
	defer real.Close()
	if !(&helperEngine{base: real.URL, token: testToken, client: real.Client()}).proven() {
		t.Error("the real helper did not prove the token")
	}
}

func TestHelperDropsLogFilesAndNonTunInbounds(t *testing.T) {
	f := &fakeEngine{}
	srv := httptest.NewServer(helperHandler(f, testToken, func() {}))
	defer srv.Close()
	c := &helperEngine{base: srv.URL, token: testToken, client: srv.Client()}
	cfg := `{"log":{"loglevel":"warning","access":"/etc/cron.d/x","error":"/root/.bashrc"},
	  "inbounds":[{"tag":"tun-in","protocol":"tun"},{"tag":"s","protocol":"socks","port":1080}],
	  "outbounds":[{"protocol":"freedom"}]}`
	if err := c.Start(cfg, ""); err != nil {
		t.Fatal(err)
	}
	if strings.Contains(f.config, "/etc/cron.d") || strings.Contains(f.config, "/root/.bashrc") {
		t.Errorf("log file paths reached the root engine: %s", f.config)
	}
	if strings.Contains(f.config, `"socks"`) || !strings.Contains(f.config, `"tun"`) {
		t.Errorf("inbounds other than the TUN reached the root engine: %s", f.config)
	}
	if !strings.Contains(f.config, `"loglevel":"warning"`) {
		t.Errorf("the log level was dropped: %s", f.config)
	}
}

func TestHelperRemovesTheTokenFileOnceRead(t *testing.T) {
	p := filepath.Join(t.TempDir(), "helper.token")
	if err := os.WriteFile(p, []byte(testToken+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	tok, err := readToken(p)
	if err != nil || tok != testToken {
		t.Fatalf("readToken = %q, %v", tok, err)
	}
	if _, err := os.Stat(p); !os.IsNotExist(err) {
		t.Errorf("token file still there: %v", err)
	}
}
