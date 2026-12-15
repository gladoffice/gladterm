import Foundation

struct Host: Codable, Equatable, Identifiable {
    let host: String
    let port: UInt16
    let user: String
    let fingerprint: String

    var id: String { "\(user)@\(host):\(port)" }

    static func authorization(publicKey: String, control: Bool) -> String {
        let mode = control ? " --control" : ""
        return "restrict,command=\"~/.local/bin/gladterm mobile\(mode)\" \(publicKey)"
    }
}

func message(_ error: Error) -> String {
    switch error {
    case let MobileError.Disconnected(reason), let MobileError.Rejected(reason):
        return reason
    default:
        return error.localizedDescription
    }
}
