import Foundation
import Network

/// The round trip to each server's own address, without going through it.
enum ServerPing {
  /// targets: [{"host", "port", "udp"} or null]; ms per target, -1 when unreachable.
  static func measure(_ targets: [Any], limit: TimeInterval) -> [Int] {
    var delays = [Int](repeating: -1, count: targets.count)
    let lock = NSLock()
    DispatchQueue.concurrentPerform(iterations: targets.count) { i in
      guard let target = targets[i] as? [String: Any], let host = target["host"] as? String else { return }
      let port = target["port"] as? Int ?? 443
      let udp = target["udp"] as? Bool ?? false
      // The best of two, so a slow first packet (radio waking up) does not count.
      let best = (0..<2).compactMap { _ in udp ? echo(host, limit) : connect(host, port, limit) }.min()
      lock.lock()
      delays[i] = best ?? -1
      lock.unlock()
    }
    return delays
  }

  private static func connect(_ host: String, _ port: Int, _ limit: TimeInterval) -> Int? {
    guard let port = NWEndpoint.Port(rawValue: UInt16(clamping: port)) else { return nil }
    let connection = NWConnection(host: NWEndpoint.Host(host), port: port, using: .tcp)
    defer { connection.cancel() }
    let done = DispatchSemaphore(value: 0)
    var start = DispatchTime.now()
    var delay: Int?
    connection.stateUpdateHandler = { state in
      switch state {
      case .preparing: start = .now()
      case .ready:
        delay = milliseconds(since: start)
        done.signal()
      case .failed, .waiting: done.signal()
      default: break
      }
    }
    connection.start(queue: DispatchQueue(label: "ping"))
    return done.wait(timeout: .now() + limit) == .success ? delay : nil
  }

  private static func milliseconds(since start: DispatchTime) -> Int {
    Int((DispatchTime.now().uptimeNanoseconds - start.uptimeNanoseconds) / 1_000_000)
  }

  /// ICMP for servers reached over UDP only (Hysteria2). iOS allows it without special rights.
  private static func echo(_ host: String, _ limit: TimeInterval) -> Int? {
    var hints = addrinfo()
    hints.ai_family = AF_INET
    hints.ai_socktype = SOCK_DGRAM
    var found: UnsafeMutablePointer<addrinfo>?
    guard getaddrinfo(host, nil, &hints, &found) == 0, let address = found else { return nil }
    defer { freeaddrinfo(found) }
    let fd = socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP)
    guard fd >= 0 else { return nil }
    defer { close(fd) }
    var wait = timeval(tv_sec: Int(limit), tv_usec: 0)
    setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &wait, socklen_t(MemoryLayout<timeval>.size))

    // Type 8, code 0, checksum, id (the system sets it), sequence 1.
    var packet: [UInt8] = [8, 0, 0, 0, 0, 0, 0, 1]
    let sum = ~UInt16(0x0800 + 0x0001)
    packet[2] = UInt8(sum >> 8)
    packet[3] = UInt8(sum & 0xff)
    let start = DispatchTime.now()
    let sent = sendto(fd, packet, packet.count, 0, address.pointee.ai_addr, address.pointee.ai_addrlen)
    var buffer = [UInt8](repeating: 0, count: 256)
    guard sent == packet.count, recv(fd, &buffer, buffer.count, 0) > 0 else { return nil }
    return milliseconds(since: start)
  }
}
