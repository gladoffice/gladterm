package dev.gladterm.mobile

import android.content.Context
import android.content.res.Configuration
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import uniffi.gladterm_mobile.Catalog
import uniffi.gladterm_mobile.Mobile
import uniffi.gladterm_mobile.MobileException
import uniffi.gladterm_mobile.Snapshot
import uniffi.gladterm_mobile.TerminalKey
import uniffi.gladterm_mobile.connectPair
import uniffi.gladterm_mobile.hostFingerprint

private val ENGLISH_MESSAGES = listOf(
    R.string.host_session_gone,
    R.string.host_busy,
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

// How long Back waits for a running request and the session list.
private const val LEAVE_MILLIS = 3_000L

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

/** Typed text, empty for a key. Once SENT it can have reached the host. Only the link
 *  sets that, and it stays as it is from the end of the link. */
class Line(val text: String) {
    var sent = false
}

/** One connection. A call that waits for a silent host holds up no other connection. */
private class Link {
    // All blocking calls, including destruction after onStop, run in order.
    val lane = Dispatchers.IO.limitedParallelism(1)
    // Finish delivering an outstanding frame before sending a command. Cancelling
    // a poll mid-read would advance the remote revision without updating the UI.
    val request = Mutex()
    private var client: Mobile? = null
    // Why no more calls may start.
    private var end: Exception? = null

    /** Every call starts here, in the lane. This alone decides whether a line leaves. */
    @Synchronized
    private fun start(line: Line? = null) {
        end?.let { throw it }
        line?.sent = true
    }

    /** A line that has not left by now never does. */
    @Synchronized
    fun end(reason: Exception = CancellationException()) {
        if (end == null) end = reason
    }

    suspend fun open(connect: () -> Mobile) = withContext(lane) {
        start()
        val opened = connect()
        client = opened
        ensureActive()
        opened.sessions()
    }

    suspend fun <T> run(line: Line? = null, block: Mobile.() -> T) = withContext(lane) {
        start(line)
        try {
            checkNotNull(client).block()
        } catch (e: MobileException.Disconnected) {
            end(e)
            throw e
        }
    }

    /** Call this in the lane. A canceled attempt to connect has ended by then. */
    fun close() {
        client?.destroy()
        client = null
    }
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

    private val disk = Dispatchers.IO.limitedParallelism(1)
    // Every disconnect replaces it, so the next action never waits for the last host.
    private var link = Link()
    private var job: Job? = null
    private var poll: Job? = null
    private var departure: Job? = null
    // From the tap on Back until the terminal is gone. Nothing can be typed then.
    var leaving by mutableStateOf(false)
        private set
    // Only sending, the person or leaving the terminal ends a draft. It survives a
    // release and the end of the session.
    var draft by mutableStateOf(TextFieldValue())
    // Lines that lost their connection. They stay until the person leaves this host.
    var unsent by mutableStateOf<List<Line>>(emptyList())
        private set
    // The input that the host has not confirmed.
    private var input: Line? = null

    init {
        action { hosts = withContext(disk) { storage.hosts() } }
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
                link.request.withLock { block() }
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

    // A result belongs to the page that asked for it. After a disconnect even a late
    // refusal must change nothing.
    private suspend fun <T> remote(line: Line? = null, block: Mobile.() -> T) = try {
        link.run(line, block)
    } finally {
        currentCoroutineContext().ensureActive()
    }

    // The host refuses a poll only when the session is gone. Its last screen stays, and
    // with it a draft. Later polls only keep the connection open.
    private suspend fun update(current: Page.Terminal) {
        try {
            remote { poll() }?.let { page = current.copy(screen = it) }
        } catch (e: MobileException.Rejected) {
            if (current.screen.exit != null) return
            page = current.copy(screen = current.screen.copy(controlled = false, exit = ""))
            // An action may just have found the same and given the reason.
            if (notice.isEmpty()) notice = userMessage(e)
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
                    link.request.withLock {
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
        page = Page.Key(withContext(disk) { runCatching { storage.identity().publicKey }.getOrNull() })
    }

    fun replaceKey() = action {
        page = Page.Key(withContext(disk) { storage.createIdentity().publicKey }, replaced = true)
    }

    fun add() = action { page = Page.Add() }

    fun inspect(address: String, user: String, port: UShort) = action {
        val hash = withContext(link.lane) { hostFingerprint(address, port) }
        page = Page.Add(Host(address, user, port, hash))
    }

    private suspend fun save(edit: (List<Host>) -> List<Host>) {
        hosts = withContext(disk) { storage.update(edit) }
    }

    fun remove(host: Host) = action { save { it - host } }

    // Only SSH hosts persist. A QR invitation is consumed by a single connection.
    fun pair(invitation: String) = action {
        page = Page.Connecting(null)
        page = Page.Sessions(null, link.open { connectPair(invitation.trim()) })
    }

    fun connect(host: Host) = action {
        page = Page.Connecting(host)
        if (host !in hosts) {
            save { saved -> saved.filter { it.endpoint != host.endpoint } + host }
        }
        val secret = withContext(disk) { storage.identity().secret }
        page = Page.Sessions(host, link.open {
            Mobile(host.address, host.port, host.user, host.fingerprint, secret)
        })
    }

    fun refresh(host: Host?) = action {
        page = Page.Sessions(host, remote { sessions() })
    }

    fun watch(list: Page.Sessions, id: ULong) = action {
        val frame = remote { watch(id) }
        draft = TextFieldValue()
        page = Page.Terminal(list.host, id, list.catalog.writable, frame)
    }

    fun control(current: Page.Terminal) = action {
        val frame = remote { if (current.screen.controlled) release() else claim() }
        page = current.copy(screen = frame)
    }

    fun live(current: Page.Terminal) = action {
        page = current.copy(screen = remote { live() })
    }

    /** Send TEXT as it was shown, unless the draft has changed since. */
    fun send(current: Page.Terminal, text: String) {
        if (busy || text != draft.text) return
        // The field stays editable, or the keyboard would close. Take the text out
        // so it cannot be sent twice.
        draft = TextFieldValue()
        write(current, text) { send(text, current.screen.revision) }
    }

    fun press(current: Page.Terminal, key: TerminalKey) =
        write(current) { press(key, current.screen.revision) }

    private fun write(current: Page.Terminal, text: String = "", call: Mobile.() -> Unit) {
        if (busy) return
        val line = Line(text)
        input = line
        action {
            try {
                remote(line, call)
            } catch (e: MobileException.Rejected) {
                input = null
                restore(text)
                throw e
            }
            input = null
            update(current)
        }
    }

    /** Put a text that did not arrive back in front of what was typed since. */
    private fun restore(text: String) {
        if (text.isEmpty()) return
        val all = text + draft.text
        draft = TextFieldValue(all, TextRange(all.length))
    }

    // Let a running request finish, so that its result is known. A host that does not
    // answer in time cannot hold the person here.
    private fun leave(current: Page.Terminal) {
        if (leaving) return
        leaving = true
        val running = busy
        departure = scope.launch {
            withTimeoutOrNull(LEAVE_MILLIS) {
                job?.join()
                if (page is Page.Terminal) {
                    val result = if (running) notice else ""
                    action {
                        page = Page.Sessions(current.host, remote { sessions() })
                        notice = result
                        draft = TextFieldValue()
                        leaving = false
                    }
                    job?.join()
                }
            }
            if (page is Page.Terminal) disconnect()
        }
    }

    fun back() {
        val current = page
        if (current is Page.Terminal) {
            leave(current)
        } else if (!busy || current is Page.Connecting || current is Page.Add || current is Page.Sessions) {
            disconnect()
            page = Page.Home
            notice = ""
            unsent = emptyList()
        }
    }

    /** The app goes to the background. No typed text stays behind. */
    fun stop() {
        disconnect()
        unsent = emptyList()
    }

    fun disconnect(reason: String? = null): Boolean {
        pastingInvitation = false
        val host = when (val current = page) {
            is Page.Sessions -> current.host
            is Page.Terminal -> current.host
            is Page.Connecting -> current.host
            is Page.Add -> null
            else -> return false
        }
        // First, so that no line can leave after the cancellation.
        link.end()
        job?.cancel()
        poll?.cancel()
        departure?.cancel()
        leaving = false
        val last = input
        input = null
        // A line of its own, as what was typed since has certainly not been sent.
        if (last?.sent == true && last.text.isNotEmpty()) unsent = unsent + last
        else restore(last?.text.orEmpty())
        if (page is Page.Terminal && draft.text.isNotEmpty()) unsent = unsent + Line(draft.text)
        draft = TextFieldValue()
        val old = link
        link = Link()
        scope.launch(NonCancellable + old.lane) { old.close() }
        busy = false
        if (page is Page.Add) return false
        notice = ""
        page = Page.Offline(host, reason ?: resources.getString(
            if (last?.sent == true) R.string.core_connection_lost else R.string.connection_closed))
        return true
    }
}
