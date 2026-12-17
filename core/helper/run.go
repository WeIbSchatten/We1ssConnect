package helper

import (
	"bufio"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"runtime"
	"strconv"
	"strings"
	"sync"
	"time"
)

// RunLocal serves the app that started this process: the token is the first line of in, the
// chosen port goes to out, and the end of in means the app is gone.
func RunLocal(in io.Reader, out io.Writer) error {
	input := bufio.NewReader(in)
	line, err := input.ReadString('\n')
	token := strings.TrimSpace(line)
	if err != nil || len(token) < 32 {
		return errors.New("no token on the standard input")
	}
	ln, err := Listen(0)
	if err != nil {
		return err
	}
	x := Xray{}
	gone := make(chan struct{})
	go func() {
		_, _ = io.Copy(io.Discard, input)
		close(gone)
	}()
	if _, err := fmt.Fprintln(out, ln.Addr().(*net.TCPAddr).Port); err != nil {
		ln.Close()
		return err
	}
	// /stop ends only the connection here: the next one reuses the process.
	serve(ln, x, Handler(x, x, token, func() {}), gone)
	return nil
}

// RunElevated is the administrator's side of VPN mode: "<port> <tokenFile> <parentPID>". It
// stops Xray and exits when the app asks, or when the app's process is gone.
func RunElevated(args []string) error {
	if len(args) != 3 {
		return errors.New("usage: --tun <port> <tokenFile> <parentPID>")
	}
	port, err1 := strconv.Atoi(args[0])
	parent, err2 := strconv.Atoi(args[2])
	token, err3 := readToken(args[1])
	if err := errors.Join(err1, err2, err3); err != nil {
		return err
	}
	ln, err := Listen(port)
	if err != nil {
		return err
	}
	done := make(chan struct{})
	end := sync.OnceFunc(func() { close(done) })
	go func() {
		for processAlive(parent) {
			time.Sleep(2 * time.Second)
		}
		end()
	}()
	if runtime.GOOS != "windows" {
		resolveOutsideTheTunnel(systemServers)
	}
	vpn := newTunnel(Xray{})
	serve(ln, vpn, Handler(vpn, nil, token, end), done)
	return nil
}

func serve(ln net.Listener, e Engine, h http.Handler, done <-chan struct{}) {
	srv := &http.Server{Handler: h, ReadHeaderTimeout: 10 * time.Second}
	go func() { _ = srv.Serve(ln) }()
	<-done
	_ = e.Stop()
	// Lets the reply to /stop reach the app before the listener goes.
	time.Sleep(200 * time.Millisecond)
	_ = srv.Close()
}

// readToken reads the token the app left and removes the file, so it is on disk only until then.
func readToken(path string) (string, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return "", err
	}
	_ = os.Remove(path)
	token := strings.TrimSpace(string(raw))
	if len(token) < 32 {
		return "", errors.New("the token file is empty or cut")
	}
	return token, nil
}
