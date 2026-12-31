import Foundation

@main
struct LinkTest {
  static func main() throws {
    let pinned = Host(host: "lab", port: 22, user: "me", fingerprint: "SHA256:x")
    let list = try Host.update(Data()) { $0 + [pinned] }
    precondition(try! Host.list(list) == [pinned])
    precondition((try? Host.update(Data("[{}]".utf8)) { $0 + [pinned] }) == nil)
    let identity = try generateIdentity()
    let control = CommandLine.arguments.last == "write"
    let line = Host.authorization(publicKey: identity.publicKey, control: control)
    print(line)
    fflush(stdout)
    let port = UInt16(readLine()!)!
    let fingerprint = readLine()!
    let server = "127.0.0.1"
    let observed = try hostFingerprint(host: server, port: port)
    precondition(observed == fingerprint)
    let h = Host(host: server, port: port, user: "gladterm", fingerprint: fingerprint)
    let app = try Mobile(
      host: h.host, port: h.port, user: h.user,
      fingerprint: h.fingerprint, secret: identity.secret)
    let sessions = try app.sessions()
    precondition(sessions.writable == control && sessions.entries.count == 1)
    precondition(sessions.entries[0].program == "bash" && sessions.entries[0].state == "running")
    let screen = try app.watch(id: sessions.entries.first!.id)
    precondition(!screen.controlled)
    if !control {
      do {
        _ = try app.claim()
        preconditionFailure("read-only allowed control")
      } catch MobileError.Rejected(let reason) {
        precondition(!reason.isEmpty)
        print("Swift read-only bridge OK")
      }
      return
    }
    let owned = try app.claim()
    precondition(owned.controlled)
    try app.send(text: "echo Swift手机", revision: owned.revision)
    func wait(_ text: String, atEnd: Bool = false) throws -> Snapshot {
      for _ in 0..<50 {
        if let frame = try app.poll(),
          atEnd ? frame.text.hasSuffix(text) : frame.text.contains(text) { return frame }
        usleep(100_000)
      }
      fatalError("terminal output not received")
    }
    let typed = try wait("echo Swift手机")
    try app.press(key: .enter, revision: typed.revision)
    let done = try wait("\nSwift手机\n$")
    try app.press(key: .up, revision: done.revision)
    let history = try wait("\n$ echo Swift手机")
    try app.press(key: .down, revision: history.revision)
    _ = try wait("\nSwift手机\n$", atEnd: true)
    let released = try app.release()
    precondition(!released.controlled)
    print("Swift input, history and release OK")
  }
}
