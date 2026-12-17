package helper

import (
	"os"
	"strings"
	"testing"

	"github.com/xtls/xray-core/infra/conf/serial"
)

// The files are what the desktop app makes; rust/engine/tests/desktop.rs keeps them current.
func TestXrayAcceptsTheDesktopConfigs(t *testing.T) {
	for _, name := range []string{"proxy", "windows", "linux", "macos", "blocked"} {
		raw, err := os.ReadFile("../../rust/fixtures/desktop-" + name + ".json")
		if err != nil {
			t.Fatal(err)
		}
		if _, err := serial.LoadJSONConfig(strings.NewReader(string(raw))); err != nil {
			t.Errorf("%s: Xray rejects the config: %v", name, err)
		}
	}
}
