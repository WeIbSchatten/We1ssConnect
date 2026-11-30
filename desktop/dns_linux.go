package main

import (
	"os/exec"
	"strings"
)

// resolvedManagesDNS: Xray's DNS takeover goes through resolvectl and needs systemd-resolved running.
func resolvedManagesDNS() bool {
	out, err := exec.Command("systemctl", "is-active", "systemd-resolved").Output()
	if err != nil || strings.TrimSpace(string(out)) != "active" {
		return false
	}
	return exec.Command("resolvectl", "status").Run() == nil
}
