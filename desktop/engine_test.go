package main

import "testing"

// A real in-process Xray: reconnects and the kill switch's blackhole both start over a
// running instance, which the core itself refuses.
func TestLocalEngineStartReplacesARunningInstance(t *testing.T) {
	cfg := `{"outbounds":[{"tag":"direct","protocol":"freedom"}]}`
	e := localEngine{}
	t.Cleanup(func() { _ = e.Stop() })
	if err := e.Start(cfg, ""); err != nil {
		t.Fatalf("first start: %v", err)
	}
	if err := e.Start(cfg, ""); err != nil {
		t.Fatalf("second start over a running instance: %v", err)
	}
	if !e.Running() {
		t.Error("not running after the second start")
	}
}
