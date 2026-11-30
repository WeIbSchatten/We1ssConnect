// We1ssConnect for Windows and Linux: the phone app's interface (exported for the web
// by Expo) in a Wails window. Xray runs in this process as a local proxy, or in an
// elevated copy of it (--tun-helper) with a system-wide TUN in VPN mode.
package main

import (
	"embed"
	"log"
	"os"

	"github.com/wailsapp/wails/v2"
	"github.com/wailsapp/wails/v2/pkg/options"
	"github.com/wailsapp/wails/v2/pkg/options/assetserver"
	"github.com/wailsapp/wails/v2/pkg/options/linux"
	"github.com/wailsapp/wails/v2/pkg/options/windows"
)

//go:embed all:frontend/dist
var assets embed.FS

//go:embed build/appicon.png
var icon []byte

func main() {
	// The elevated copy started for VPN mode runs only Xray and never opens a window.
	if len(os.Args) > 1 && os.Args[1] == "--tun-helper" {
		os.Exit(runHelper(os.Args[2:]))
	}
	app, err := NewApp()
	if err != nil {
		log.Fatal(err)
	}
	err = wails.Run(&options.App{
		Title:            "We1ssConnect",
		Width:            460,
		Height:           860,
		MinWidth:         380,
		MinHeight:        600,
		BackgroundColour: &options.RGBA{R: 10, G: 10, B: 10, A: 255},
		AssetServer: &assetserver.Options{
			Assets:     assets,
			Middleware: app.injectState,
		},
		OnStartup:     app.startup,
		OnBeforeClose: app.beforeClose,
		OnShutdown:    app.shutdown,
		Bind:          []any{app},
		SingleInstanceLock: &options.SingleInstanceLock{
			UniqueId:               "com.we1bschatten.we1ssconnect",
			OnSecondInstanceLaunch: app.secondInstance,
		},
		Windows: &windows.Options{Theme: windows.SystemDefault},
		Linux:   &linux.Options{Icon: icon, ProgramName: "we1ssconnect"},
	})
	if err != nil {
		log.Fatal(err)
	}
}
