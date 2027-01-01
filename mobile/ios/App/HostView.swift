import SwiftUI

@MainActor
struct HostView: View {
    @Environment(\.scenePhase) private var phase
    @StateObject private var session = Session()
    @State private var field: UITextField?
    @ScaledMetric private var controlsHeight: CGFloat = 172
    let destination: Destination
    let close: () -> Void

    // A paired connection ends with the screen and needs a new code. Stay awake.
    private var awake: Bool {
        guard case .share = destination, let terminal = session.terminal else { return false }
        return terminal.screen.exit == nil
    }

    var body: some View {
        VStack(spacing: 10) {
            HStack(spacing: 12) {
                Button {
                    if session.terminal != nil { session.leave() } else { close() }
                } label: {
                    Image("chevron-left").frame(width: 44, height: 44)
                }.accessibilityLabel(session.terminal == nil ? Text("hosts.back") : Text("session.leave"))
                VStack(alignment: .leading, spacing: 3) {
                    (session.terminal.map { Text(verbatim: "PTY \($0.id)") } ?? Text("sessions.title"))
                        .font(.headline)
                    Group {
                        switch destination {
                        case .ssh(let host): Text(verbatim: host.id)
                        case .share: Text("pair.once")
                        }
                    }.lineLimit(1).font(.caption).foregroundColor(.secondary)
                }
                Spacer()
                if session.busy { ProgressView() }
                else if session.terminal == nil, session.catalog != nil {
                    Button(action: session.sessions) {
                        Image("rotate-cw").frame(width: 44, height: 44)
                    }.accessibilityLabel("sessions.refresh")
                }
            }
            if let notice = session.notice {
                ScrollView {
                    Text(notice).font(.footnote).foregroundColor(.orange)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }.frame(maxHeight: 80)
            }
            if session.terminal == nil, session.catalog == nil, !session.unsent.isEmpty {
                ScrollView { kept }.frame(maxHeight: 160)
            }
            if let (id, frame) = session.terminal {
                GeometryReader { area in
                    monitor(frame, size: area.size)
                }
                .task(id: id) { await session.monitor(id) }
            } else if let catalog = session.catalog {
                sessions(catalog).disabled(session.busy)
                    .task { await session.refreshList() }
            } else {
                Spacer()
                if session.busy { Text("session.connecting") }
                else if case .share = destination, !session.retry {
                    Text("pair.retry")
                    Button("hosts.back", action: close).buttonStyle(PrimaryAction())
                } else {
                    Button("session.reconnect") { session.connect(destination) }.buttonStyle(PrimaryAction())
                    // iOS can refuse the first connection while it still asks. A code
                    // that has expired looks the same from here.
                    if case .share = destination {
                        Text("pair.waiting")
                        Text("pair.retry")
                        Button("hosts.back", action: close).buttonStyle(.bordered)
                    }
                    else {
                        Text("session.reconnect.hint")
                            .foregroundColor(.secondary).font(.footnote)
                    }
                }
                Spacer()
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 8)
        .background(Color.canvas.ignoresSafeArea())
        .onAppear { session.connect(destination) }
        .onDisappear {
            session.disconnect()
            UIApplication.shared.isIdleTimerDisabled = false
        }
        .onChange(of: awake) { UIApplication.shared.isIdleTimerDisabled = $0 }
        .onChange(of: phase) { phase in
            if phase == .background {
                session.stop()
                field?.text = nil
                field = nil
            }
        }
        .announces(session.notice)
        .announces(session.retry
                   ? String(localized: "pair.waiting") + " " + String(localized: "pair.retry") : nil)
    }

    private func sessions(_ catalog: Catalog) -> some View {
        ScrollView {
            LazyVStack(spacing: 10) {
                HStack {
                    Text("sessions.count \(String(catalog.entries.count))")
                    Spacer()
                    Label(LocalizedStringKey(catalog.writable ? "sessions.controlAllowed" : "access.readOnly"),
                          image: catalog.writable ? "keyboard" : "eye")
                }.font(.subheadline).foregroundColor(.sky).padding(.vertical, 8)
                kept
                if catalog.entries.isEmpty {
                    Text("sessions.empty")
                        .font(.subheadline).foregroundColor(.secondary)
                }
                ForEach(catalog.entries, id: \.id) { item in
                    let status: LocalizedStringKey = item.state == "exited" ? "session.ended"
                        : item.controlled ? "session.busy" : "session.idle"
                    Button { session.watch(item.id) } label: {
                        HStack(spacing: 12) {
                            Image(decorative: "terminal").foregroundColor(.sky)
                            VStack(alignment: .leading, spacing: 5) {
                                Text(verbatim: "PTY \(item.id)" + (item.program.map { " · \($0)" } ?? ""))
                                    .font(.headline).foregroundColor(.white).lineLimit(1)
                                HStack(spacing: 4) {
                                    Text(verbatim: "PID \(item.pid)").monospacedDigit()
                                    if let label = activity(item.state) {
                                        Text("·")
                                        Text(label)
                                    }
                                }.font(.caption)
                            }
                            Spacer()
                            Text(status).font(.caption).foregroundColor(.secondary)
                            Image(decorative: "chevron-right").resizable().frame(width: 16, height: 16)
                        }.padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 16))
                    }
                }
            }
        }
    }

    private func activity(_ state: String) -> LocalizedStringKey? {
        switch state {
        case "approval": return "agent.approval"
        case "working": return "agent.working"
        case "completed": return "agent.completed"
        case "ready": return "agent.ready"
        case "interrupted": return "agent.interrupted"
        case "failed": return "agent.failed"
        case "unavailable": return "agent.unavailable"
        default: return nil
        }
    }

    private func monitor(_ frame: Snapshot, size: CGSize) -> some View {
        let leaving = session.leaving != nil
        let typing = frame.controlled && frame.exit == nil && frame.offset == 0 && !leaving
        return VStack(spacing: 10) {
            HStack {
                Label(LocalizedStringKey(frame.controlled ? "session.inControl" : "access.readOnly"),
                      image: frame.controlled ? "keyboard" : "eye")
                    .foregroundColor(.sky)
                Spacer()
                if frame.exit != nil { Text("session.ended").foregroundColor(.secondary) }
                if frame.controlled {
                    Button("session.release") { session.update { try $0.release() } }
                } else if session.catalog?.writable == true, frame.exit == nil {
                    Button("session.takeControl") { session.update { try $0.claim() } }
                }
            }.font(.subheadline).buttonStyle(.bordered).disabled(session.busy || leaving)
            ScrollViewReader { reader in
                // The prompt is at the end. Show it first and above the keyboard.
                let showEnd = {
                    DispatchQueue.main.async { reader.scrollTo("screen", anchor: .bottomLeading) }
                }
                ScrollView([.horizontal, .vertical]) {
                    Text(verbatim: frame.text)
                        .font(.system(.footnote, design: .monospaced))
                        .textSelection(.enabled).fixedSize().padding(10).id("screen")
                }
                .onAppear(perform: showEnd)
                // Not for every new height: a notice must not move what someone reads.
                .onChange(of: size.width) { _ in showEnd() }
                .onReceive(NotificationCenter.default.publisher(
                    for: UIResponder.keyboardDidShowNotification)) { _ in showEnd() }
                .onChange(of: frame.controlled) { _ in showEnd() }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(Color.black.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
            if frame.offset > 0 {
                HStack {
                    Text("session.history").font(.footnote).foregroundColor(.secondary)
                    if frame.controlled {
                        Button("session.live") { session.update { try $0.live() } }
                            .disabled(session.busy || leaving)
                    }
                }
            } else if typing {
                // Keep one editor through rotation and keyboard resizing.
                ScrollView { input(frame.revision) }
                    .frame(maxHeight: min(controlsHeight, size.height * 0.50))
            }
            if !typing, !session.draft.isEmpty { unsent(Line(text: session.draft)) }
        }
    }

    private var kept: some View {
        ForEach(Array(session.unsent.enumerated()), id: \.offset) { unsent($0.element) }
    }

    /// Typed text that has nowhere to go now. It can still be copied.
    private func unsent(_ line: Line) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(LocalizedStringKey(line.sent ? "input.unconfirmed" : "input.unsent"))
                .font(.caption).foregroundColor(.secondary)
            Text(verbatim: line.text).textSelection(.enabled).lineLimit(3)
        }.frame(maxWidth: .infinity, alignment: .leading).padding(10)
            .background(Color.panel, in: RoundedRectangle(cornerRadius: 10))
    }

    private func input(_ revision: UInt64) -> some View {
        let draft = session.draft
        let valid = validDraft(text: draft)
        // Send belongs to the text that it began with, too. Compare bytes, because
        // equal strings can have different ones.
        let sending = Array("\(revision) \(draft)".utf8)
        return VStack(spacing: 6) {
            if !valid {
                Text("input.invalid")
                    .font(.footnote).foregroundColor(.orange)
            }
            HStack {
                // Disabling a focused field closes the keyboard. Disable the buttons instead.
                // A field that goes away can still write its text after the end.
                TextField("input.placeholder", text: Binding(
                    get: { session.draft },
                    set: { if session.terminal != nil { session.draft = $0 } }))
                    .textInputAutocapitalization(.never).disableAutocorrection(true)
                    .submitLabel(.done).padding(10)
                    .background(Color.panel, in: RoundedRectangle(cornerRadius: 10))
                    .onReceive(NotificationCenter.default.publisher(
                        for: UITextField.textDidBeginEditingNotification)) {
                        field = $0.object as? UITextField
                        sendAsTyped(field)
                    }
                    .onDisappear { field = nil }
                fresh(sending) {
                    // Ignore the tap while an input method still composes the text.
                    if field?.markedTextRange == nil { session.send(draft, revision: revision) }
                } label: { Text("input.send") }
                    .buttonStyle(.borderedProminent).foregroundColor(.canvas)
                    .disabled(session.busy || !valid || session.draft.isEmpty)
            }
            HStack {
                arrow(.left, "arrow-left", "input.left", revision)
                arrow(.up, "arrow-up", "input.up", revision)
                arrow(.down, "arrow-down", "input.down", revision)
                arrow(.right, "arrow-right", "input.right", revision)
                fresh(revision) { session.press(.tab, revision: revision) } label: { Text("input.tab") }
            }.buttonStyle(.bordered).disabled(session.busy)
            HStack {
                fresh(revision) { session.press(.escape, revision: revision) } label: { Text("input.escape") }
                // Ctrl+C answers no prompt, so a new frame does not cancel its tap.
                Button("input.interrupt") { session.press(.interrupt, revision: revision) }
                Spacer()
                fresh(revision) {
                    if field?.markedTextRange == nil && session.draft.isEmpty {
                        session.press(.enter, revision: revision)
                    }
                } label: {
                    Label("input.enter", image: "corner-down-left")
                }.disabled(!session.draft.isEmpty)
            }.buttonStyle(.bordered).disabled(session.busy)
        }
    }

    // A command needs its straight quotes and double hyphens.
    private func sendAsTyped(_ field: UITextField?) {
        guard let field, field.smartQuotesType != .no else { return }
        field.smartQuotesType = .no
        field.smartDashesType = .no
        field.smartInsertDeleteType = .no
        field.reloadInputViews()
    }

    private func arrow(_ key: TerminalKey, _ image: String, _ label: LocalizedStringKey,
                       _ revision: UInt64) -> some View {
        fresh(revision) { session.press(key, revision: revision) } label: {
            Image(image).frame(maxWidth: .infinity)
        }.accessibilityLabel(Text(label))
    }

    /// A button for what is shown now. The next screen replaces it, which cancels a held touch.
    /// VoiceOver keeps its place, because the element around the button stays.
    private func fresh<Content: View>(_ shown: some Hashable, action: @escaping () -> Void,
                                      @ViewBuilder label: () -> Content) -> some View {
        HStack { Button(action: action, label: label).id(shown) }
            .accessibilityElement(children: .combine)
            .accessibilityAction(.default, action)
    }
}
