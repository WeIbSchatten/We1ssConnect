// we1ssconnect-core runs Xray for the desktop app: on the app's standard input and output, or
// with --tun as administrator for VPN mode.
package main

import (
	"fmt"
	"os"

	"github.com/weibschatten/we1ssconnect/core/helper"
)

func main() {
	var err error
	if len(os.Args) > 1 && os.Args[1] == "--tun" {
		err = helper.RunElevated(os.Args[2:])
	} else {
		err = helper.RunLocal(os.Stdin, os.Stdout)
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(2)
	}
}
