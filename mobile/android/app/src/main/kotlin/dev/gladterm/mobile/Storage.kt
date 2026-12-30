package dev.gladterm.mobile

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import org.json.JSONArray
import org.json.JSONObject
import uniffi.gladterm_mobile.Identity
import uniffi.gladterm_mobile.generateIdentity
import java.io.File
import java.io.FileNotFoundException
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

data class Host(val address: String, val user: String, val port: UShort, val fingerprint: String) {
    val label: String get() = if (':' in address) "$user@[$address]" else "$user@$address"
}

// Neither the pin list nor the encrypted SSH key may migrate to another phone.
class Storage(context: Context) {
    private val hostsFile = AtomicFile(File(context.noBackupFilesDir, "hosts.json"))
    private val deviceFile = AtomicFile(File(context.noBackupFilesDir, "identity"))
    private val alias = "GladTerm device"

    fun hosts(): List<Host> {
        val bytes = hostsFile.readOrNull() ?: return emptyList()
        val entries = JSONArray(bytes.decodeToString())
        return List(entries.length()) { i ->
            val h = entries.getJSONObject(i)
            Host(h.getString("address"), h.getString("user"), h.getString("port").toUShort(),
                h.getString("fingerprint"))
        }
    }

    // Reads the file first. A list that cannot be read is never overwritten.
    fun update(edit: (List<Host>) -> List<Host>): List<Host> {
        val hosts = edit(hosts())
        val entries = JSONArray()
        for (host in hosts) {
            entries.put(JSONObject().put("address", host.address).put("user", host.user)
                .put("port", host.port.toInt()).put("fingerprint", host.fingerprint))
        }
        hostsFile.write(entries.toString().encodeToByteArray())
        return hosts
    }

    fun identity(): Identity {
        val bytes = deviceFile.readOrNull() ?: return createIdentity()
        val key = wrappingKey() ?: error("Cannot read the device key")
        val cipher = cipher()
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, bytes, 0, 12))
        val identity = JSONObject(cipher.doFinal(bytes, 12, bytes.size - 12).decodeToString())
        return Identity(secret = identity.getString("secret"), publicKey = identity.getString("public"))
    }

    // Replaces any existing identity. Ask the user first. Reusing a working
    // wrapping key keeps the old identity readable if the write fails.
    fun createIdentity(): Identity {
        val id = generateIdentity()
        val cipher = cipher()
        try {
            cipher.init(Cipher.ENCRYPT_MODE, wrappingKey() ?: newWrappingKey())
        } catch (_: GeneralSecurityException) {
            cipher.init(Cipher.ENCRYPT_MODE, newWrappingKey())
        }
        val bytes = JSONObject().put("secret", id.secret).put("public", id.publicKey)
            .toString().encodeToByteArray()
        deviceFile.write(cipher.iv + cipher.doFinal(bytes))
        return id
    }

    private fun cipher() = Cipher.getInstance("AES/GCM/NoPadding")

    private fun wrappingKey() = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        .getKey(alias, null) as? SecretKey

    private fun newWrappingKey(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(KeyGenParameterSpec.Builder(alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build())
        return generator.generateKey()
    }

    // Reading first restores the backup that Android 9 and 10 keep after a crash.
    private fun AtomicFile.readOrNull() = try {
        readFully()
    } catch (e: FileNotFoundException) {
        if (baseFile.exists()) throw e
        null
    }

    private fun AtomicFile.write(bytes: ByteArray) {
        val stream = startWrite()
        try {
            stream.write(bytes)
            finishWrite(stream)
        } catch (e: Exception) {
            failWrite(stream)
            throw e
        }
    }
}
