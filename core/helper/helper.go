// Package helper runs Xray in a process of its own and serves the desktop app over loopback
// HTTP: as the user for the system proxy, or elevated with a system-wide TUN for VPN mode.
package helper

import (
	"crypto/hmac"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"errors"
	"net"
	"net/http"
	"strconv"
	"strings"
	"sync"
)

// Engine runs one Xray instance.
type Engine interface {
	Start(config, target string) error
	Stop() error
	SetTarget(target string) error
	Traffic() (string, error)
	Observation() (string, error)
	BalancerTarget() (string, error)
	Delay(url, outboundTag string, timeoutMs int) (int64, error)
	HTTPGet(url string, timeoutMs int) (string, error)
	Running() bool
}

// Tools work without a running instance.
type Tools interface {
	ConvertShareLinks(text string) (string, error)
	ShareLinks(xrayJSON string) (string, error)
	Ping(configs []string, url string, timeoutSeconds int) ([]int64, error)
	Version() string
}

// Listen binds loopback only; port 0 picks a free one.
func Listen(port int) (net.Listener, error) {
	return net.Listen("tcp", "127.0.0.1:"+strconv.Itoa(port))
}

type reply struct {
	Value any    `json:"value,omitempty"`
	Error string `json:"error,omitempty"`
}

func answer(w http.ResponseWriter, v any, err error) {
	r := reply{Value: v}
	if err != nil {
		w.WriteHeader(http.StatusInternalServerError)
		r = reply{Error: err.Error()}
	}
	_ = json.NewEncoder(w).Encode(r)
}

// post serves a JSON request; an unreadable body never reaches do.
func post[T any](mux *http.ServeMux, path string, do func(T) (any, error)) {
	mux.HandleFunc("POST "+path, func(w http.ResponseWriter, r *http.Request) {
		var req T
		if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(reply{Error: "unreadable request"})
			return
		}
		v, err := do(req)
		answer(w, v, err)
	})
}

// Handler serves the app; every request must carry the token the app chose at launch, since any
// local program can reach a loopback port. tools is nil in the elevated helper, which then runs
// only TUN configs; end is called after /stop.
func Handler(e Engine, tools Tools, token string, end func()) http.Handler {
	// Starting, stopping and switching never overlap; reading live data does not wait for them.
	var change sync.Mutex
	mux := http.NewServeMux()
	post(mux, "/start", func(req struct{ Config, Target string }) (any, error) {
		config := req.Config
		if tools == nil {
			var err error
			if config, err = tunOnly(config); err != nil {
				return nil, err
			}
		}
		change.Lock()
		defer change.Unlock()
		return nil, e.Start(config, req.Target)
	})
	post(mux, "/target", func(req struct{ Target string }) (any, error) {
		change.Lock()
		defer change.Unlock()
		return nil, e.SetTarget(req.Target)
	})
	mux.HandleFunc("POST /stop", func(w http.ResponseWriter, _ *http.Request) {
		change.Lock()
		defer change.Unlock()
		answer(w, nil, e.Stop())
		end()
	})
	get := func(path string, do func() (any, error)) {
		mux.HandleFunc("GET "+path, func(w http.ResponseWriter, _ *http.Request) {
			v, err := do()
			answer(w, v, err)
		})
	}
	get("/traffic", func() (any, error) { return e.Traffic() })
	get("/observation", func() (any, error) { return e.Observation() })
	get("/balancer", func() (any, error) { return e.BalancerTarget() })
	get("/health", func() (any, error) { return e.Running(), nil })
	post(mux, "/delay", func(req struct {
		URL, Tag string
		Ms       int
	}) (any, error) {
		return e.Delay(req.URL, req.Tag, req.Ms)
	})
	if tools != nil {
		post(mux, "/http", func(req struct {
			URL string
			Ms  int
		}) (any, error) {
			return e.HTTPGet(req.URL, req.Ms)
		})
		post(mux, "/convert", func(req struct{ Text string }) (any, error) { return tools.ConvertShareLinks(req.Text) })
		post(mux, "/share", func(req struct{ Config string }) (any, error) { return tools.ShareLinks(req.Config) })
		post(mux, "/ping", func(req struct {
			Configs []string
			URL     string
			Seconds int
		}) (any, error) {
			return tools.Ping(req.Configs, req.URL, req.Seconds)
		})
		get("/version", func() (any, error) { return tools.Version(), nil })
	}
	want := []byte("Bearer " + token)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		// The app sends the token only after this proof, so a program that grabbed the port first gets nothing.
		if r.Method == http.MethodGet && r.URL.Path == "/hello" {
			answer(w, proof(token, r.URL.Query().Get("nonce")), nil)
			return
		}
		if subtle.ConstantTimeCompare([]byte(r.Header.Get("Authorization")), want) != 1 {
			w.WriteHeader(http.StatusUnauthorized)
			return
		}
		mux.ServeHTTP(w, r)
	})
}

func proof(token, nonce string) string {
	m := hmac.New(sha256.New, []byte(token))
	m.Write([]byte(nonce))
	return hex.EncodeToString(m.Sum(nil))
}

// allowed are the parts of the app's config the elevated helper runs. Everything else is dropped,
// other spellings included: encoding/json ignores the case of keys.
var allowed = []string{"dns", "observatory", "outbounds", "policy", "routing", "stats"}

// tunOnly rebuilds a config for a process with administrator rights: only the TUN inbound, and
// nothing that opens a file for writing or a port, which a token holder could abuse.
func tunOnly(config string) (string, error) {
	var c map[string]any
	if err := json.Unmarshal([]byte(config), &c); err != nil {
		return "", errors.New("unreadable config")
	}
	pick := func(from any, keys ...string) map[string]any {
		out := map[string]any{}
		m, _ := from.(map[string]any)
		for _, k := range keys {
			if v, ok := m[k]; ok {
				out[k] = v
			}
		}
		return out
	}
	out := pick(c, allowed...)
	out["log"] = pick(c["log"], "loglevel")
	out["env"] = pick(c["env"], "xray.location.asset")
	tun := []any{}
	in, _ := c["inbounds"].([]any)
	for _, i := range in {
		if m := pick(i, "tag", "protocol", "port", "settings"); m["protocol"] == "tun" {
			tun = append(tun, m)
		}
	}
	out["inbounds"] = tun
	dropKeyLogs(out)
	raw, err := json.Marshal(out)
	return string(raw), err
}

// dropKeyLogs removes masterKeyLog, a file path TLS and Reality settings can carry at any depth.
func dropKeyLogs(v any) {
	switch v := v.(type) {
	case map[string]any:
		for k, inner := range v {
			if strings.EqualFold(k, "masterKeyLog") {
				delete(v, k)
				continue
			}
			dropKeyLogs(inner)
		}
	case []any:
		for _, inner := range v {
			dropKeyLogs(inner)
		}
	}
}
