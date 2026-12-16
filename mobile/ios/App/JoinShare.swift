import AVFoundation
import SwiftUI

struct JoinShare: View {
    let join: (String) -> Void
    let cancel: () -> Void
    @State private var code = ""
    @State private var scanning = false
    @State private var error: LocalizedStringKey?

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text("pair.instructions")
                    if scanning {
                        QRScanner { value in
                            scanning = false
                            if let value { accept(value) }
                            else { error = "pair.camera" }
                        }
                        .frame(height: 250).clipShape(RoundedRectangle(cornerRadius: 16))
                    } else {
                        Button {
                            error = nil
                            Task {
                                if await AVCaptureDevice.requestAccess(for: .video) { scanning = true }
                                else { error = "pair.camera" }
                            }
                        } label: {
                            Label("pair.scan", systemImage: "qrcode.viewfinder")
                        }.buttonStyle(PrimaryAction())
                    }
                    Text("pair.paste").font(.subheadline)
                    SecureField("pair.code", text: $code)
                        .accessibilityIdentifier("invitation")
                        .textInputAutocapitalization(.never).disableAutocorrection(true)
                        .padding().background(Color.panel, in: RoundedRectangle(cornerRadius: 12))
                        .onTapGesture { scanning = false }
                    if let error { Text(error).foregroundColor(.orange) }
                    Button("pair.connect") { accept(code) }
                        .buttonStyle(.bordered).disabled(code.isEmpty)
                        .accessibilityIdentifier("pairConnect")
                }.padding(20)
            }
            .background(Color.canvas.ignoresSafeArea())
            .navigationTitle("pair.title").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("cancel", action: cancel) }
        }.navigationViewStyle(.stack)
    }

    private func accept(_ input: String) {
        let invitation = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard invitation.hasPrefix("gladterm://pair/") else {
            code = ""
            error = "pair.invalid"
            return
        }
        join(invitation)
    }
}

private struct QRScanner: UIViewRepresentable {
    let finish: (String?) -> Void

    final class Preview: UIView, AVCaptureMetadataOutputObjectsDelegate {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        let camera = AVCaptureSession()
        let queue = DispatchQueue(label: "dev.gladterm.qr")
        var finish: ((String?) -> Void)?

        func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject],
                            from connection: AVCaptureConnection) {
            guard let qr = objects.first as? AVMetadataMachineReadableCodeObject,
                  let value = qr.stringValue else { return }
            finish?(value)
            finish = nil
        }
    }

    func makeUIView(context: Context) -> Preview {
        let view = Preview()
        view.finish = finish
        let camera = view.camera
        let output = AVCaptureMetadataOutput()
        guard let device = AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              camera.canAddInput(input), camera.canAddOutput(output) else {
            DispatchQueue.main.async { view.finish?(nil) }
            return view
        }
        camera.addInput(input)
        camera.addOutput(output)
        output.setMetadataObjectsDelegate(view, queue: .main)
        output.metadataObjectTypes = [.qr]
        let preview = view.layer as! AVCaptureVideoPreviewLayer
        preview.session = camera
        preview.videoGravity = .resizeAspectFill
        view.queue.async { camera.startRunning() }
        return view
    }

    func updateUIView(_ uiView: Preview, context: Context) {}

    static func dismantleUIView(_ view: Preview, coordinator: ()) {
        view.finish = nil
        let camera = view.camera
        view.queue.async { camera.stopRunning() }
    }
}
