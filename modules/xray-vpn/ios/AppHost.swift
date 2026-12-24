import NetworkExtension
import UIKit
import We1ssCore
import We1ssRust

/// What the logic in Rust needs from iOS: the VPN extension, Xray and the system's prompt.
final class AppHost {
  static let shared = AppHost()

  /// Events for the screens: a name and its data as JSON.
  var onEvent: ((String, String) -> Void)?
  private var started = false
  private var manager: NETunnelProviderManager?
  private let lock = NSLock()

  /// Opens the app's data once per process; a reloaded page finds it open.
  func start() {
    lock.lock()
    defer { lock.unlock() }
    guard !started else { return }
    watchTheTunnel()
    // The status has to be right from the first screen, and only iOS knows it.
    let loaded = DispatchSemaphore(value: 0)
    NETunnelProviderManager.loadAllFromPreferences { [self] found, _ in
      manager = found?.first
      loaded.signal()
    }
    _ = loaded.wait(timeout: .now() + 3)

    let data = Shared.folder.appendingPathComponent("app", isDirectory: true)
    let setup: [String: Any] = [
      "data": data.path,
      "geo": Shared.geo.path,
      "version": Self.version,
      "device": [
        "name": UIDevice.current.name, "abi": "ios",
        "updates": FileManager.default.temporaryDirectory.appendingPathComponent("updates").path,
        "language": Locale.preferredLanguages.first ?? "en",
      ],
    ]
    guard let json = try? JSONSerialization.data(withJSONObject: setup) else { return }
    let opened = Self.take(
      we1ss_init(
        { question, args in strdup(AppHost.shared.ask(String(cString: question!), String(cString: args!))) },
        { name, data in AppHost.shared.onEvent?(String(cString: name!), String(cString: data!)) },
        String(data: json, encoding: .utf8)))
    started = !opened.hasPrefix(#"{"error""#)
    if !started { Shared.log("the data did not open: \(opened)") }
  }

  static let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"

  /// A command of the screens. It blocks, so never on the main thread.
  func call(_ command: String, _ args: String) -> String {
    let result = Self.take(we1ss_call(command, args))
    if result.hasPrefix(#"{"error""#) { Shared.log("\(command): \(result)") }
    return result
  }

  private static func take(_ text: UnsafeMutablePointer<CChar>?) -> String {
    guard let text else { return #"{"error":{"code":"core","message":"no answer"}}"# }
    defer { we1ss_free(text) }
    return String(cString: text)
  }

  // MARK: questions from Rust, on its own threads

  private func ask(_ question: String, _ args: String) -> String {
    answer {
      do {
        return try reply(question, try json(args) as? [String: Any] ?? [:])
      } catch {
        // Xray's message about a link can quote the key in it.
        throw question == "convert" ? Failure(code: "no_servers", message: "no servers found") : error
      }
    }
  }

  private func reply(_ question: String, _ args: [String: Any]) throws -> Any? {
    switch question {
    case "status": return status()
    case "allow_vpn": return try allow()
    case "start":
      guard Shared.hasGroup else {
        throw Failure(message: "this copy is signed without the app group \(Shared.group)")
      }
      Shared.request = args
      if isUp {
        _ = try tell("reload", [:])
      } else {
        Shared.state = nil
        try connection().startVPNTunnel()
      }
      return nil
    case "stop":
      manager?.connection.stopVPNTunnel()
      return nil
    case "set_target":
      guard isUp, try tell("set_target", args) as? Bool == true else { return false }
      Shared.request = Shared.request?.merging(args) { _, new in new }
      return true
    case "set_kill_switch":
      let on = args["on"] as? Bool ?? false
      Shared.request = Shared.request?.merging(["killSwitch": on]) { _, new in new }
      if isUp { _ = try tell(question, args) }
      return nil
    case "forget_connection":
      Shared.request = nil
      return nil
    case "traffic", "observation", "balancer_target", "fetch": return try tell(question, args)
    // The app's own traffic goes through the tunnel; the extension's does not.
    case "server_pings":
      if isUp { return try tell(question, args) }
      return ServerPing.measure(args["targets"] as? [Any] ?? [], limit: Double(args["ms"] as? Int ?? 3000) / 1000)
    case "xray_version": return (try xray("xrayVersion") as? [String: Any])?["version"]
    case "convert": return try xray("convertShareLinksToXrayJson", ["text": args["text"] ?? ""])
    case "share_links":
      let found = try xray("convertXrayJsonToShareLinks", ["xrayJson": args["config"] ?? ""]) as? [String: Any]
      return found?["links"]
    case "ping":
      let configs = (args["configs"] as? [String] ?? []).map { ["xrayJson": $0, "outboundTag": "proxy"] }
      let payload: [String: Any] = [
        "configs": configs, "url": args["url"] ?? "", "timeout": args["seconds"] ?? 5,
      ]
      let results = (try xray("pingBatch", payload) as? [String: Any])?["results"] as? [[String: Any]] ?? []
      return results.map { $0["success"] as? Bool == true ? $0["delay"] as? Int ?? -1 : -1 }
    case "old_data": return [String: Any]()
    case "forget_old_data": return nil
    default: throw Failure(message: "no such question: \(question)")
    }
  }

  /// libXray's JSON interface, which works without a running instance.
  private func xray(_ method: String, _ payload: [String: Any]? = nil) throws -> Any? {
    var request: [String: Any] = ["apiVersion": 3, "method": method]
    request["payload"] = payload
    let data = try JSONSerialization.data(withJSONObject: request)
    let answer = try json(LibXrayInvoke(String(data: data, encoding: .utf8))) as? [String: Any] ?? [:]
    guard answer["success"] as? Bool == true else {
      throw Failure(message: answer["error"] as? String ?? "\(method) failed")
    }
    return answer["data"]
  }

  // MARK: the VPN extension

  private var isUp: Bool {
    switch manager?.connection.status {
    case .connected, .connecting, .reasserting: return true
    default: return false
    }
  }

  /// iOS says whether the extension runs, the extension whether Xray and the server work.
  private func status() -> [String: Any] {
    let said = Shared.state
    let error = said?["error"] ?? NSNull()
    switch manager?.connection.status {
    case .connected: return ["state": said?["state"] ?? "connected", "error": error]
    case .connecting, .reasserting: return ["state": "connecting", "error": NSNull()]
    case .disconnecting: return ["state": "disconnected", "error": NSNull()]
    default:
      let failed = said?["state"] as? String == "error"
      return ["state": failed ? "error" : "disconnected", "error": failed ? error : NSNull()]
    }
  }

  private func watchTheTunnel() {
    NotificationCenter.default.addObserver(forName: .NEVPNStatusDidChange, object: nil, queue: nil) { _ in
      AppHost.shared.tellStatus()
    }
    let center = CFNotificationCenterGetDarwinNotifyCenter()
    CFNotificationCenterAddObserver(
      center, nil, { _, _, _, _, _ in AppHost.shared.tellStatus() }, Shared.group + ".state" as CFString, nil,
      .deliverImmediately)
  }

  private func tellStatus() {
    guard let data = try? JSONSerialization.data(withJSONObject: status()) else { return }
    onEvent?("status", String(data: data, encoding: .utf8) ?? "")
  }

  private func connection() throws -> NEVPNConnection {
    guard let manager else { throw Failure(code: "vpn_denied", message: "no VPN configuration") }
    return manager.connection
  }

  /// Adds the VPN configuration; iOS asks the user the first time. False when the user refused.
  private func allow() throws -> Bool {
    // The user may have changed or removed the configuration in Settings meanwhile.
    let loaded = DispatchSemaphore(value: 0)
    var found: NETunnelProviderManager?
    NETunnelProviderManager.loadAllFromPreferences { all, _ in
      found = all?.first
      loaded.signal()
    }
    loaded.wait()
    let manager = found ?? NETunnelProviderManager()
    let settings = NETunnelProviderProtocol()
    settings.providerBundleIdentifier = (Bundle.main.bundleIdentifier ?? "") + ".tunnel"
    settings.serverAddress = "We1ssConnect"
    manager.protocolConfiguration = settings
    manager.localizedDescription = "We1ssConnect"
    manager.isEnabled = true
    if let error = wait({ manager.saveToPreferences(completionHandler: $0) }) {
      Shared.log("the VPN configuration was not saved: \(error.localizedDescription)")
      return false
    }
    // A configuration saved for the first time cannot start until it is read back.
    if let error = wait({ manager.loadFromPreferences(completionHandler: $0) }) { throw error }
    self.manager = manager
    return true
  }

  private func wait(_ work: (@escaping (Error?) -> Void) -> Void) -> Error? {
    let done = DispatchSemaphore(value: 0)
    var failure: Error?
    work {
      failure = $0
      done.signal()
    }
    done.wait()
    return failure
  }

  private func tell(_ question: String, _ args: [String: Any]) throws -> Any? {
    guard let session = try connection() as? NETunnelProviderSession, isUp else { throw Failure(message: "not connected") }
    let message = try JSONSerialization.data(withJSONObject: ["question": question, "args": args])
    let done = DispatchSemaphore(value: 0)
    var reply: Data?
    try session.sendProviderMessage(message) {
      reply = $0
      done.signal()
    }
    // Many servers that do not answer take the longest.
    guard done.wait(timeout: .now() + 90) == .success, let reply else { throw Failure(message: "the VPN did not answer") }
    let answer = try JSONSerialization.jsonObject(with: reply) as? [String: Any] ?? [:]
    if let error = answer["error"] as? [String: Any] {
      throw Failure(code: error["code"] as? String ?? "core", message: error["message"] as? String ?? "")
    }
    return answer["ok"].flatMap { $0 is NSNull ? nil : $0 }
  }
}
