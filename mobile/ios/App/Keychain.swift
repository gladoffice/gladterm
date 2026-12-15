import Foundation
import Security

// The OpenSSH key belongs to this installation. Only its public part reaches the UI.
enum DeviceKey {
    private struct Stored: Codable {
        let publicKey: String
        let secret: String
    }

    private static let query: [String: Any] = [
        kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: "dev.gladterm.mobile",
        kSecAttrAccount as String: "ssh-ed25519"
    ]

    static func load() throws -> Identity {
        var request = query
        request[kSecReturnData as String] = true
        var item: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &item)
        if status == errSecSuccess, let bytes = item as? Data {
            let saved = try JSONDecoder().decode(Stored.self, from: bytes)
            return Identity(publicKey: saved.publicKey, secret: saved.secret)
        }
        guard status == errSecItemNotFound else { throw failure(status) }
        let key = try generateIdentity()
        var insert = query
        insert[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        insert[kSecValueData as String] = try JSONEncoder().encode(
            Stored(publicKey: key.publicKey, secret: key.secret)
        )
        let result = SecItemAdd(insert as CFDictionary, nil)
        guard result == errSecSuccess else { throw failure(result) }
        return key
    }

    private static func failure(_ status: OSStatus) -> NSError {
        NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [
            NSLocalizedDescriptionKey: String(localized: "keychain.error \(String(status))")
        ])
    }
}
