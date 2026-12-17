import NetworkExtension
import We1ssCore

/// The VPN itself. Xray reads packets straight from the tunnel through its own "tun" inbound. iOS
/// keeps this process out of the tunnel and may start it without the app.
class PacketTunnelProvider: NEPacketTunnelProvider {
  /// The shared code's PING_URL; the kill switch asks it through the tunnel.
  private static let probeURL = "https://www.gstatic.com/generate_204"
  private static let balancer = "main"
  /// iOS ends an extension that takes more than 50 MB in all.
  private static let memoryMegabytes = 30

  // One queue for starts, retries and checks, so they never overlap.
  private let queue = DispatchQueue(label: "we1ssconnect.tunnel")
  private var request: [String: Any] = [:]
  private var attempts = 0
  private var retry: DispatchWorkItem?
  private var probe: DispatchSourceTimer?
  private var failures = 0
  private var stopped = false

  private var killSwitch: Bool { request["killSwitch"] as? Bool ?? false }

  override func startTunnel(options: [String: NSObject]?, completionHandler: @escaping (Error?) -> Void) {
    XraybridgeLimitMemory(Self.memoryMegabytes)
    guard Shared.request != nil else {
      publish("error", "no server was chosen yet")
      completionHandler(Failure(message: "no server was chosen yet"))
      return
    }
    publish("connecting")
    setTunnelNetworkSettings(Self.settings()) { [self] error in
      queue.async { [self] in
        if let error {
          publish("error", error.localizedDescription)
          completionHandler(error)
          return
        }
        // Read here: the app may have asked for another server while iOS set the tunnel up.
        request = Shared.request ?? [:]
        // With the kill switch a failed start still holds the tunnel, so it counts as started.
        let failure = connect()
        completionHandler(killSwitch ? nil : failure)
      }
    }
  }

  override func stopTunnel(with reason: NEProviderStopReason, completionHandler: @escaping () -> Void) {
    queue.async { [self] in
      stopped = true
      cancelRetry()
      stopProbe()
      _ = XraybridgeStop(nil)
      publish("disconnected")
      completionHandler()
    }
  }

  private static func settings() -> NEPacketTunnelNetworkSettings {
    let settings = NEPacketTunnelNetworkSettings(tunnelRemoteAddress: "127.0.0.1")
    let v4 = NEIPv4Settings(addresses: ["172.19.0.1"], subnetMasks: ["255.255.255.252"])
    v4.includedRoutes = [.default()]
    // IPv6 goes into the tunnel even when it is off: nothing else would stop it from going around.
    let v6 = NEIPv6Settings(addresses: ["fdfe:dcba:9876::1"], networkPrefixLengths: [126])
    v6.includedRoutes = [.default()]
    settings.ipv4Settings = v4
    settings.ipv6Settings = v6
    // Answered by Xray's DNS outbound.
    let dns = NEDNSSettings(servers: ["172.19.0.2"])
    dns.matchDomains = [""]
    settings.dnsSettings = dns
    settings.mtu = 1500
    return settings
  }

  /// iOS does not hand the tunnel's descriptor over; it is the one utun socket of this process.
  private static func tunnelDescriptor() -> Int32? {
    var name = [CChar](repeating: 0, count: Int(IFNAMSIZ))
    return (0...1024).first { (fd: Int32) in
      var length = socklen_t(name.count)
      // SYSPROTO_CONTROL, UTUN_OPT_IFNAME
      return getsockopt(fd, 2, 2, &name, &length) == 0 && String(cString: name).hasPrefix("utun")
    }
  }

  private func connect() -> Failure? {
    cancelRetry()
    stopProbe()
    do {
      try startCore()
      attempts = 0
      publish("connected")
      startProbe()
      return nil
    } catch {
      let failure = error as? Failure ?? Failure(message: error.localizedDescription)
      coreFailed(failure.message)
      return failure
    }
  }

  private func startCore() throws {
    _ = XraybridgeStop(nil)
    guard let descriptor = Self.tunnelDescriptor() else { throw Failure(message: "no tunnel") }
    guard let text = request["config"] as? String, var config = try json(text) as? [String: Any] else {
      throw Failure(message: "config-rejected")
    }
    var environment = config["env"] as? [String: Any] ?? [:]
    environment["xray.tun.fd"] = String(descriptor)
    environment["xray.location.asset"] = Shared.geo.path
    config["env"] = environment
    let data = try JSONSerialization.data(withJSONObject: config)
    try go { XraybridgeStart(String(data: data, encoding: .utf8), $0) }
    if let target = request["target"] as? String, !target.isEmpty {
      try go { XraybridgeSetBalancerTarget(Self.balancer, target, $0) }
    }
  }

  // MARK: the kill switch

  /// With the kill switch the tunnel stays up with nothing reading it, so every packet is dropped.
  private func coreFailed(_ message: String) {
    _ = XraybridgeStop(nil)
    guard killSwitch else {
      publish("error", message)
      cancelTunnelWithError(Failure(message: message))
      return
    }
    publish("blocked", message)
    let again = DispatchWorkItem { [weak self] in
      guard let self, !stopped else { return }
      _ = connect()
    }
    retry = again
    let pauses = [2, 5, 10, 30]
    queue.asyncAfter(deadline: .now() + .seconds(pauses[min(attempts, pauses.count - 1)]), execute: again)
    attempts += 1
  }

  /// Three failed checks in a row mean the server is lost; the first success brings it back.
  private func startProbe() {
    guard killSwitch, probe == nil else { return }
    failures = 0
    let timer = DispatchSource.makeTimerSource(queue: queue)
    timer.schedule(deadline: .now() + 5, repeating: 5)
    timer.setEventHandler { [weak self] in
      guard let self else { return }
      let target = XraybridgeBalancerTarget(Self.balancer, nil)
      var delay: Int64 = -1
      let ok = XraybridgeDelay(Self.probeURL, target, 5000, &delay, nil) && delay >= 0
      if ok {
        if failures >= 3 { publish("connected") }
        failures = 0
      } else {
        failures += 1
        if failures == 3 { publish("blocked", "server unreachable") }
      }
    }
    timer.resume()
    probe = timer
  }

  private func stopProbe() {
    probe?.cancel()
    probe = nil
    failures = 0
  }

  private func cancelRetry() {
    retry?.cancel()
    retry = nil
  }

  // MARK: the app

  private func publish(_ state: String, _ error: String? = nil) {
    Shared.log("VPN \(state)" + (error.map { ": \($0)" } ?? ""))
    Shared.state = ["state": state, "error": error ?? NSNull()]
    let name = CFNotificationName(Shared.group + ".state" as CFString)
    CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(), name, nil, nil, true)
  }

  /// Questions of the app: {question, args}; what it knows of the running Xray is here.
  override func handleAppMessage(_ messageData: Data, completionHandler: ((Data?) -> Void)?) {
    let message = (try? JSONSerialization.jsonObject(with: messageData)) as? [String: Any] ?? [:]
    let question = message["question"] as? String ?? ""
    let args = message["args"] as? [String: Any] ?? [:]
    // Changes wait for each other; reading live data does not wait for a start.
    let changes = ["reload", "set_target", "set_kill_switch"].contains(question)
    (changes ? queue : DispatchQueue.global()).async { [self] in
      let text = answer { try reply(question, args) }
      completionHandler?(Data(text.utf8))
    }
  }

  private func reply(_ question: String, _ args: [String: Any]) throws -> Any? {
    switch question {
    case "reload":
      request = Shared.request ?? request
      publish("connecting")
      _ = connect()
      return nil
    case "set_target":
      guard XraybridgeIsRunning() else { return false }
      let target = args["target"] as? String ?? ""
      try go { XraybridgeSetBalancerTarget(Self.balancer, target, $0) }
      request["target"] = target
      return true
    case "set_kill_switch":
      let on = args["on"] as? Bool ?? false
      request["killSwitch"] = on
      if on {
        startProbe()
      } else {
        let lost = failures >= 3 || retry != nil
        cancelRetry()
        stopProbe()
        if lost { coreFailed("server unreachable") }
      }
      return nil
    case "traffic": return try json(go { XraybridgeTraffic($0) })
    case "observation": return try json(go { XraybridgeObservation($0) })
    case "balancer_target": return try go { XraybridgeBalancerTarget(Self.balancer, $0) }
    case "fetch": return try go { XraybridgeHTTPGet(args["url"] as? String, "", args["ms"] as? Int ?? 8000, $0) }
    case "server_pings":
      return ServerPing.measure(args["targets"] as? [Any] ?? [], limit: Double(args["ms"] as? Int ?? 3000) / 1000)
    default: throw Failure(message: "no such question: \(question)")
    }
  }
}

/// Go reports an error through the pointer.
@discardableResult
func go<T>(_ call: (NSErrorPointer) -> T) throws -> T {
  var error: NSError?
  let value = call(&error)
  if let error { throw Failure(message: error.localizedDescription) }
  return value
}
