import SwiftUI

@MainActor
struct HostView: View {
    @Environment(\.scenePhase) private var phase
    @StateObject private var session: Session
    let close: () -> Void

    init(host: Host, close: @escaping () -> Void) {
        _session = StateObject(wrappedValue: Session(host: host))
        self.close = close
    }

    var body: some View {
        VStack(spacing: 10) {
            HStack(spacing: 12) {
                Button {
                    if session.terminal != nil { session.sessions() } else { close() }
                } label: {
                    Image(systemName: "chevron.left").frame(width: 40, height: 44)
                }.accessibilityLabel(session.terminal == nil ? "主机列表" : "退出会话并释放控制")
                VStack(alignment: .leading, spacing: 3) {
                    Text(session.terminal.map { "PTY \($0.id)" } ?? "会话").font(.headline)
                    Text(session.host.id).lineLimit(1).font(.caption).foregroundColor(.secondary)
                }
                Spacer()
                if session.busy { ProgressView() }
                else if session.terminal == nil, session.catalog != nil {
                    Button(action: session.sessions) {
                        Image(systemName: "arrow.clockwise").frame(width: 44, height: 44)
                    }.accessibilityLabel("刷新会话")
                }
            }
            if let notice = session.notice {
                Text(notice).font(.footnote).foregroundColor(.orange)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let (id, frame) = session.terminal {
                monitor(frame)
                    .task(id: id) { await session.monitor(id) }
            } else if let catalog = session.catalog {
                sessions(catalog)
            } else {
                Spacer()
                if session.busy { Text("正在连接…") }
                else {
                    Button("重新连接", action: session.connect).buttonStyle(PrimaryAction())
                    Text("重新连接后从只读开始。之前的输入不会重发。")
                        .foregroundColor(.secondary).font(.footnote)
                }
                Spacer()
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 8)
        .disabled(session.busy)
        .background(Color.canvas.ignoresSafeArea())
        .onAppear { session.connect() }
        .onDisappear { session.disconnect() }
        .onChange(of: phase) { phase in
            if phase == .background { session.disconnect() }
        }
    }

    private func sessions(_ catalog: Catalog) -> some View {
        ScrollView {
            LazyVStack(spacing: 10) {
                HStack {
                    Text("\(catalog.entries.count) 个终端")
                    Spacer()
                    Label(catalog.writable ? "允许接管" : "只读授权",
                          systemImage: catalog.writable ? "keyboard" : "eye")
                }.font(.subheadline).foregroundColor(.sky).padding(.vertical, 8)
                if catalog.entries.isEmpty {
                    Text("暂无会话。请先在主机上用 GladTerm 打开终端。")
                        .font(.subheadline).foregroundColor(.secondary)
                }
                ForEach(catalog.entries, id: \.id) { item in
                    Button { session.watch(item.id) } label: {
                        HStack(spacing: 12) {
                            Image(systemName: "terminal").foregroundColor(.sky)
                            VStack(alignment: .leading, spacing: 5) {
                                Text("PTY \(String(item.id))").font(.headline).foregroundColor(.white)
                                Text("PID \(String(item.pid))").font(.caption.monospaced())
                            }
                            Spacer()
                            Text(item.exit != nil ? "已结束" : item.controlled ? "有人控制" : "空闲")
                                .font(.caption).foregroundColor(.secondary)
                            Image(systemName: "chevron.right").font(.caption)
                        }.padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 16))
                    }
                }
            }
        }
    }

    private func monitor(_ frame: Snapshot) -> some View {
        VStack(spacing: 10) {
            HStack {
                Label(frame.controlled ? "控制中" : "只读", systemImage: frame.controlled ? "keyboard" : "eye")
                    .foregroundColor(.sky)
                Spacer()
                if frame.exit != nil { Text("已结束").foregroundColor(.secondary) }
                if frame.controlled {
                    Button("释放") { session.update { try $0.release() } }
                } else if session.catalog?.writable == true, frame.exit == nil {
                    Button("接管") { session.update { try $0.claim() } }
                }
            }.font(.subheadline).buttonStyle(.bordered)
            ScrollView([.horizontal, .vertical]) {
                Text(verbatim: frame.text)
                    .font(.system(size: 13, design: .monospaced))
                    .textSelection(.enabled).fixedSize().padding(10)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(Color.black.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
            if frame.offset > 0 {
                HStack {
                    Text("正在查看历史画面").font(.footnote).foregroundColor(.secondary)
                    if frame.controlled {
                        Button("回到底部") { session.update { try $0.live() } }
                    }
                }
            } else if frame.controlled, frame.exit == nil {
                input(frame.revision)
            }
        }
    }

    private func input(_ revision: UInt64) -> some View {
        let invalid = session.draft.utf8.count > 4095
            || session.draft.rangeOfCharacter(from: .controlCharacters) != nil
        return VStack(spacing: 6) {
            if invalid {
                Text("请发送不含控制字符的单行文本，最多 4095 字节。")
                    .font(.footnote).foregroundColor(.orange)
            }
            HStack {
                TextField("单行输入，发送不含回车", text: $session.draft)
                    .textInputAutocapitalization(.never).disableAutocorrection(true)
                    .submitLabel(.done).padding(10)
                    .background(Color.panel, in: RoundedRectangle(cornerRadius: 10))
                Button("发送") { session.send(session.draft, revision: revision, clearDraft: true) }
                    .buttonStyle(.borderedProminent).foregroundColor(.canvas)
                    .disabled(invalid || session.draft.isEmpty)
            }
            HStack {
                Button("Esc") { session.send("\u{1B}", revision: revision) }
                Button("Ctrl+C") { session.send("\u{03}", revision: revision) }
                Spacer()
                Button("Enter ↵") { session.send("\r", revision: revision) }
                    .disabled(!session.draft.isEmpty)
            }.buttonStyle(.bordered)
        }
    }
}
