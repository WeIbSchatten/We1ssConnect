package helper

import (
	"bufio"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

type fakeEngine struct {
	Xray           // the Tools
	config, target string
	starts, stops  int
	startErr       error
	release        chan struct{}
}

func (f *fakeEngine) Start(config, target string) error {
	f.starts++
	f.config, f.target = config, target
	if f.release != nil {
		<-f.release
	}
	return f.startErr
}
func (f *fakeEngine) Stop() error                               { f.stops++; return nil }
func (f *fakeEngine) SetTarget(target string) error             { f.target = target; return nil }
func (f *fakeEngine) Traffic() (string, error)                  { return `{"up":1,"down":2}`, nil }
func (f *fakeEngine) Observation() (string, error)              { return "[]", nil }
func (f *fakeEngine) BalancerTarget() (string, error)           { return f.target, nil }
func (f *fakeEngine) Delay(string, string, int) (int64, error)  { return 42, nil }
func (f *fakeEngine) HTTPGet(url string, _ int) (string, error) { return "got " + url, nil }
func (f *fakeEngine) Running() bool                             { return f.starts > f.stops }

const testToken = "0123456789abcdef0123456789abcdef"

func call(t *testing.T, base, method, path, body string) (int, string) {
	t.Helper()
	req, err := http.NewRequest(method, base+path, strings.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+testToken)
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	raw, _ := io.ReadAll(res.Body)
	return res.StatusCode, strings.TrimSpace(string(raw))
}

func serveFake(t *testing.T, f *fakeEngine, tools Tools) string {
	t.Helper()
	srv := httptest.NewServer(Handler(f, tools, testToken, func() {}))
	t.Cleanup(srv.Close)
	return srv.URL
}

func TestRefusesRequestsWithoutTheToken(t *testing.T) {
	for _, auth := range []string{"", "Bearer wrong", "Basic " + testToken, testToken} {
		f := &fakeEngine{}
		base := serveFake(t, f, f)
		for _, path := range []string{"/start", "/convert", "/stop"} {
			req, _ := http.NewRequest(http.MethodPost, base+path, strings.NewReader(`{"config":"{}"}`))
			if auth != "" {
				req.Header.Set("Authorization", auth)
			}
			res, err := http.DefaultClient.Do(req)
			if err != nil {
				t.Fatal(err)
			}
			res.Body.Close()
			if res.StatusCode != http.StatusUnauthorized || f.starts+f.stops != 0 {
				t.Errorf("auth %q %s: status %d, starts %d, stops %d; want 401 and nothing done", auth, path, res.StatusCode, f.starts, f.stops)
			}
		}
	}
}

func TestHelloProvesTheTokenWithoutReceivingIt(t *testing.T) {
	base := serveFake(t, &fakeEngine{}, nil)
	res, err := http.Get(base + "/hello?nonce=abc")
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	raw, _ := io.ReadAll(res.Body)
	// HMAC-SHA256(testToken, "abc"), the value the Rust client compares with.
	const want = "a60c859a6827c5ea576a48d8d368672fbfe4667c6a927428284a0cb3859cc1d6"
	if got := strings.TrimSpace(string(raw)); got != `{"value":"`+want+`"}` {
		t.Errorf("/hello = %s, want %s", got, want)
	}
}

func TestLocalStartKeepsTheProxyInbounds(t *testing.T) {
	f := &fakeEngine{}
	base := serveFake(t, f, f)
	config := `{"inbounds":[{"protocol":"socks","port":10808}]}`
	body, _ := json.Marshal(map[string]string{"config": config, "target": "s-7"})
	if code, out := call(t, base, "POST", "/start", string(body)); code != http.StatusOK {
		t.Fatalf("start = %d %s", code, out)
	}
	if f.config != config || f.target != "s-7" {
		t.Errorf("engine got config %q target %q", f.config, f.target)
	}
	if _, out := call(t, base, "GET", "/health", ""); out != `{"value":true}` {
		t.Errorf("health = %s", out)
	}
}

func TestElevatedStartDropsLogFilesAndOtherInbounds(t *testing.T) {
	f := &fakeEngine{}
	base := serveFake(t, f, nil)
	// encoding/json ignores the case of keys, so other spellings must not slip through.
	config := `{"log":{"loglevel":"warning","access":"/etc/cron.d/x","error":"/root/.bashrc"},
	  "Log":{"access":"/etc/cron.d/y"}, "api":{"listen":"0.0.0.0:1"}, "metrics":{"listen":"0.0.0.0:2"},
	  "Inbounds":[{"protocol":"socks","port":1081}],
	  "env":{"xray.location.asset":"/geo","other":"x"},
	  "outbounds":[{"tag":"s-a","streamSettings":{"tlsSettings":{"serverName":"h","MasterKeyLog":"/etc/x"}}}],
	  "inbounds":[{"tag":"tun-in","protocol":"tun","Protocol":"socks","listen":"0.0.0.0"},{"tag":"s","protocol":"socks","port":1080}]}`
	body, _ := json.Marshal(map[string]string{"config": config})
	if code, out := call(t, base, "POST", "/start", string(body)); code != http.StatusOK {
		t.Fatalf("start = %d %s", code, out)
	}
	if want := `{"env":{"xray.location.asset":"/geo"},"inbounds":[{"protocol":"tun","tag":"tun-in"}],"log":{"loglevel":"warning"},` +
		`"outbounds":[{"streamSettings":{"tlsSettings":{"serverName":"h"}},"tag":"s-a"}]}`; f.config != want {
		t.Errorf("the root engine got %s, want %s", f.config, want)
	}
	for _, path := range []string{"/convert", "/http", "/ping", "/share"} {
		if code, _ := call(t, base, "POST", path, "{}"); code != http.StatusNotFound {
			t.Errorf("the elevated helper serves %s: %d", path, code)
		}
	}
}

func TestReportsTheEngineError(t *testing.T) {
	f := &fakeEngine{startErr: errors.New("tun: access denied")}
	code, out := call(t, serveFake(t, f, f), "POST", "/start", `{"config":"{}"}`)
	if code != http.StatusInternalServerError || out != `{"error":"tun: access denied"}` {
		t.Errorf("start = %d %s", code, out)
	}
}

func TestUnreadableRequestDoesNotStart(t *testing.T) {
	f := &fakeEngine{}
	if code, _ := call(t, serveFake(t, f, f), "POST", "/start", "{"); code != http.StatusBadRequest || f.starts != 0 {
		t.Errorf("code %d, starts %d; want 400 and no start", code, f.starts)
	}
}

func TestLiveDataDoesNotWaitForAStart(t *testing.T) {
	f := &fakeEngine{release: make(chan struct{})}
	base := serveFake(t, f, f)
	started := make(chan struct{})
	go func() {
		call(t, base, "POST", "/start", `{"config":"{}"}`)
		close(started)
	}()
	got := make(chan string, 1)
	go func() {
		_, out := call(t, base, "GET", "/traffic", "")
		got <- out
	}()
	select {
	case out := <-got:
		if out != `{"value":"{\"up\":1,\"down\":2}"}` {
			t.Errorf("traffic = %s", out)
		}
	case <-time.After(5 * time.Second):
		t.Error("/traffic waited for /start")
	}
	close(f.release)
	<-started
}

func TestListensOnLoopbackOnly(t *testing.T) {
	ln, err := Listen(0)
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	if host := ln.Addr().String(); !strings.HasPrefix(host, "127.0.0.1:") {
		t.Errorf("listening on %s", host)
	}
}

func TestTheTokenFileIsRemovedOnceRead(t *testing.T) {
	p := filepath.Join(t.TempDir(), "helper.token")
	if err := os.WriteFile(p, []byte(testToken+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if tok, err := readToken(p); err != nil || tok != testToken {
		t.Fatalf("readToken = %q, %v", tok, err)
	}
	if _, err := os.Stat(p); !os.IsNotExist(err) {
		t.Errorf("token file still there: %v", err)
	}
	// An empty token would let everyone in.
	if err := os.WriteFile(p, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := readToken(p); err == nil {
		t.Error("an empty token file was accepted")
	}
}

// The real core over pipes, as the app runs it: connects, reconnects, converts links, and
// leaves when the app's end of the pipe closes.
func TestRunLocalServesAndLeavesWithTheApp(t *testing.T) {
	inR, inW := io.Pipe()
	outR, outW := io.Pipe()
	done := make(chan error, 1)
	go func() { done <- RunLocal(inR, outW) }()
	go func() { _, _ = io.WriteString(inW, testToken+"\n") }()
	port, err := bufio.NewReader(outR).ReadString('\n')
	if err != nil {
		t.Fatal(err)
	}
	base := "http://127.0.0.1:" + strings.TrimSpace(port)

	for i := range 2 {
		if code, out := call(t, base, "POST", "/start", `{"config":"{\"outbounds\":[{\"tag\":\"direct\",\"protocol\":\"freedom\"}]}"}`); code != http.StatusOK {
			t.Fatalf("start %d = %d %s", i, code, out)
		}
	}
	if _, out := call(t, base, "POST", "/stop", ""); out != "{}" {
		t.Errorf("stop = %s", out)
	}
	if _, out := call(t, base, "GET", "/health", ""); out != `{"value":false}` {
		t.Errorf("health after stop = %s", out)
	}
	link := "trojan://pw@h.example:443?security=tls&type=tcp#Finland"
	body, _ := json.Marshal(map[string]string{"text": link})
	if code, out := call(t, base, "POST", "/convert", string(body)); code != http.StatusOK || !strings.Contains(out, "Finland") {
		t.Errorf("convert = %d %s", code, out)
	}

	inW.Close()
	select {
	case err := <-done:
		if err != nil {
			t.Error(err)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("still running after the app closed the pipe")
	}
	if _, err := http.Get(base + "/hello"); err == nil {
		t.Error("the port still answers")
	}
}

func TestRunLocalNeedsAToken(t *testing.T) {
	for _, in := range []string{"", "short\n", "\n"} {
		if err := RunLocal(strings.NewReader(in), io.Discard); err == nil {
			t.Errorf("started with the token line %q", in)
		}
	}
}
