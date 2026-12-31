package dev.gladterm.mobile

import android.content.ClipData
import android.content.ClipboardManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.client.android.Intents
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions

val Host.endpoint get() = "$label:$port"

@Composable
fun Host?.connectionTitle() = this?.endpoint ?: stringResource(R.string.pair_once)

@Composable
private fun QuickPair(model: Controller) {
    val scanner = rememberLauncherForActivityResult(ScanContract()) { scan ->
        scan.contents?.let(model::pair)
    }
    val prompt = stringResource(R.string.pair_prompt)
    val camera = stringResource(R.string.pair_camera)
    Surface(shape = RoundedCornerShape(18.dp)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Heading(stringResource(R.string.pair_once), stringResource(R.string.pair_hint))
            Primary(R.string.scan_code, !model.busy) {
                scanner.launch(ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                    .setPrompt(prompt).setBeepEnabled(false).setOrientationLocked(false)
                    // Without both, the library says that the camera is broken.
                    .addExtra(Intents.Scan.SHOW_MISSING_CAMERA_PERMISSION_DIALOG, true)
                    .addExtra(Intents.Scan.MISSING_CAMERA_PERMISSION_DIALOG_MESSAGE, camera))
            }
            TextButton(onClick = { model.pastingInvitation = true }, modifier = Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.paste_invite))
            }
        }
    }
    if (model.pastingInvitation) {
        var invite by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { model.pastingInvitation = false },
            title = { Text(stringResource(R.string.paste_invite)) },
            text = {
                OutlinedTextField(invite, { invite = it }, singleLine = true,
                    label = { Text(stringResource(R.string.pair_link)) },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    visualTransformation = PasswordVisualTransformation())
            },
            confirmButton = {
                TextButton(enabled = invite.isNotBlank() && !model.busy, onClick = {
                    model.pastingInvitation = false
                    model.pair(invite)
                }) { Text(stringResource(R.string.connect)) }
            },
            dismissButton = {
                TextButton(onClick = { model.pastingInvitation = false }) { Text(stringResource(R.string.cancel)) }
            }
        )
    }
}

@Composable
fun ColumnScope.Hosts(model: Controller) {
    var deleting by remember { mutableStateOf<Host?>(null) }
    val hosts = model.hosts
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { QuickPair(model) }
        item { Hint(stringResource(R.string.ssh_hosts, hosts.size)) }
        if (hosts.isEmpty()) {
            item {
                Surface(shape = RoundedCornerShape(18.dp)) {
                    Column(Modifier.fillMaxWidth().padding(20.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Text(stringResource(R.string.first_host), style = MaterialTheme.typography.titleLarge)
                        Hint(stringResource(R.string.first_authorize))
                        Hint(stringResource(R.string.first_verify))
                        Hint(stringResource(R.string.first_open))
                        OutlinedButton(onClick = model::key) { Text(stringResource(R.string.view_key)) }
                    }
                }
            }
        }
        items(hosts) { host ->
            Surface(onClick = { model.connect(host) }, shape = RoundedCornerShape(16.dp)) {
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 14.dp, bottom = 14.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Heading(host.label, stringResource(R.string.ssh_port, host.port.toInt()), Modifier.weight(1f))
                    TextButton(onClick = { model.connect(host) }) { Text(stringResource(R.string.connect)) }
                    TextButton(onClick = { deleting = host }) {
                        Text(stringResource(R.string.remove), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
    }
    Spacer(Modifier.height(12.dp))
    Primary(R.string.add_host, !model.busy, model::add)
    Spacer(Modifier.height(16.dp))

    deleting?.let { host ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.remove_host)) },
            text = { Text(stringResource(R.string.remove_details, host.endpoint)) },
            confirmButton = {
                TextButton(onClick = { model.remove(host); deleting = null }) { Text(stringResource(R.string.confirm_removal)) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.cancel)) } }
        )
    }
}

@Composable
fun DeviceKey(page: Page.Key, model: Controller) {
    var replacing by remember { mutableStateOf(false) }
    Sections {
        if (page.replaced) Hint(stringResource(R.string.key_replaced), Modifier.announced())
        if (page.publicKey == null) {
            Text(stringResource(R.string.key_unreadable), Modifier.announced(),
                color = MaterialTheme.colorScheme.error)
        } else {
            // Return to read-only access when the key changes.
            key(page.publicKey) { Authorization(page.publicKey) }
        }
        TextButton(onClick = { replacing = true }, enabled = !model.busy) {
            Text(stringResource(R.string.new_key))
        }
    }
    if (replacing) {
        AlertDialog(
            onDismissRequest = { replacing = false },
            title = { Text(stringResource(R.string.replace_key)) },
            text = { Text(stringResource(R.string.replace_details)) },
            confirmButton = {
                TextButton(onClick = { replacing = false; model.replaceKey() }) {
                    Text(stringResource(R.string.confirm_replace))
                }
            },
            dismissButton = {
                TextButton(onClick = { replacing = false }) { Text(stringResource(R.string.cancel)) }
            }
        )
    }
}

@Composable
private fun Authorization(publicKey: String) {
    val context = LocalContext.current
    var control by remember { mutableStateOf(false) }
    var copied by remember(control) { mutableStateOf(false) }
    val command = "~/.local/bin/gladterm mobile" + if (control) " --control" else ""
    val row = "restrict,command=\"$command\" $publicKey"
    Text(stringResource(R.string.choose_access))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        FilterChip(selected = !control, onClick = { control = false }, label = { Text(stringResource(R.string.read_only)) })
        FilterChip(selected = control, onClick = { control = true }, label = { Text(stringResource(R.string.allow_control)) })
    }
    if (control) {
        Text(stringResource(R.string.control_warning),
            color = MaterialTheme.colorScheme.error)
    } else {
        Hint(stringResource(R.string.read_only_details))
    }
    Hint(stringResource(R.string.authorization_steps))
    Code(row)
    Primary(R.string.copy_authorization) {
        context.getSystemService(ClipboardManager::class.java).setPrimaryClip(
            ClipData.newPlainText("GladTerm", row))
        copied = true
    }
    if (copied) Hint(stringResource(R.string.copied), Modifier.announced())
}

@Composable
private fun Code(value: String) {
    Surface(Modifier.fillMaxWidth(), shape = RoundedCornerShape(14.dp)) {
        SelectionContainer {
            Text(value, Modifier.padding(16.dp), fontFamily = FontFamily.Monospace, fontSize = 14.sp,
                lineHeight = 22.sp, color = MaterialTheme.colorScheme.primary)
        }
    }
}

@Composable
fun AddHost(model: Controller, pending: Host?) {
    // Keep the entries when returning from the fingerprint to edit the address.
    var address by remember { mutableStateOf("") }
    var user by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("22") }
    if (pending != null) {
        Sections {
            Heading(pending.endpoint, stringResource(R.string.host_fingerprint))
            Code(pending.fingerprint)
            Hint(stringResource(R.string.fingerprint_steps))
            Code("ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub")
            Primary(R.string.confirm_connect) { model.connect(pending) }
            TextButton(onClick = model::add) { Text(stringResource(R.string.edit_address)) }
        }
        return
    }
    val focus = LocalFocusManager.current
    val valid = address.isNotBlank() && user.isNotBlank() &&
        (address.trim() + user.trim()).none { it.isWhitespace() || it.isISOControl() } &&
        (port.toIntOrNull() ?: 0) in 1..65535
    val known = model.hosts.any {
        it.port.toInt() == port.toIntOrNull() && it.user == user.trim() &&
            it.address.equals(address.trim(), ignoreCase = true)
    }
    Sections {
        Hint(stringResource(R.string.address_steps))
        OutlinedTextField(address, { address = it }, Modifier.fillMaxWidth(),
            singleLine = true, label = { Text(stringResource(R.string.host_address)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedTextField(user, { user = it }, Modifier.weight(1f), singleLine = true,
                label = { Text(stringResource(R.string.username)) }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii))
            OutlinedTextField(port, { port = it }, Modifier.width(110.dp), singleLine = true,
                label = { Text(stringResource(R.string.port)) }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number))
        }
        if (known) Hint(stringResource(R.string.host_saved))
        Primary(R.string.check_fingerprint, valid && !known && !model.busy) {
            focus.clearFocus()
            model.inspect(address.trim(), user.trim(), port.toUShort())
        }
    }
}
