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
            guard let saved = try? JSONDecoder().decode(Stored.self, from: bytes) else {
                throw failure(errSecDecode, String(
                    localized: "Invalid device key. Create a new one under Device public key."))
            }
            return Identity(publicKey: saved.publicKey, secret: saved.secret)
        }
        guard status == errSecItemNotFound else { throw failure(status) }
        let key = try generateIdentity()
        try add(stored(key))
        return key
    }

    // Call only after the user confirms. A failed update keeps the old key.
    static func replace() throws -> Identity {
        let key = try generateIdentity()
        let values = try stored(key)
        let status = SecItemUpdate(query as CFDictionary, values as CFDictionary)
        if status == errSecItemNotFound {
            try add(values)
        } else if status != errSecSuccess {
            throw failure(status)
        }
        return key
    }

    private static func stored(_ key: Identity) throws -> [String: Any] {
        [
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            kSecValueData as String: try JSONEncoder().encode(
                Stored(publicKey: key.publicKey, secret: key.secret)
            )
        ]
    }

    private static func add(_ values: [String: Any]) throws {
        let item = query.merging(values) { $1 }
        let status = SecItemAdd(item as CFDictionary, nil)
        guard status == errSecSuccess else { throw failure(status) }
    }

    private static func failure(_ status: OSStatus, _ reason: String? = nil) -> NSError {
        NSError(domain: NSOSStatusErrorDomain, code: Int(status), userInfo: [
            NSLocalizedDescriptionKey: reason ?? String(localized: "keychain.error \(String(status))")
        ])
    }
}
