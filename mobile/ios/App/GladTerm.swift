import SwiftUI

@main
struct GladTerm: App {
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            Home()
                .tint(.sky)
                .preferredColorScheme(.dark)
                .overlay {
                    if phase != .active { Color.canvas.ignoresSafeArea() }
                }
        }
    }
}

extension Color {
    static let canvas = Color(red: 0.045, green: 0.075, blue: 0.12)
    static let panel = Color(red: 0.09, green: 0.14, blue: 0.21)
    static let sky = Color(red: 0.22, green: 0.75, blue: 0.98)
}

extension View {
    // VoiceOver speaks the text when it appears or changes.
    func announces(_ text: String?) -> some View {
        onChange(of: text) { text in
            if let text { UIAccessibility.post(notification: .announcement, argument: text) }
        }
    }
}

struct PrimaryAction: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .foregroundColor(.canvas)
            .frame(maxWidth: .infinity, minHeight: 46)
            .background(Color.sky, in: RoundedRectangle(cornerRadius: 13))
            .opacity(!enabled ? 0.35 : configuration.isPressed ? 0.72 : 1)
    }
}

private struct Home: View {
    @AppStorage("hosts") private var saved = Data()
    @State private var hosts: [Host] = []
    @State private var error: String?
    @State private var selected: Destination?
    @State private var joining = false
    @State private var pairing = false
    @State private var adding = false
    @State private var removing: Host?

    var body: some View {
        if let selected {
            HostView(destination: selected) { self.selected = nil }
        } else if joining {
            JoinShare(join: { code in
                joining = false
                selected = .share(code)
            }, cancel: { joining = false })
        } else {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    HStack(spacing: 12) {
                        Image("GladTermMark").resizable().frame(width: 42, height: 42)
                            .accessibilityHidden(true)
                        Text(verbatim: "GladTerm").font(.title.bold())
                        Spacer()
                        Button { pairing = true } label: {
                            Label("key.short", image: "key").font(.subheadline)
                        }.accessibilityLabel("key.title").accessibilityIdentifier("deviceKey")
                    }
                    Button { joining = true } label: {
                        Label("pair.title", image: "scan-qr-code")
                    }.buttonStyle(PrimaryAction()).accessibilityIdentifier("joinShare")
                    Text("hosts.title").font(.headline)
                    if hosts.isEmpty {
                        VStack(spacing: 16) {
                            Image(decorative: "monitor").resizable().frame(width: 42, height: 42).foregroundColor(.sky)
                            Text("hosts.empty.title").font(.title3.bold())
                            Text("hosts.empty.instructions")
                                .font(.subheadline).foregroundColor(.secondary)
                                .multilineTextAlignment(.center)
                            Button("key.show") { pairing = true }
                        }
                        .frame(maxWidth: .infinity).padding(24)
                        .background(Color.panel, in: RoundedRectangle(cornerRadius: 20))
                    }
                    ForEach(hosts) { host in
                        HStack(spacing: 16) {
                            Button { selected = .ssh(host) } label: {
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(host.host).font(.headline).foregroundColor(.white)
                                    Text(verbatim: "\(host.user)  ·  SSH \(host.port)").font(.caption)
                                }.frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                            }
                            Button { removing = host } label: {
                                Image("trash").frame(width: 44, height: 44)
                            }.accessibilityLabel("host.remove")
                        }.padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 16))
                    }
                    Button { adding = true } label: {
                        Label("host.add", image: "plus")
                    }.buttonStyle(.bordered)
                    if let error { Text(error).foregroundColor(.orange) }
                }.padding(20)
            }
            .background(Color.canvas.ignoresSafeArea())
            .onAppear {
                guard !saved.isEmpty else { return }
                do { hosts = try JSONDecoder().decode([Host].self, from: saved) }
                catch { self.error = String(localized: "hosts.readError \(error.localizedDescription)") }
            }
            .sheet(isPresented: $pairing) { PairingView() }
            .sheet(isPresented: $adding) {
                AddHost(savedHosts: hosts) { host in
                    save(hosts.filter { $0.id != host.id } + [host])
                    adding = false
                    selected = .ssh(host)
                }
            }
            .alert("host.remove.title", isPresented: Binding(
                get: { removing != nil }, set: { if !$0 { removing = nil } }
            ), presenting: removing) { host in
                Button("remove", role: .destructive) { save(hosts.filter { $0 != host }) }
                Button("cancel", role: .cancel) {}
            } message: { host in
                Text("host.remove.message \(host.id)")
            }
        }
    }

    private func save(_ updated: [Host]) {
        do {
            saved = try JSONEncoder().encode(updated)
            hosts = updated
        } catch { self.error = error.localizedDescription }
    }
}
