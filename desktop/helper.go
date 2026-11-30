package main

import (
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"net/http"
	"os"
	"strconv"
	"strings"
	"sync"
	"time"

	xraybridge "github.com/weibschatten/we1ssconnect/core"
)

// engine runs Xray: in this process for proxy mode, or in the elevated helper for VPN mode.
type engine interface {
	Start(config, target string) error
	Stop() error
	SetTarget(target string) error
	Traffic() (string, error)
	Observation() (string, error)
	BalancerTarget() (string, error)
	Delay(url, outboundTag string, timeoutMs int) (int64, error)
	Running() bool
}

type localEngine struct{}

func (localEngine) Start(config, target string) error {
	if err := xraybridge.Start(config); err != nil {
		return err
	}
	if target != "" {
		return xraybridge.SetBalancerTarget(balancerTag, target)
	}
	return nil
}
func (localEngine) Stop() error                     { return xraybridge.Stop() }
func (localEngine) SetTarget(target string) error   { return xraybridge.SetBalancerTarget(balancerTag, target) }
func (localEngine) Traffic() (string, error)        { return xraybridge.Traffic() }
func (localEngine) Observation() (string, error)    { return xraybridge.Observation() }
func (localEngine) BalancerTarget() (string, error) { return xraybridge.BalancerTarget(balancerTag) }
func (localEngine) Delay(url, tag string, ms int) (int64, error) {
	return xraybridge.Delay(url, tag, ms)
}
func (localEngine) Running() bool { return xraybridge.IsRunning() }

var (
	errDeclined = errors.New("administrator rights were not granted")
	errNoPkexec = errors.New("pkexec is not installed")
)

// elevationError maps the elevation step's exit status: UAC's ERROR_CANCELLED, and pkexec's
// 126 (dialog dismissed) and 127 (not authorized), mean the user said no.
func elevationError(goos string, code int) error {
	switch {
	case goos == "windows" && code == 1223, goos == "linux" && (code == 126 || code == 127):
		return errDeclined
	}
	return fmt.Errorf("elevated helper failed with code %d", code)
}

func listenHelper(port int) (net.Listener, error) {
	return net.Listen("tcp", "127.0.0.1:"+strconv.Itoa(port))
}

type helperReply struct {
	Value any    `json:"value,omitempty"`
	Error string `json:"error,omitempty"`
}

// helperHandler serves the app; every request must carry the token the app chose at launch,
// since any local program can reach a loopback port.
func helperHandler(e engine, token string, end func()) http.Handler {
	var mu sync.Mutex
	want := []byte("Bearer " + token)
	reply := func(w http.ResponseWriter, v any, err error) {
		r := helperReply{Value: v}
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			r = helperReply{Error: err.Error()}
		}
		_ = json.NewEncoder(w).Encode(r)
	}
	mux := http.NewServeMux()
	mux.HandleFunc("POST /start", func(w http.ResponseWriter, r *http.Request) {
		var req struct{ Config, Target string }
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
			reply(w, nil, err)
			return
		}
		reply(w, nil, e.Start(req.Config, req.Target))
	})
	mux.HandleFunc("POST /stop", func(w http.ResponseWriter, r *http.Request) {
		err := e.Stop()
		reply(w, nil, err)
		end()
	})
	mux.HandleFunc("POST /target", func(w http.ResponseWriter, r *http.Request) {
		var req struct{ Target string }
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
			reply(w, nil, err)
			return
		}
		reply(w, nil, e.SetTarget(req.Target))
	})
	mux.HandleFunc("GET /traffic", func(w http.ResponseWriter, r *http.Request) { v, err := e.Traffic(); reply(w, v, err) })
	mux.HandleFunc("GET /observation", func(w http.ResponseWriter, r *http.Request) { v, err := e.Observation(); reply(w, v, err) })
	mux.HandleFunc("GET /balancer", func(w http.ResponseWriter, r *http.Request) { v, err := e.BalancerTarget(); reply(w, v, err) })
	mux.HandleFunc("GET /delay", func(w http.ResponseWriter, r *http.Request) {
		q := r.URL.Query()
		ms, _ := strconv.Atoi(q.Get("ms"))
		v, err := e.Delay(q.Get("url"), q.Get("tag"), ms)
		reply(w, v, err)
	})
	mux.HandleFunc("GET /health", func(w http.ResponseWriter, r *http.Request) { reply(w, e.Running(), nil) })
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if subtle.ConstantTimeCompare([]byte(r.Header.Get("Authorization")), want) != 1 {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		mu.Lock()
		defer mu.Unlock()
		mux.ServeHTTP(w, r)
	})
}

// runHelper is the elevated side: "--tun-helper <port> <tokenFile> <parentPID>".
// It stops Xray and exits when the app asks, or when the app's process is gone.
func runHelper(args []string) int {
	if len(args) != 3 {
		return 2
	}
	port, err1 := strconv.Atoi(args[0])
	parent, err2 := strconv.Atoi(args[2])
	raw, err3 := os.ReadFile(args[1])
	if err := errors.Join(err1, err2, err3); err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 2
	}
	token := strings.TrimSpace(string(raw))
	ln, err := listenHelper(port)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	e := localEngine{}
	done := make(chan struct{})
	var once sync.Once
	end := func() { once.Do(func() { close(done) }) }
	srv := &http.Server{Handler: helperHandler(e, token, end), ReadHeaderTimeout: 10 * time.Second}
	go func() { _ = srv.Serve(ln) }()
	go func() {
		for range time.Tick(2 * time.Second) {
			if !processAlive(parent) {
				end()
				return
			}
		}
	}()
	<-done
	_ = e.Stop()
	// Lets the reply to /stop reach the app before the listener goes.
	time.Sleep(200 * time.Millisecond)
	_ = srv.Close()
	return 0
}
