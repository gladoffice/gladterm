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
        if (!hostsFile.baseFile.exists()) return emptyList()
        val entries = JSONArray(hostsFile.readFully().decodeToString())
        return List(entries.length()) { i ->
            val h = entries.getJSONObject(i)
            Host(h.getString("address"), h.getString("user"), h.getString("port").toUShort(),
                h.getString("fingerprint"))
        }
    }

    fun save(hosts: List<Host>) {
        val entries = JSONArray()
        for (host in hosts) {
            entries.put(JSONObject().put("address", host.address).put("user", host.user)
                .put("port", host.port.toInt()).put("fingerprint", host.fingerprint))
        }
        hostsFile.write(entries.toString().encodeToByteArray())
    }

    fun identity(): Identity {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        if (deviceFile.baseFile.exists()) {
            val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            val key = store.getKey(alias, null) as? SecretKey ?: error("Cannot read the device key")
            val bytes = deviceFile.readFully()
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, bytes, 0, 12))
            val identity = JSONObject(cipher.doFinal(bytes, 12, bytes.size - 12).decodeToString())
            return Identity(secret = identity.getString("secret"), publicKey = identity.getString("public"))
        }

        val id = generateIdentity()
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(KeyGenParameterSpec.Builder(alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build())
        cipher.init(Cipher.ENCRYPT_MODE, generator.generateKey())
        val bytes = JSONObject().put("secret", id.secret).put("public", id.publicKey)
            .toString().encodeToByteArray()
        deviceFile.write(cipher.iv + cipher.doFinal(bytes))
        return id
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
