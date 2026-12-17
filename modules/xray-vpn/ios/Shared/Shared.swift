import Foundation

/// What the app and the VPN extension leave for each other: the extension runs without the app when
/// iOS starts it.
enum Shared {
  /// Whoever signs the app with another team needs a group of their own, so it is in Info.plist.
  static let group =
    Bundle.main.object(forInfoDictionaryKey: "We1ssAppGroup") as? String ?? "group.com.we1bschatten.we1ssconnect"

  /// Without the group the app and the extension cannot see each other's files.
  static let hasGroup = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) != nil

  static let folder: URL = {
    let files = FileManager.default
    let folder =
      files.containerURL(forSecurityApplicationGroupIdentifier: group)
      ?? files.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    try? files.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
  }()

  /// Where geoip.dat and geosite.dat for the routing rules live.
  static let geo = folder.appendingPathComponent("geo", isDirectory: true)
  private static let requestFile = folder.appendingPathComponent("request.json")
  private static let stateFile = folder.appendingPathComponent("state.json")
  private static let logFile = folder.appendingPathComponent("log.txt")

  /// The last connection the user asked for: title, config, target, killSwitch.
  static var request: [String: Any]? {
    get { read(requestFile) }
    set { write(newValue, to: requestFile) }
  }

  /// The extension's own word about the tunnel: {state, error}.
  static var state: [String: Any]? {
    get { read(stateFile) }
    set { write(newValue, to: stateFile) }
  }

  private static func read(_ file: URL) -> [String: Any]? {
    guard let data = try? Data(contentsOf: file) else { return nil }
    return try? JSONSerialization.jsonObject(with: data) as? [String: Any]
  }

  private static func write(_ value: [String: Any]?, to file: URL) {
    guard let value, let data = try? JSONSerialization.data(withJSONObject: value) else {
      try? FileManager.default.removeItem(at: file)
      return
    }
    // On-demand connections start before the first unlock after a reboot is over.
    try? data.write(to: file, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    // The keys of servers stay on this device.
    var kept = URLResourceValues()
    kept.isExcludedFromBackup = true
    var file = file
    try? file.setResourceValues(kept)
  }

  // MARK: the log

  // Ids and keys are long runs of letters and digits; hosts and IP addresses have dots or colons.
  private static let secrets = [
    #"\b[a-z][a-z0-9+.-]*://\S+"#,
    #"\[?[0-9a-f]{0,4}(:[0-9a-f]{0,4}){3,}\]?(:\d+)?"#,
    #"\[?[0-9a-f]{1,4}::[0-9a-f]{0,4}\]?(:\d+)?"#,
    #"[0-9a-f]{8}-[0-9a-f-]{27}"#,
    #"[\p{L}\d_-]+(\.[\p{L}\d_-]+)+(:\d+)?"#,
    #"[A-Za-z0-9+/_=-]{20,}"#,
    #"\b[\w-]+:\d{2,5}\b"#,
    #"\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{6,16}\b"#,
  ]

  static func clean(_ text: String) -> String {
    secrets.reduce(text) { out, secret in
      out.replacingOccurrences(of: secret, with: "…", options: [.regularExpression, .caseInsensitive])
    }
  }

  /// A short log the user can send when something fails. It names no servers, keys or addresses.
  static func log(_ text: String) {
    let time = DateFormatter()
    time.locale = Locale(identifier: "en_US_POSIX")
    time.dateFormat = "MM-dd HH:mm:ss"
    let line = "\(time.string(from: Date())) \(clean(text).prefix(400))\n"
    var kept = (try? String(contentsOf: logFile, encoding: .utf8)) ?? ""
    if kept.utf8.count > 128 * 1024 { kept = String(kept.suffix(64 * 1024)) }
    try? (kept + line).write(to: logFile, atomically: true, encoding: .utf8)
  }

  /// A copy for another app to read, with the version and the phone on top.
  static func exportLog(about: String) -> URL? {
    let file = FileManager.default.temporaryDirectory.appendingPathComponent("we1ssconnect-log.txt")
    let text = (try? String(contentsOf: logFile, encoding: .utf8)) ?? ""
    return (try? (about + "\n\n" + text).write(to: file, atomically: true, encoding: .utf8)).map { file }
  }
}

/// A failure with the code the screens have a text for.
struct Failure: Error {
  var code = "core"
  let message: String
}

/// {"ok": value} or {"error": {code, message}}, the way Rust reads answers.
func answer(_ body: () throws -> Any?) -> String {
  let result: [String: Any]
  do {
    result = ["ok": try body() ?? NSNull()]
  } catch let failure as Failure {
    result = ["error": ["code": failure.code, "message": failure.message]]
  } catch {
    result = ["error": ["code": "core", "message": error.localizedDescription]]
  }
  let data = try? JSONSerialization.data(withJSONObject: result, options: [.fragmentsAllowed])
  return data.flatMap { String(data: $0, encoding: .utf8) } ?? #"{"error":{"code":"core","message":"bad answer"}}"#
}

func json(_ text: String) throws -> Any {
  try JSONSerialization.jsonObject(with: Data(text.utf8), options: [.fragmentsAllowed])
}
