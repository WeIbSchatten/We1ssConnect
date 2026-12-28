package helper

import (
	"bytes"
	"errors"
	"fmt"
	"io"
	"os/exec"
	"strings"
	"syscall"
	"time"
)

const dnsKey = "State:/Network/Service/We1ssConnect/DNS"

// takeSystemDNS points macOS at an address inside the tunnel: Xray leaves the system's DNS alone,
// and a resolver in the local network, such as a router, would be asked past the tunnel. The entry
// lives as long as the scutil that made it, so it goes away even when this process is killed.
func takeSystemDNS(server string) (func(), error) {
	// Xray opens the tunnel without close-on-exec: the child would hold it open and keep the next
	// connection from using its name.
	for fd := 3; fd < 1024; fd++ {
		syscall.CloseOnExec(fd)
	}
	cmd := exec.Command("/usr/sbin/scutil")
	var out bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, &out
	in, err := cmd.StdinPipe()
	if err != nil {
		return nil, err
	}
	if err := cmd.Start(); err != nil {
		return nil, err
	}
	release := func() {
		_ = in.Close()
		_ = cmd.Wait()
	}
	_, err = io.WriteString(in, fmt.Sprintf("d.init\nd.add ServerAddresses * %s\nd.add SupplementalMatchDomains * \"\"\nadd %s temporary\n", server, dnsKey))
	if err != nil {
		release()
		return nil, err
	}
	for range 20 {
		if found, _ := exec.Command("/usr/sbin/scutil", "--dns").Output(); strings.Contains(string(found), server) {
			return release, nil
		}
		time.Sleep(100 * time.Millisecond)
	}
	release()
	return nil, errors.New("the system did not take the DNS server: " + strings.TrimSpace(out.String()))
}

const renewDNS = false

// systemServers are the DNS servers of every interface but the tunnel.
func systemServers() []string {
	out, _ := exec.Command("/usr/sbin/scutil", "--dns").Output()
	return scutilServers(string(out))
}
