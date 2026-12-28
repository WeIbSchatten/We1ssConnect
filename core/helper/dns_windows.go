package helper

// takeSystemDNS has nothing to do: Xray takes the system's DNS over itself.
func takeSystemDNS(string) (func(), error) { return func() {}, nil }

const renewDNS = false

// systemServers: on Windows Xray resolves outside the tunnel itself.
func systemServers() []string { return nil }
