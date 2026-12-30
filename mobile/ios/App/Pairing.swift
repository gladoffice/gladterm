import SwiftUI

struct PairingView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var key = ""
    @State private var control = false
    @State private var copied = false
    @State private var confirming = false
    @State private var replacing = false
    @State private var replaced = false
    @State private var error: String?

    private var line: String { Host.authorization(publicKey: key, control: control) }

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text("key.authorize").font(.title2.bold())
                    Text("key.instructions")
                    Picker("key.access", selection: $control) {
                        Text("access.readOnly").tag(false)
                        Text("access.control").tag(true)
                    }.pickerStyle(.segmented).onChange(of: control) { _ in copied = false }
                    if control {
                        Text("key.control.instructions")
                            .foregroundColor(.orange)
                    } else {
                        Text("key.readOnly.instructions")
                            .foregroundColor(.secondary)
                    }
                    if !key.isEmpty {
                        Text(line).font(.system(.caption, design: .monospaced))
                            .padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 14))
                            .accessibilityIdentifier("authorization")
                        Button(LocalizedStringKey(copied ? "key.copied" : "key.copy")) {
                            UIPasteboard.general.string = line
                            copied = true
                        }.buttonStyle(PrimaryAction()).accessibilityIdentifier("copyAuthorization")
                    } else if error == nil { ProgressView() }
                    if let error { Text(error).foregroundColor(.orange) }
                    if replaced { Text("key.replaced").foregroundColor(.secondary) }
                    if !key.isEmpty || error != nil {
                        Button("key.new") { confirming = true }
                            .disabled(replacing).accessibilityIdentifier("newKey")
                    }
                }.padding(20)
            }
            .background(Color.canvas.ignoresSafeArea())
            .navigationTitle("key.title").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("done") { dismiss() } }
        }
        .navigationViewStyle(.stack)
        .announces(error)
        .announces(replaced ? String(localized: "key.replaced") : nil)
        .alert("key.replace.title", isPresented: $confirming) {
            Button("key.replace.confirm", role: .destructive, action: replace)
            Button("cancel", role: .cancel) {}
        } message: {
            Text("key.replace.message")
        }
        .task {
            do {
                key = try await Task.detached { try DeviceKey.load().publicKey }.value
            } catch { self.error = message(error) }
        }
    }

    private func replace() {
        replacing = true
        error = nil
        replaced = false
        Task {
            defer { replacing = false }
            do {
                key = try await Task.detached { try DeviceKey.replace().publicKey }.value
                control = false
                copied = false
                replaced = true
            } catch { self.error = message(error) }
        }
    }
}

struct AddHost: View {
    let savedHosts: [Host]
    let select: (Host) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var host = ""
    @State private var user = ""
    @State private var port = "22"
    @State private var candidate: Host?
    @State private var busy = false
    @State private var error: String?

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    if let candidate {
                        Text(candidate.id).font(.headline)
                        Text("fingerprint.instructions")
                        Text(verbatim: "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub")
                            .textSelection(.enabled).font(.system(.footnote, design: .monospaced))
                        Text(candidate.fingerprint)
                            .font(.system(.body, design: .monospaced))
                            .foregroundColor(.sky).padding()
                            .background(Color.panel, in: RoundedRectangle(cornerRadius: 14))
                        Button("fingerprint.confirm") { select(candidate) }.buttonStyle(PrimaryAction())
                        Button("host.edit") { self.candidate = nil }
                    } else {
                        Text("host.connection").font(.title2.bold())
                        Group {
                            TextField("host.address", text: $host).keyboardType(.URL)
                            TextField("host.username", text: $user)
                            TextField("host.port", text: $port).keyboardType(.numberPad)
                        }
                        .textInputAutocapitalization(.never).disableAutocorrection(true)
                        .padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 12))
                        .disabled(busy)
                        if let error { Text(error).foregroundColor(.orange) }
                        Button(LocalizedStringKey(busy ? "fingerprint.checking" : "fingerprint.check"), action: inspect)
                            .buttonStyle(PrimaryAction()).disabled(busy)
                        Text("fingerprint.hint")
                            .font(.footnote).foregroundColor(.secondary)
                    }
                }.padding(20)
            }
            .background(Color.canvas.ignoresSafeArea())
            .navigationTitle("host.add").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("cancel") { dismiss() } }
        }.navigationViewStyle(.stack)
            .announces(error)
    }

    private func inspect() {
        let address = host.trimmingCharacters(in: .whitespacesAndNewlines)
        let account = user.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !address.isEmpty, !account.isEmpty,
              (address + account).rangeOfCharacter(from: .whitespacesAndNewlines.union(.controlCharacters)) == nil,
              let number = UInt16(port), number > 0 else {
            error = String(localized: "host.invalid")
            return
        }
        error = nil
        busy = true
        Task {
            defer { busy = false }
            do {
                let fingerprint = try await Task.detached {
                    try hostFingerprint(host: address, port: number)
                }.value
                let result = Host(host: address, port: number, user: account, fingerprint: fingerprint)
                if let previous = savedHosts.first(where: {
                    $0.port == number && $0.user == account && $0.host.lowercased() == address.lowercased()
                }),
                   previous.fingerprint != fingerprint {
                    error = String(localized: "fingerprint.changed")
                    return
                }
                candidate = result
            } catch { self.error = message(error) }
        }
    }
}
