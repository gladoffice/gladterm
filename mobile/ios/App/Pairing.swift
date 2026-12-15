import SwiftUI

struct PairingView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var key = ""
    @State private var control = false
    @State private var copied = false
    @State private var error: String?

    private var line: String { Host.authorization(publicKey: key, control: control) }

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text("在主机上授权").font(.title2.bold())
                    Text("复制完整的一行，追加到主机登录账户的 ~/.ssh/authorized_keys。私钥保存在本机钥匙串。")
                    Picker("访问级别", selection: $control) {
                        Text("只读").tag(false)
                        Text("可控制").tag(true)
                    }.pickerStyle(.segmented).onChange(of: control) { _ in copied = false }
                    if control {
                        Text("接管后可以输入命令。仅在你信任的设备上开启。修改权限时请替换旧授权行。")
                            .foregroundColor(.orange)
                    } else {
                        Text("允许查看全部会话的终端画面。若曾允许控制，请替换旧授权行。")
                            .foregroundColor(.secondary)
                    }
                    if !key.isEmpty {
                        Text(line).font(.system(.caption, design: .monospaced))
                            .padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 14))
                            .accessibilityIdentifier("authorization")
                        Button(copied ? "已复制授权行" : "复制授权行") {
                            UIPasteboard.general.string = line
                            copied = true
                        }.buttonStyle(PrimaryAction()).accessibilityIdentifier("copyAuthorization")
                    } else if let error {
                        Text(error).foregroundColor(.orange)
                    } else { ProgressView() }
                }.padding(20)
            }
            .background(Color.canvas.ignoresSafeArea())
            .navigationTitle("设备公钥").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("完成") { dismiss() } }
        }
        .navigationViewStyle(.stack)
        .task {
            do {
                key = try await Task.detached { try DeviceKey.load().publicKey }.value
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
                        Text("在主机上执行以下命令，逐字核对 ED25519 指纹。")
                        Text("ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub")
                            .textSelection(.enabled).font(.system(.footnote, design: .monospaced))
                        Text(candidate.fingerprint)
                            .font(.system(.body, design: .monospaced))
                            .foregroundColor(.sky).padding()
                            .background(Color.panel, in: RoundedRectangle(cornerRadius: 14))
                        Button("指纹一致，保存并连接") { select(candidate) }.buttonStyle(PrimaryAction())
                        Button("返回修改") { self.candidate = nil }
                    } else {
                        Text("SSH 连接").font(.title2.bold())
                        Group {
                            TextField("主机地址", text: $host).keyboardType(.URL)
                            TextField("用户名", text: $user)
                            TextField("端口", text: $port).keyboardType(.numberPad)
                        }
                        .textInputAutocapitalization(.never).disableAutocorrection(true)
                        .padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 12))
                        .disabled(busy)
                        if let error { Text(error).foregroundColor(.orange) }
                        Button(busy ? "正在获取指纹…" : "检查指纹") { inspect() }
                            .buttonStyle(PrimaryAction()).disabled(busy)
                        Text("指纹经你确认后才会保存。首次访问局域网时，请允许 GladTerm 连接。")
                            .font(.footnote).foregroundColor(.secondary)
                    }
                }.padding(20)
            }
            .background(Color.canvas.ignoresSafeArea())
            .navigationTitle("添加主机").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("取消") { dismiss() } }
        }.navigationViewStyle(.stack)
    }

    private func inspect() {
        let address = host.trimmingCharacters(in: .whitespacesAndNewlines)
        let account = user.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !address.isEmpty, !account.isEmpty, let number = UInt16(port), number > 0 else {
            error = "请填写主机、用户名和 1 到 65535 之间的端口。"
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
                if let previous = savedHosts.first(where: { $0.id == result.id }),
                   previous.fingerprint != fingerprint {
                    error = "主机指纹已改变。请在主机上核实原因，确认安全后移除旧主机再添加。"
                    return
                }
                candidate = result
            } catch { self.error = message(error) }
        }
    }
}
