import Foundation

struct Host: Codable, Equatable, Identifiable {
    let host: String
    let port: UInt16
    let user: String
    let fingerprint: String

    var id: String { "\(user)@\(host):\(port)" }

    /// The changed list to save. A list that cannot be read is never replaced.
    static func update(_ saved: Data, _ edit: ([Host]) -> [Host]) throws -> Data {
        try JSONEncoder().encode(edit(list(saved)))
    }

    static func list(_ saved: Data) throws -> [Host] {
        saved.isEmpty ? [] : try JSONDecoder().decode([Host].self, from: saved)
    }

    static func authorization(publicKey: String, control: Bool) -> String {
        let mode = control ? " --control" : ""
        return "restrict,command=\"~/.local/bin/gladterm mobile\(mode)\" \(publicKey)"
    }
}

func message(_ error: Error) -> String {
    switch error {
    case let MobileError.Disconnected(reason), let MobileError.Rejected(reason),
         let MobileError.Unanswered(reason):
        // The host and the shared client send English. Show unknown sentences and
        // the detail below a known one as received.
        let end = reason.firstIndex(of: "\n") ?? reason.endIndex
        let sentence = String(reason[..<end])
        return Bundle.main.localizedString(forKey: sentence, value: sentence, table: nil)
            + String(reason[end...])
    default:
        return error.localizedDescription
    }
}
