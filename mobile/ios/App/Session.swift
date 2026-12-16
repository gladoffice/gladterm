import Foundation
import Combine

enum Destination {
    case ssh(Host)
    case share(String)
}

// Synchronous UniFFI calls share one connection. Keeping them on a separate
// actor also prevents new input from overtaking a refresh or a release.
private actor Link {
    private var client: Mobile?

    func open(_ destination: Destination) throws -> Catalog {
        try Task.checkCancellation()
        let connection: Mobile
        switch destination {
        case .ssh(let host):
            let key = try DeviceKey.load()
            connection = try Mobile(host: host.host, port: host.port, user: host.user,
                                    fingerprint: host.fingerprint, secret: key.secret)
        case .share(let code):
            connection = try connectPair(invitation: code)
        }
        let catalog = try connection.sessions()
        client = connection
        return catalog
    }

    func run<T>(_ action: (Mobile) throws -> T) throws -> T {
        try Task.checkCancellation()
        guard let client else { throw CancellationError() }
        return try action(client)
    }
}

@MainActor
final class Session: ObservableObject {
    @Published private(set) var catalog: Catalog?
    @Published private(set) var terminal: (id: UInt64, screen: Snapshot)?
    @Published private(set) var busy = false
    @Published var notice: String?
    @Published var draft = ""

    private var link: Link?
    private var operation: Task<Void, Never>?

    func disconnect() {
        operation?.cancel()
        link = nil
        catalog = nil
        terminal = nil
        draft = ""
        busy = false
    }

    func connect(_ target: Destination) {
        link = Link()
        perform({ try await $0.open(target) }) { self.catalog = $0 }
    }

    func sessions() {
        perform({ try await $0.run { try $0.sessions() } }) { result in
            self.terminal = nil
            self.draft = ""
            self.catalog = result
        }
    }

    func watch(_ id: UInt64) {
        perform({ try await $0.run { try $0.watch(id: id) } }) { self.terminal = (id, $0) }
    }

    func update(_ action: @escaping (Mobile) throws -> Snapshot) {
        guard let id = terminal?.id else { return }
        perform({ try await $0.run(action) }) { frame in
            if !frame.controlled { self.draft = "" }
            self.terminal = (id, frame)
        }
    }

    func sendDraft(revision: UInt64) {
        let text = draft
        write(clearDraft: true) { try $0.send(text: text, revision: revision) }
    }

    func press(_ key: TerminalKey, revision: UInt64) {
        write { try $0.press(key: key, revision: revision) }
    }

    private func write(clearDraft: Bool = false, _ action: @escaping (Mobile) throws -> Void) {
        guard let id = terminal?.id else { return }
        perform({ link in
            try await link.run {
                try action($0)
                return try $0.poll()
            }
        }) { screen in
            if clearDraft { self.draft = "" }
            if let screen { self.terminal = (id, screen) }
        }
    }

    private func perform<T>(_ action: @escaping (Link) async throws -> T,
                            apply: @escaping (T) -> Void) {
        guard !busy, let link else { return }
        busy = true
        notice = nil
        operation = Task {
            do {
                let value = try await action(link)
                guard !Task.isCancelled else { return }
                apply(value)
            } catch {
                guard !Task.isCancelled else { return }
                if case MobileError.Disconnected = error { disconnect() }
                notice = message(error)
            }
            if !Task.isCancelled { busy = false }
        }
    }

    func monitor(_ id: UInt64) async {
        while !Task.isCancelled {
            do {
                try await Task.sleep(nanoseconds: 500_000_000)
                guard let link, terminal?.id == id else { return }
                if busy { continue }
                if let screen = try await link.run({ try $0.poll() }),
                   !Task.isCancelled, self.link === link, let current = terminal,
                   current.id == id, current.screen.controlled == screen.controlled,
                   current.screen.revision < screen.revision {
                    terminal = (id, screen)
                }
            } catch {
                guard !Task.isCancelled, terminal?.id == id else { return }
                disconnect()
                notice = message(error)
                return
            }
        }
    }
}
