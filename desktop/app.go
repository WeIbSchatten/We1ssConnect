package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/wailsapp/wails/v2/pkg/options"
	wruntime "github.com/wailsapp/wails/v2/pkg/runtime"
	"github.com/xtls/libxray/share"
	"github.com/xtls/libxray/xray"
	xcore "github.com/xtls/xray-core/core"

	xraybridge "github.com/weibschatten/we1ssconnect/core"
)

const balancerTag = "main"

// Status mirrors the Android module's VpnStatus.
type Status struct {
	State string  `json:"state"`
	Error *string `json:"error"`
}

// App is bound to the frontend as window.go.main.App.
type App struct {
	ctx   context.Context
	dir   string
	store *store

	sess *session

	mu     sync.Mutex
	status Status
	// Set by the tray's Quit: only then does closing the window exit the app.
	quitting atomic.Bool
}

func NewApp() (*App, error) {
	base, err := os.UserConfigDir()
	if err != nil {
		return nil, err
	}
	dir := filepath.Join(base, "We1ssConnect")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return nil, err
	}
	s, err := openStore(filepath.Join(dir, "store.json"))
	if err != nil {
		return nil, err
	}
	a := &App{dir: dir, store: s, status: Status{State: "disconnected"}}
	a.sess = &session{
		setStatus: a.setStatus,
		proxy:     a.systemProxy,
		local:     localEngine{},
		launch: func() (engine, error) {
			h, err := launchHelper(dir)
			if err != nil {
				return nil, err
			}
			a.store.set(helperFlagKey, "on")
			return &trackedHelper{helperEngine: h, done: func() { a.store.set(helperFlagKey, "") }}, nil
		},
		configFor: func(phone, mode string) (string, error) {
			opt := configOptions{Mode: mode, GOOS: runtime.GOOS, IPv6: wantsIPv6(phone), ResolvedDNS: resolvedManagesDNS()}
			if mode == "vpn" && runtime.GOOS == "linux" && !opt.ResolvedDNS && a.ctx != nil {
				wruntime.EventsEmit(a.ctx, "warning", "dnsMayLeak")
			}
			return desktopConfig(phone, filepath.Join(dir, "geo"), opt)
		},
		probeEvery: 5 * time.Second,
	}
	return a, nil
}

// systemProxy switches the system proxy and remembers it, so a crash can be cleaned up.
func (a *App) systemProxy(on bool) error {
	if !on && a.store.get(proxyFlagKey) != "on" {
		return nil
	}
	if err := setSystemProxy(on); err != nil {
		return err
	}
	flag := ""
	if on {
		flag = "on"
	}
	a.store.set(proxyFlagKey, flag)
	return nil
}

// trackedHelper clears the helper flag once the helper was told to stop.
type trackedHelper struct {
	*helperEngine
	done func()
}

func (t *trackedHelper) Stop() error {
	err := t.helperEngine.Stop()
	t.done()
	return err
}

// wantsIPv6 reads the shared config's choice: its DNS asks for AAAA records only with IPv6 on.
func wantsIPv6(phone string) bool {
	var c struct {
		DNS struct {
			QueryStrategy string `json:"queryStrategy"`
		} `json:"dns"`
	}
	_ = json.Unmarshal([]byte(phone), &c)
	return c.DNS.QueryStrategy == "UseIP"
}

func (a *App) startup(ctx context.Context) {
	a.ctx = ctx
	// A crash while connected leaves the system proxy pointing at a dead port.
	if a.store.get(proxyFlagKey) == "on" {
		_ = setSystemProxy(false)
		a.store.set(proxyFlagKey, "")
	}
	// A helper that never got Stop died with the app; on Linux its DNS takeover may remain.
	if a.store.get(helperFlagKey) == "on" {
		a.store.set(helperFlagKey, "")
		if runtime.GOOS == "linux" {
			a.setStatus("error", errors.New("vpn-stale"))
		}
	}
	a.startTray()
}

// The close button hides the window to the tray; the VPN keeps running until Quit.
func (a *App) beforeClose(ctx context.Context) bool {
	if a.quitting.Load() {
		a.disconnect()
		return false
	}
	wruntime.WindowHide(ctx)
	return true
}

func (a *App) shutdown(ctx context.Context) { a.disconnect() }

func (a *App) secondInstance(options.SecondInstanceData) {
	wruntime.WindowUnminimise(a.ctx)
	wruntime.WindowShow(a.ctx)
}

func (a *App) setStatus(state string, err error) {
	a.mu.Lock()
	a.status = Status{State: state}
	if err != nil {
		msg := err.Error()
		a.status.Error = &msg
	}
	s := a.status
	a.mu.Unlock()
	if a.ctx != nil {
		wruntime.EventsEmit(a.ctx, "status", s)
	}
}

func (a *App) Status() Status {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.status
}

func (a *App) Platform() string { return runtime.GOOS + "-" + runtime.GOARCH }

// deviceName labels this computer in the client portal's device list.
func deviceName() string {
	name, _ := os.Hostname()
	return name
}

func (a *App) XrayVersion() string { return xcore.Version() }

func (a *App) ConvertShareLinks(text string) (string, error) {
	out, err := share.ConvertShareLinksToXrayJson(text, "")
	return string(out), err
}

func (a *App) ShareLinks(xrayJSON string) (string, error) {
	return share.ConvertXrayJsonToShareLinks([]byte(xrayJSON))
}

// Ping measures through each config's "proxy" outbound with nothing running.
func (a *App) Ping(configs []string, url string, timeoutSeconds int) ([]int64, error) {
	items := make([]xray.PingBatchItem, len(configs))
	for i, c := range configs {
		items[i] = xray.PingBatchItem{XrayJSON: c, OutboundTag: "proxy"}
	}
	results, err := xray.PingBatch(items, timeoutSeconds, url)
	if err != nil {
		return nil, err
	}
	out := make([]int64, len(results))
	for i, r := range results {
		out[i] = -1
		if r.Success {
			out[i] = r.Delay
		}
	}
	return out, nil
}

func (a *App) ServerPing(targetsJSON string, timeoutMs int) ([]int64, error) {
	var targets []pingTarget
	if err := json.Unmarshal([]byte(targetsJSON), &targets); err != nil {
		return nil, err
	}
	return measure(targets, time.Duration(timeoutMs)*time.Millisecond), nil
}

// Start connects in proxy mode (local SOCKS/HTTP and the system proxy) or VPN mode (a TUN
// run by the elevated helper, where the kill switch applies).
func (a *App) Start(config, title, target, mode string, killSwitch bool) {
	if mode != "vpn" {
		mode = "proxy"
	}
	go a.sess.start(config, target, mode, killSwitch)
}

func (a *App) disconnect() {
	if a.sess.current() != nil || a.Status().State != "disconnected" {
		a.sess.stop()
	}
}

func (a *App) Stop() { a.disconnect() }

func (a *App) KillSwitch(on bool) { a.sess.setKillSwitch(on) }

// VPNModeAvailable says whether this computer can run VPN mode, and why not.
func (a *App) VPNModeAvailable() map[string]any {
	if runtime.GOOS == "linux" && !pkexecAvailable() {
		return map[string]any{"ok": false, "reason": errNoPkexec.Error()}
	}
	return map[string]any{"ok": true, "reason": ""}
}

var errNotConnected = errors.New("not connected")

func (a *App) running() (engine, error) {
	if e := a.sess.current(); e != nil {
		return e, nil
	}
	return nil, errNotConnected
}

func (a *App) Observation() (string, error) {
	e, err := a.running()
	if err != nil {
		return "", err
	}
	return e.Observation()
}

func (a *App) BalancerTarget() (string, error) {
	e, err := a.running()
	if err != nil {
		return "", err
	}
	return e.BalancerTarget()
}

func (a *App) SetTarget(target string) error { return a.sess.setTarget(target) }

func (a *App) Traffic() (string, error) {
	e, err := a.running()
	if err != nil {
		return "", err
	}
	return e.Traffic()
}

// HTTPGet goes through the tunnel: through Xray's own client in proxy mode, and through the
// system's routes (which lead into the TUN) in VPN mode.
func (a *App) HTTPGet(url string, timeoutMs int) (string, error) {
	e := a.sess.current()
	if e == nil {
		return "", errNotConnected
	}
	if _, local := e.(localEngine); local {
		return xraybridge.HTTPGet(url, "", timeoutMs)
	}
	c := &http.Client{Timeout: time.Duration(timeoutMs) * time.Millisecond}
	res, err := c.Get(url)
	if err != nil {
		return "", err
	}
	defer res.Body.Close()
	b, err := io.ReadAll(io.LimitReader(res.Body, 1<<20))
	return string(b), err
}

// FetchResult carries what the subscription code reads from a response.
type FetchResult struct {
	Status  int               `json:"status"`
	Body    string            `json:"body"`
	Headers map[string]string `json:"headers"`
}

// Request makes subscription and client portal requests from Go, which the webview's CORS rules would block.
func (a *App) Request(method, url, userAgent string, headers map[string]string, body string) (*FetchResult, error) {
	var reader io.Reader
	if body != "" {
		reader = strings.NewReader(body)
	}
	req, err := http.NewRequest(method, url, reader)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", userAgent)
	for k, v := range headers {
		req.Header.Set(k, v)
	}
	res, err := (&http.Client{Timeout: 30 * time.Second}).Do(req)
	if err != nil {
		return nil, err
	}
	defer res.Body.Close()
	data, err := io.ReadAll(io.LimitReader(res.Body, 16<<20))
	if err != nil {
		return nil, err
	}
	out := map[string]string{}
	for k := range res.Header {
		out[strings.ToLower(k)] = res.Header.Get(k)
	}
	return &FetchResult{Status: res.StatusCode, Body: string(data), Headers: out}, nil
}

func (a *App) DownloadGeo(files map[string]string) (float64, error) {
	dir := filepath.Join(a.dir, "geo")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return 0, err
	}
	for name, url := range files {
		if err := download(url, filepath.Join(dir, filepath.Base(name)), nil); err != nil {
			return 0, err
		}
	}
	return a.GeoUpdatedAt(), nil
}

func (a *App) GeoUpdatedAt() float64 {
	var oldest time.Time
	for _, name := range []string{"geoip.dat", "geosite.dat"} {
		info, err := os.Stat(filepath.Join(a.dir, "geo", name))
		if err != nil || info.Size() == 0 {
			return 0
		}
		if oldest.IsZero() || info.ModTime().Before(oldest) {
			oldest = info.ModTime()
		}
	}
	return float64(oldest.UnixMilli())
}

// InstallUpdate downloads a release's installer and starts it; the app quits so it can be replaced.
func (a *App) InstallUpdate(url string) error {
	target := filepath.Join(os.TempDir(), filepath.Base(url))
	err := download(url, target, func(done, total int64) {
		wruntime.EventsEmit(a.ctx, "download", map[string]float64{"done": float64(done), "total": float64(total)})
	})
	if err != nil {
		return err
	}
	if err := launchInstaller(target); err != nil {
		return err
	}
	a.disconnect()
	wruntime.Quit(a.ctx)
	return nil
}

// OpenURL hands a link to the system, so tg:// links reach the Telegram app.
func (a *App) OpenURL(url string) error {
	if !strings.HasPrefix(url, "https://") && !strings.HasPrefix(url, "http://") && !strings.HasPrefix(url, "tg://") {
		return fmt.Errorf("not opening %q", url)
	}
	return openExternal(url)
}

func (a *App) LoadStore() map[string]string { return a.store.all() }

func (a *App) SaveItem(key string, value *string) error {
	if value == nil {
		return a.store.del(key)
	}
	return a.store.set(key, *value)
}

func download(url, target string, progress func(done, total int64)) error {
	res, err := (&http.Client{Timeout: 10 * time.Minute}).Get(url)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return fmt.Errorf("HTTP %d for %s", res.StatusCode, url)
	}
	tmp := target + ".part"
	f, err := os.Create(tmp)
	if err != nil {
		return err
	}
	var done, reported int64
	buf := make([]byte, 64<<10)
	for {
		n, rerr := res.Body.Read(buf)
		if n > 0 {
			if _, werr := f.Write(buf[:n]); werr != nil {
				f.Close()
				os.Remove(tmp)
				return werr
			}
			done += int64(n)
			if progress != nil && done-reported >= 512<<10 {
				reported = done
				progress(done, res.ContentLength)
			}
		}
		if errors.Is(rerr, io.EOF) {
			break
		}
		if rerr != nil {
			f.Close()
			os.Remove(tmp)
			return rerr
		}
	}
	if err := f.Close(); err != nil {
		return err
	}
	if done == 0 {
		os.Remove(tmp)
		return fmt.Errorf("empty file from %s", url)
	}
	if progress != nil {
		progress(done, res.ContentLength)
	}
	return os.Rename(tmp, target)
}
