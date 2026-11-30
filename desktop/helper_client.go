package main

import (
	"bytes"
	"crypto/hmac"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"time"
)

// helperEngine is the app's side of the elevated helper.
type helperEngine struct {
	base   string
	token  string
	client *http.Client
}

func (h *helperEngine) call(method, path string, body any, out any) error {
	var rd io.Reader
	if body != nil {
		b, err := json.Marshal(body)
		if err != nil {
			return err
		}
		rd = bytes.NewReader(b)
	}
	req, err := http.NewRequest(method, h.base+path, rd)
	if err != nil {
		return err
	}
	req.Header.Set("Authorization", "Bearer "+h.token)
	res, err := h.client.Do(req)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	var r struct {
		Value json.RawMessage `json:"value"`
		Error string          `json:"error"`
	}
	if err := json.NewDecoder(res.Body).Decode(&r); err != nil {
		return fmt.Errorf("helper: %s", res.Status)
	}
	if r.Error != "" {
		return errors.New(r.Error)
	}
	if out != nil && len(r.Value) > 0 {
		return json.Unmarshal(r.Value, out)
	}
	return nil
}

func (h *helperEngine) Start(config, target string) error {
	return h.call(http.MethodPost, "/start", map[string]string{"config": config, "target": target}, nil)
}
func (h *helperEngine) Stop() error { return h.call(http.MethodPost, "/stop", nil, nil) }
func (h *helperEngine) SetTarget(target string) error {
	return h.call(http.MethodPost, "/target", map[string]string{"target": target}, nil)
}
func (h *helperEngine) get(path string) (string, error) {
	var s string
	err := h.call(http.MethodGet, path, nil, &s)
	return s, err
}
func (h *helperEngine) Traffic() (string, error)        { return h.get("/traffic") }
func (h *helperEngine) Observation() (string, error)    { return h.get("/observation") }
func (h *helperEngine) BalancerTarget() (string, error) { return h.get("/balancer") }
func (h *helperEngine) Delay(u, tag string, ms int) (int64, error) {
	var d int64
	q := url.Values{"url": {u}, "tag": {tag}, "ms": {strconv.Itoa(ms)}}
	err := h.call(http.MethodGet, "/delay?"+q.Encode(), nil, &d)
	if err != nil {
		return -1, err
	}
	return d, nil
}
func (h *helperEngine) Running() bool {
	var on bool
	return h.call(http.MethodGet, "/health", nil, &on) == nil && on
}

// launchHelper starts the elevated helper (one UAC or polkit prompt) and waits until it answers.
func launchHelper(dir string) (*helperEngine, error) {
	ln, err := listenHelper(0)
	if err != nil {
		return nil, err
	}
	_, portStr, err := net.SplitHostPort(ln.Addr().String())
	ln.Close()
	if err != nil {
		return nil, err
	}
	secret := make([]byte, 32)
	if _, err := rand.Read(secret); err != nil {
		return nil, err
	}
	token := hex.EncodeToString(secret)
	tokenFile := filepath.Join(dir, "helper.token")
	if err := os.WriteFile(tokenFile, []byte(token), 0o600); err != nil {
		return nil, err
	}
	exe, err := os.Executable()
	if err != nil {
		return nil, err
	}
	exited, err := elevate(exe, []string{"--tun-helper", portStr, tokenFile, strconv.Itoa(os.Getpid())})
	if err != nil {
		os.Remove(tokenFile)
		return nil, err
	}
	h := &helperEngine{base: "http://127.0.0.1:" + portStr, token: token, client: &http.Client{Timeout: 15 * time.Second}}
	deadline := time.After(60 * time.Second)
	for {
		select {
		case code := <-exited:
			os.Remove(tokenFile)
			return nil, elevationError(runtime.GOOS, code)
		case <-deadline:
			os.Remove(tokenFile)
			return nil, errors.New("the helper did not answer")
		case <-time.After(300 * time.Millisecond):
			if h.proven() {
				os.Remove(tokenFile)
				return h, nil
			}
		}
	}
}

// proven asks whoever listens on the port to prove it holds the token, without sending it:
// another local program could have bound the port before the elevated helper did.
func (h *helperEngine) proven() bool {
	nonce := make([]byte, 16)
	if _, err := rand.Read(nonce); err != nil {
		return false
	}
	n := hex.EncodeToString(nonce)
	res, err := h.client.Get(h.base + "/hello?nonce=" + n)
	if err != nil {
		return false
	}
	defer res.Body.Close()
	var r struct {
		Value string `json:"value"`
	}
	if json.NewDecoder(io.LimitReader(res.Body, 4096)).Decode(&r) != nil {
		return false
	}
	return hmac.Equal([]byte(r.Value), []byte(tokenProof(h.token, n)))
}
