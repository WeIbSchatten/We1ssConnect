//go:build !darwin

package helper

// takeSystemDNS has nothing to do: Xray takes the system's DNS over itself.
func takeSystemDNS(string) (func(), error) { return func() {}, nil }
