package main

import (
	"errors"
	"os/exec"
	"syscall"
)

// elevate starts exe as root through pkexec (polkit asks for the password); the channel gets
// its exit code, which is 126 or 127 when the user dismisses or fails the prompt.
func elevate(exe string, args []string) (<-chan int, error) {
	pkexec, err := exec.LookPath("pkexec")
	if err != nil {
		return nil, errNoPkexec
	}
	cmd := exec.Command(pkexec, append([]string{exe}, args...)...)
	if err := cmd.Start(); err != nil {
		return nil, err
	}
	exited := make(chan int, 1)
	go func() {
		err := cmd.Wait()
		var exit *exec.ExitError
		switch {
		case err == nil:
			exited <- 0
		case errors.As(err, &exit):
			exited <- exit.ExitCode()
		default:
			exited <- -1
		}
	}()
	return exited, nil
}

func processAlive(pid int) bool { return syscall.Kill(pid, 0) == nil }

// pkexecAvailable tells the settings screen whether VPN mode can work at all.
func pkexecAvailable() bool {
	_, err := exec.LookPath("pkexec")
	return err == nil
}
