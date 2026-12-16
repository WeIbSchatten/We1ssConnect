import ExpoModulesCore
import UIKit

/// The way from the screens to the logic in Rust (rust/mobile).
public class XrayVpnModule: Module {
  public func definition() -> ModuleDefinition {
    Name("XrayVpn")

    // {name, data}: what Rust tells the screens, with the data as JSON.
    Events("onEvent")

    OnCreate {
      AppHost.shared.onEvent = { [weak self] name, data in
        self?.sendEvent("onEvent", ["name": name, "data": data])
      }
      AppHost.shared.start()
    }

    // What the screens draw first, before any answer could come back.
    Function("snapshot") { () -> String in AppHost.shared.call("snapshot", "null") }

    // Commands wait for the network or for the user, so each has a thread of its own.
    AsyncFunction("call") { (command: String, args: String, promise: Promise) in
      Thread { promise.resolve(AppHost.shared.call(command, args)) }.start()
    }

    // Hands the log to an app of the user's choice.
    Function("shareLog") {
      let device = UIDevice.current
      let about = "We1ssConnect \(AppHost.version), \(device.systemName) \(device.systemVersion), \(device.model)"
      DispatchQueue.main.async { [weak self] in
        guard let file = Shared.exportLog(about: about),
          let screen = self?.appContext?.utilities?.currentViewController()
        else { return }
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        // On an iPad the sheet needs a place to come from.
        sheet.popoverPresentationController?.sourceView = screen.view
        sheet.popoverPresentationController?.sourceRect = CGRect(
          x: screen.view.bounds.midX, y: screen.view.bounds.midY, width: 0, height: 0)
        screen.present(sheet, animated: true)
      }
    }
  }
}
