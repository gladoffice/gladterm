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
    // Drafts that lost their connection. They stay until the person leaves this host.
    @Published private(set) var unsent: [String] = []
    // From the tap on Back until the terminal is gone. Nothing can be typed then.
    @Published private(set) var leaving: Task<Void, Never>?

    private var link: Link?
    private var operation: Task<Void, Never>?
    // The host has not confirmed the last input.
    private var writing = false
    // A poll and all that follows from it. It waits for a running request.
    private var polling: Task<Void, Never>?

    /// The app goes to the background. No typed text stays behind.
    func stop() {
        disconnect()
        unsent = []
    }

    func disconnect() {
        operation?.cancel()
        leaving?.cancel()
        leaving = nil
        notice = writing ? String(localized:
            "Connection lost. Reconnect and check the screen. Sent input may have taken effect.") : nil
        writing = false
        link = nil
        catalog = nil
        // A field that goes away can still write its text after this.
        if terminal != nil, !draft.isEmpty { unsent.append(draft) }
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

    /// Let a running request finish, so that its result is known. A host that does not
    /// answer in time cannot hold the person here. A poll that is on its way first
    /// says why the session ended, because the host gives this reason once.
    func leave() {
        guard leaving == nil, let link else { return }
        // The person has seen what is there before the tap.
        if !busy { notice = nil }
        leaving = Task {
            try? await Task.sleep(nanoseconds: 3_000_000_000)
            guard !Task.isCancelled else { return }
            disconnect()
            if notice == nil { notice = String(localized: "session.closed") }
        }
        Task {
            await polling?.value
            await operation?.value
            if self.link === link, leaving != nil { list(notice: notice) }
        }
    }

    private func list(notice: String?) {
        perform({ try await $0.run { try $0.sessions() } }) { result in
            self.leaving?.cancel()
            self.leaving = nil
            self.terminal = nil
            self.draft = ""
            self.catalog = result
            self.notice = notice
        }
    }

    func watch(_ id: UInt64) {
        perform({ try await $0.run { try $0.watch(id: id) } }) {
            self.draft = ""
            self.terminal = (id, $0)
        }
    }

    func update(_ action: @escaping (Mobile) throws -> Snapshot) {
        guard let id = terminal?.id else { return }
        perform({ try await $0.run(action) }) { self.terminal = (id, $0) }
    }

    /// Send TEXT, unless the draft is no longer exactly that. Equal strings can still
    /// have different bytes.
    func send(_ text: String, revision: UInt64) {
        guard !busy, link != nil, terminal != nil, !text.isEmpty,
              text.utf8.elementsEqual(draft.utf8) else { return }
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
        guard !busy, let id = terminal?.id else { return }
        writing = true
        perform({ link in
            try await link.run { client -> Result<Snapshot?, Error> in
                try action(client)
                // The host accepted the input. A failed poll must not restore it.
                try Task.checkCancellation()
                return Result { try client.poll() }
            }
        }, apply: { result in
            self.writing = false
            switch result {
            case .success(let screen):
                if let screen { self.terminal = (id, screen) }
            case .failure(let error):
                self.pollFailed(error)
            }
        }, refused: {
            self.writing = false
            refused()
        })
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
                if case MobileError.Unanswered = error {
                    disconnect()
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
            // Only this session is gone. Its last screen stays, and with it a draft.
            guard let (id, screen) = terminal else { return list(notice: reason) }
            guard screen.exit == nil else { return }
            terminal = (id, Snapshot(text: screen.text, revision: screen.revision,
                                     offset: screen.offset, controlled: false, exit: ""))
            // An action may just have found the same and given the reason.
            if notice == nil { notice = reason }
        } else {
            disconnect()
            // An input that waits behind a poll matters more than its reason.
            if notice == nil { notice = reason }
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
            try? await Task.sleep(nanoseconds: 500_000_000)
            guard !Task.isCancelled, let link, terminal?.id == id else { return }
            if busy || leaving != nil { continue }
            let poll = Task { await self.poll(id, on: link) }
            polling = poll
            await poll.value
        }
    }

    private func poll(_ id: UInt64, on link: Link) async {
        do {
            if let screen = try await link.run({ try $0.poll() }),
               self.link === link, let current = terminal,
               current.id == id, current.screen.controlled == screen.controlled,
               current.screen.revision < screen.revision {
                terminal = (id, screen)
            }
        } catch {
            // The host gives this reason once. Show it after any running request ends,
            // in place of what the host says to that one without a session.
            var waited = false
            if case MobileError.Rejected = error {
                while busy {
                    await operation?.value
                    waited = true
                }
            }
            guard self.link === link, terminal?.id == id else { return }
            if waited { notice = nil }
            // After the end of the session this only keeps the connection open.
            pollFailed(error)
        }
    }
}
