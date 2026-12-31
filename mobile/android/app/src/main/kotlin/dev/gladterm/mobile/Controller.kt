package dev.gladterm.mobile

import android.content.Context
import android.content.res.Configuration
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.gladterm_mobile.Catalog
import uniffi.gladterm_mobile.Mobile
import uniffi.gladterm_mobile.MobileException
import uniffi.gladterm_mobile.Snapshot
import uniffi.gladterm_mobile.TerminalKey
import uniffi.gladterm_mobile.connectPair
import uniffi.gladterm_mobile.hostFingerprint

private val ENGLISH_MESSAGES = listOf(
    R.string.host_session_gone,
    R.string.host_not_live,
    R.string.host_not_sent,
    R.string.host_select_session,
    R.string.host_read_only,
    R.string.host_claim_failed,
    R.string.host_claim_first,
    R.string.host_screen_changed,
    R.string.host_invalid_input,
    R.string.host_unknown_key,
    R.string.host_unknown_request,
    R.string.core_device_key_failed,
    R.string.core_invalid_device_key,
    R.string.core_start_failed,
    R.string.core_no_response,
    R.string.core_ssh_failed,
    R.string.core_no_fingerprint,
    R.string.core_fingerprint_mismatch,
    R.string.core_login_failed,
    R.string.core_session_refused,
    R.string.core_invalid_code,
    R.string.core_pair_failed,
    R.string.core_pair_refused,
    R.string.core_timed_out,
    R.string.core_connection_lost,
    R.string.core_host_closed,
    R.string.core_reply_unreadable,
    R.string.core_reconnect,
)

sealed interface Page {
    data object Home : Page
    // A null key could not be read. The page offers to replace it.
    data class Key(val publicKey: String?, val replaced: Boolean = false) : Page
    data class Add(val pending: Host? = null) : Page
    data class Connecting(val host: Host?) : Page
    data class Sessions(val host: Host?, val catalog: Catalog) : Page
    data class Terminal(
        val host: Host?, val id: ULong, val writable: Boolean, val screen: Snapshot
    ) : Page
    data class Offline(val host: Host?, val reason: String) : Page
}

class Controller(private val scope: CoroutineScope, context: Context) {
    private val storage = Storage(context)
    private val resources = context.resources
    private val english = context.createConfigurationContext(
        Configuration(resources.configuration).apply { setLocale(Locale.ENGLISH) }
    ).resources

    var page by mutableStateOf<Page>(Page.Home)
        private set
    var hosts by mutableStateOf<List<Host>>(emptyList())
        private set
    var busy by mutableStateOf(false)
        private set
    var pastingInvitation by mutableStateOf(false)
    var notice by mutableStateOf("")
        private set

    // All blocking calls, including destruction after onStop, run in order.
    private val lane = Dispatchers.IO.limitedParallelism(1)
    // Finish delivering an outstanding frame before sending a command. Cancelling
    // a poll mid-read would advance the remote revision without updating the UI.
    private val request = Mutex()
    private var link: Mobile? = null
    private var job: Job? = null
    private var poll: Job? = null

    init {
        action { hosts = withContext(lane) { storage.hosts() } }
    }

    // The host and the shared client send English. Show unknown sentences and
    // the detail below a known one as received.
    private fun userMessage(error: MobileException): String {
        val reason = when (error) {
            is MobileException.Disconnected -> error.reason
            is MobileException.Rejected -> error.reason
            is MobileException.Unanswered -> error.reason
        }
        val sentence = reason.substringBefore('\n')
        val known = ENGLISH_MESSAGES.find { english.getString(it) == sentence } ?: return reason
        return resources.getString(known) + reason.removePrefix(sentence)
    }

    private fun action(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        notice = ""
        job = scope.launch {
            try {
                request.withLock { block() }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // A late failure of a canceled attempt must not end the next one.
                ensureActive()
                if (e is MobileException.Rejected && page !is Page.Connecting) {
                    // Keep the reason if a poll just found that the session is gone.
                    if (notice.isEmpty()) notice = userMessage(e)
                } else {
                    val message = if (e is MobileException) userMessage(e)
                        else resources.getString(R.string.storage_error)
                    if (!disconnect(message)) notice = message
                }
            } finally {
                if (isActive) {
                    busy = false
                    if (page is Page.Terminal || page is Page.Sessions) startPolling()
                }
            }
        }
    }

    private suspend fun <T> remote(block: Mobile.() -> T) =
        withContext(lane) { checkNotNull(link).block() }

    // The host refuses a poll only when the session is gone.
    private suspend fun update(current: Page.Terminal) {
        try {
            remote { poll() }?.let { page = current.copy(screen = it) }
        } catch (e: MobileException.Rejected) {
            page = Page.Sessions(current.host, remote { sessions() })
            notice = userMessage(e)
        }
    }

    private suspend fun list(current: Page.Sessions) {
        page = current.copy(catalog = remote { sessions() })
    }

    private fun startPolling() {
        poll?.cancel()
        poll = scope.launch {
            try {
                while (isActive) {
                    // A host closes a paired connection that is silent for 30 seconds.
                    delay(if (page is Page.Sessions) 10_000L else 500L)
                    request.withLock {
                        when (val current = page) {
                            is Page.Terminal -> update(current)
                            is Page.Sessions -> list(current)
                            else -> return@launch
                        }
                    }
                }
            } catch (e: MobileException) {
                ensureActive()
                disconnect(userMessage(e))
            }
        }
    }

    fun key() = action {
        page = Page.Key(withContext(lane) { runCatching { storage.identity().publicKey }.getOrNull() })
    }

    fun replaceKey() = action {
        page = Page.Key(withContext(lane) { storage.createIdentity().publicKey }, replaced = true)
    }

    fun add() = action { page = Page.Add() }

    fun inspect(address: String, user: String, port: UShort) = action {
        val hash = withContext(lane) { hostFingerprint(address, port) }
        page = Page.Add(Host(address, user, port, hash))
    }

    private suspend fun save(edit: (List<Host>) -> List<Host>) {
        hosts = withContext(lane) { storage.update(edit) }
    }

    fun remove(host: Host) = action { save { it - host } }

    fun pair(invitation: String) = open(null) { connectPair(invitation.trim()) }

    fun connect(host: Host) = open(host) {
        Mobile(host.address, host.port, host.user, host.fingerprint, storage.identity().secret)
    }

    // Only SSH hosts persist. A QR invitation is consumed by a single connection.
    private fun open(host: Host?, connect: () -> Mobile) = action {
        page = Page.Connecting(host)
        if (host != null && host !in hosts) {
            save { saved -> saved.filter { it.endpoint != host.endpoint } + host }
        }
        val catalog = withContext(lane) {
            val client = connect()
            link = client
            ensureActive()
            client.sessions()
        }
        page = Page.Sessions(host, catalog)
    }

    fun refresh(host: Host?) = action {
        page = Page.Sessions(host, remote { sessions() })
    }

    fun watch(list: Page.Sessions, id: ULong) = action {
        page = Page.Terminal(list.host, id, list.catalog.writable, remote { watch(id) })
    }

    fun control(current: Page.Terminal) = action {
        val frame = remote { if (current.screen.controlled) release() else claim() }
        page = current.copy(screen = frame)
    }

    fun live(current: Page.Terminal) = action {
        page = current.copy(screen = remote { live() })
    }

    fun send(current: Page.Terminal, text: String, refused: () -> Unit) =
        write(current, refused) { send(text, current.screen.revision) }

    fun press(current: Page.Terminal, key: TerminalKey) =
        write(current) { press(key, current.screen.revision) }

    private fun write(current: Page.Terminal, refused: () -> Unit = {}, input: Mobile.() -> Unit) = action {
        try {
            remote(input)
        } catch (e: MobileException.Rejected) {
            refused()
            throw e
        }
        update(current)
    }

    fun back() {
        val current = page
        if (current is Page.Terminal) {
            action {
                page = Page.Sessions(current.host, remote { sessions() })
            }
        } else if (!busy || current is Page.Connecting || current is Page.Add || current is Page.Sessions) {
            disconnect()
            page = Page.Home
            notice = ""
        }
    }

    fun disconnect(reason: String = resources.getString(R.string.connection_closed)): Boolean {
        pastingInvitation = false
        val host = when (val current = page) {
            is Page.Sessions -> current.host
            is Page.Terminal -> current.host
            is Page.Connecting -> current.host
            is Page.Add -> {
                job?.cancel()
                busy = false
                return false
            }
            else -> return false
        }
        job?.cancel()
        poll?.cancel()
        scope.launch(NonCancellable + lane) {
            link?.destroy()
            link = null
        }
        busy = false
        notice = ""
        page = Page.Offline(host, reason)
        return true
    }
}
