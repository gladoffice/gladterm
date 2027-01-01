package dev.gladterm.mobile

import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.lifecycleScope

private val colors = darkColorScheme(
    background = Color(0xFF0C131F),
    surface = Color(0xFF142133),
    surfaceVariant = Color(0xFF20344C),
    primary = Color(0xFF64CCFF),
    onPrimary = Color(0xFF002C44),
    onBackground = Color(0xFFE7F1FF),
    onSurface = Color(0xFFE7F1FF),
    onSurfaceVariant = Color(0xFF9EB4CB),
    outline = Color(0xFF40536A),
    error = Color(0xFFFF9E9F)
)

class MainActivity : ComponentActivity() {
    private lateinit var model: Controller

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false)
        model = Controller(lifecycleScope, this)
        setContent {
            if (Build.VERSION.SDK_INT < 33) ProtectPreview(model.page is Page.Terminal || model.unsent.isNotEmpty())
            MaterialTheme(colorScheme = colors) { Manager(model) }
        }
    }

    override fun onStop() {
        model.stop()
        super.onStop()
    }
}

// Before Android 13, only a secure window hides its content in the recent apps
// preview. It also blocks screenshots, so limit it to terminals and typed text.
@Composable
private fun ComponentActivity.ProtectPreview(active: Boolean) {
    DisposableEffect(active) {
        if (active) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        onDispose { if (active) window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE) }
    }
}

// The size ignores the keyboard, so opening it never changes the layout.
@Composable
fun shortScreen() = LocalConfiguration.current.run { screenHeightDp < 480 && screenWidthDp >= 600 }

@Composable
private fun Manager(model: Controller) {
    val page = model.page
    BackHandler(enabled = page != Page.Home) { model.back() }
    Surface(color = colors.background, contentColor = colors.onBackground) {
        Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding().padding(horizontal = 18.dp)) {
            Row(Modifier.fillMaxWidth().heightIn(min = if (shortScreen()) 48.dp else 64.dp), verticalAlignment = Alignment.CenterVertically) {
                if (page == Page.Home) {
                    Image(painterResource(R.drawable.gladterm), null, Modifier.size(32.dp))
                    Spacer(Modifier.width(10.dp))
                } else {
                    TextButton(onClick = model::back, contentPadding = PaddingValues(end = 14.dp)) {
                        Icon(painterResource(R.drawable.chevron_left), null, Modifier.size(20.dp))
                        Text(stringResource(R.string.back), fontSize = 16.sp)
                    }
                }
                val title = when (page) {
                    Page.Home -> "GladTerm"
                    is Page.Key -> stringResource(R.string.device_key)
                    is Page.Add -> if (page.pending == null) stringResource(R.string.add_host) else stringResource(R.string.verify_fingerprint)
                    is Page.Connecting -> stringResource(R.string.connecting)
                    is Page.Offline -> stringResource(R.string.disconnected)
                    is Page.Sessions -> stringResource(R.string.sessions)
                    is Page.Terminal -> "PTY ${page.id}"
                }
                Text(title, Modifier.weight(1f), fontSize = 21.sp, fontWeight = FontWeight.SemiBold)
                when (page) {
                    Page.Home -> TextButton(onClick = model::key) { Text(stringResource(R.string.device_key)) }
                    is Page.Sessions -> TextButton(onClick = { model.refresh(page.host) }) { Text(stringResource(R.string.refresh)) }
                    is Page.Terminal -> when {
                        model.leaving -> Unit
                        page.screen.controlled -> TextButton(onClick = { model.control(page) }) { Text(stringResource(R.string.release)) }
                        page.writable && page.screen.exit == null ->
                            OutlinedButton(onClick = { model.control(page) }) { Text(stringResource(R.string.take_control)) }
                        else -> Unit
                    }
                    else -> Unit
                }
            }
            Box(Modifier.fillMaxWidth().height(3.dp)) {
                if (model.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            if (model.notice.isNotEmpty()) {
                Text(model.notice, Modifier.heightIn(max = 96.dp).verticalScroll(rememberScrollState())
                    .padding(vertical = 8.dp).announced(), color = colors.error)
            }
            Spacer(Modifier.height(8.dp))
            when (page) {
                Page.Home -> Hosts(model)
                is Page.Key -> DeviceKey(page, model)
                is Page.Add -> AddHost(model, page.pending)
                is Page.Connecting -> Hint(page.host.connectionTitle())
                is Page.Offline -> Sections {
                    Text(page.host.connectionTitle(), color = colors.primary)
                    Text(page.reason, Modifier.announced())
                    model.unsent.forEach { Unsent(it) }
                    if (page.host == null) {
                        Hint(stringResource(R.string.pair_again))
                        Primary(R.string.pair_new, onClick = model::back)
                    } else {
                        Primary(R.string.reconnect) { model.connect(page.host) }
                        TextButton(onClick = model::key) { Text(stringResource(R.string.device_key)) }
                    }
                }
                is Page.Sessions -> Sessions(page, model)
                is Page.Terminal -> Terminal(page, model)
            }
        }
    }
}

// Screen readers speak this text when it appears or changes.
fun Modifier.announced() = semantics { liveRegion = LiveRegionMode.Polite }

@Composable
fun Sections(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp), content = content)
}

@Composable
fun Hint(label: String, modifier: Modifier = Modifier) {
    Text(label, modifier, fontSize = 14.sp, lineHeight = 22.sp, color = colors.onSurfaceVariant)
}

@Composable
fun Primary(@StringRes label: Int, enabled: Boolean = true, onClick: () -> Unit) {
    Button(onClick, Modifier.fillMaxWidth().heightIn(min = 50.dp), enabled = enabled,
        shape = RoundedCornerShape(14.dp)) {
        Text(stringResource(label), fontSize = 16.sp)
    }
}

@Composable
fun Chip(@StringRes label: Int, active: Boolean) {
    val ink = if (active) colors.primary else colors.onSurfaceVariant
    Text(stringResource(label), Modifier.clip(RoundedCornerShape(8.dp))
        .background(ink.copy(alpha = 0.1f)).padding(horizontal = 10.dp, vertical = 5.dp),
        fontSize = 13.sp, color = ink)
}

@Composable
fun Heading(title: String, subtitle: String, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(title, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontWeight = FontWeight.SemiBold)
        Hint(subtitle)
    }
}

@Composable
private fun Sessions(page: Page.Sessions, model: Controller) {
    val catalog = page.catalog
    val count = catalog.entries.size
    Row(Modifier.padding(bottom = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        Heading(page.host.connectionTitle(), pluralStringResource(R.plurals.session_count, count, count), Modifier.weight(1f))
        Chip(if (catalog.writable) R.string.control_allowed else R.string.read_only_access, catalog.writable)
    }
    if (catalog.entries.isEmpty()) {
        Hint(stringResource(R.string.no_sessions))
    }
    LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp), contentPadding = PaddingValues(bottom = 16.dp)) {
        items(model.unsent) { Unsent(it) }
        items(catalog.entries, key = { it.id.toString() }) { entry ->
            Surface(onClick = { model.watch(page, entry.id) }, shape = RoundedCornerShape(16.dp)) {
                Row(Modifier.fillMaxWidth().padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
                    val activity = when (entry.state) {
                        "approval" -> R.string.agent_approval
                        "working" -> R.string.agent_working
                        "completed" -> R.string.agent_completed
                        "ready" -> R.string.agent_ready
                        "interrupted" -> R.string.agent_interrupted
                        "failed" -> R.string.agent_failed
                        "unavailable" -> R.string.agent_unavailable
                        else -> null
                    }
                    val title = "PTY ${entry.id}" + (entry.program?.let { " · $it" } ?: "")
                    val detail = "PID ${entry.pid}" + (activity?.let { " · ${stringResource(it)}" } ?: "")
                    Heading(title, detail, Modifier.weight(1f))
                    val state = when {
                        entry.state == "exited" -> R.string.ended
                        entry.controlled -> R.string.in_use
                        else -> R.string.idle
                    }
                    Chip(state, state == R.string.idle)
                    Icon(painterResource(R.drawable.chevron_right), null,
                        Modifier.padding(start = 16.dp).size(20.dp), tint = colors.onSurfaceVariant)
                }
            }
        }
    }
}
