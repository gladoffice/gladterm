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
            try Task.checkCancellation()
            connection = try Mobile(host: host.host, port: host.port, user: host.user,
                                    fingerprint: host.fingerprint, secret: key.secret)
        case .share(let code):
            connection = try connectPair(invitation: code)
        }
        try Task.checkCancellation()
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
    // No host answered, so the invitation still counts.
    @Published private(set) var retry = false
    @Published var notice: String?
    @Published var draft = ""

    private var link: Link?
    private var operation: Task<Void, Never>?

    func disconnect() {
        operation?.cancel()
        notice = nil
        link = nil
        catalog = nil
        terminal = nil
        draft = ""
        busy = false
    }

    func connect(_ target: Destination) {
        link = Link()
        retry = false
        perform({ try await $0.open(target) }) { self.catalog = $0 }
    }

    func sessions() { list(notice: nil) }

    private func list(notice: String?) {
        perform({ try await $0.run { try $0.sessions() } }) { result in
            self.terminal = nil
            self.draft = ""
            self.catalog = result
            self.notice = notice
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
        guard !busy, link != nil, terminal != nil, !draft.isEmpty else { return }
        let text = draft
        // The field stays enabled to keep the keyboard open. Take the text out so
        // it cannot be sent twice. Put it back only if the host refuses it.
        draft = ""
        write({ try $0.send(text: text, revision: revision) },
              refused: { self.draft = text + self.draft })
    }

    func press(_ key: TerminalKey, revision: UInt64) {
        write({ try $0.press(key: key, revision: revision) })
    }

    private func write(_ action: @escaping (Mobile) throws -> Void,
                       refused: @escaping () -> Void = {}) {
        guard let id = terminal?.id else { return }
        perform({ link in
            try await link.run { client -> Result<Snapshot?, Error> in
                try action(client)
                // The host accepted the input. A failed poll must not restore it.
                try Task.checkCancellation()
                return Result { try client.poll() }
            }
        }, apply: { result in
            switch result {
            case .success(let screen):
                if let screen { self.terminal = (id, screen) }
            case .failure(let error):
                self.pollFailed(error)
            }
        }, refused: refused)
    }

    private func perform<T>(_ action: @escaping (Link) async throws -> T,
                            apply: @escaping (T) -> Void,
                            refused: @escaping () -> Void = {}) {
        guard !busy, let link else { return }
        busy = true
        notice = nil
        operation = Task {
            do {
                let value = try await action(link)
                guard !Task.isCancelled else { return }
                busy = false
                apply(value)
            } catch {
                guard !Task.isCancelled else { return }
                busy = false
                if case MobileError.Rejected = error { refused() }
                if case MobileError.Disconnected = error { disconnect() }
                // The shared client adds a detail if the host had already answered.
                if case MobileError.Disconnected(
                    "Could not connect. Check the network and scan a new code from GladTerm.") = error {
                    retry = true
                } else {
                    notice = message(error)
                }
            }
        }
    }

    private func pollFailed(_ error: Error) {
        let reason = message(error)
        if case MobileError.Rejected = error {
            // Only this session is gone. A one-time connection cannot be reopened.
            list(notice: reason)
        } else {
            disconnect()
            notice = reason
        }
    }

    // A host closes a paired connection that is silent for 30 seconds.
    func refreshList() async {
        while !Task.isCancelled {
            do {
                try await Task.sleep(nanoseconds: 10_000_000_000)
                guard let link, terminal == nil else { return }
                if busy { continue }
                let result = try await link.run { try $0.sessions() }
                if !Task.isCancelled, !busy, self.link === link, terminal == nil { catalog = result }
            } catch {
                guard !Task.isCancelled, terminal == nil, catalog != nil else { return }
                pollFailed(error)
                return
            }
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
                // The host gives this reason once. Show it after any running request ends.
                if case MobileError.Rejected = error {
                    while busy { await operation?.value }
                }
                guard !Task.isCancelled, terminal?.id == id else { return }
                pollFailed(error)
                return
            }
        }
    }
}
