package helper

import (
	"github.com/xtls/libxray/share"
	"github.com/xtls/libxray/xray"
	xcore "github.com/xtls/xray-core/core"

	xraybridge "github.com/weibschatten/we1ssconnect/core"
)

// balancerTag is the balancer every config of the app has.
const balancerTag = "main"

// Xray is the Engine and the Tools on the real core.
type Xray struct{}

// Start replaces a running instance: reconnects and the kill switch's blackhole start over one.
func (Xray) Start(config, target string) error {
	_ = xraybridge.Stop()
	if err := xraybridge.Start(config); err != nil {
		return err
	}
	if target != "" {
		return xraybridge.SetBalancerTarget(balancerTag, target)
	}
	return nil
}
func (Xray) Stop() error                     { return xraybridge.Stop() }
func (Xray) SetTarget(target string) error   { return xraybridge.SetBalancerTarget(balancerTag, target) }
func (Xray) Traffic() (string, error)        { return xraybridge.Traffic() }
func (Xray) Observation() (string, error)    { return xraybridge.Observation() }
func (Xray) BalancerTarget() (string, error) { return xraybridge.BalancerTarget(balancerTag) }
func (Xray) Running() bool                   { return xraybridge.IsRunning() }
func (Xray) Version() string                 { return xcore.Version() }

func (Xray) Delay(url, outboundTag string, timeoutMs int) (int64, error) {
	return xraybridge.Delay(url, outboundTag, timeoutMs)
}

func (Xray) HTTPGet(url string, timeoutMs int) (string, error) {
	return xraybridge.HTTPGet(url, "", timeoutMs)
}

func (Xray) ConvertShareLinks(text string) (string, error) {
	out, err := share.ConvertShareLinksToXrayJson(text, "")
	return string(out), err
}

func (Xray) ShareLinks(xrayJSON string) (string, error) {
	return share.ConvertXrayJsonToShareLinks([]byte(xrayJSON))
}

// Ping measures through each config's "proxy" outbound; -1 marks one that did not answer.
func (Xray) Ping(configs []string, url string, timeoutSeconds int) ([]int64, error) {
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
