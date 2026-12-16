//go:build !windows

package helper

import "syscall"

func processAlive(pid int) bool { return syscall.Kill(pid, 0) == nil }
