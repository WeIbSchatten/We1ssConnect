//go:build !darwin

package helper

import (
	"os"
	"runtime"
)

// takeSystemDNS has nothing to do: Xray takes the system's DNS over itself.
func takeSystemDNS(string) (func(), error) { return func() {}, nil }

// systemServers are the servers systemd-resolved asks; without it the system's DNS stays outside the
// tunnel and needs no care. On Windows Xray resolves outside the tunnel itself.
func systemServers() []string {
	if runtime.GOOS != "linux" {
		return nil
	}
	text, _ := os.ReadFile("/run/systemd/resolve/resolv.conf")
	return resolvConfServers(string(text))
}
