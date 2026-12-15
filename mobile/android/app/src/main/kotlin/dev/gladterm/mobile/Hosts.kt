package dev.gladterm.mobile

import android.content.ClipData
import android.content.ClipboardManager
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
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

val Host.endpoint get() = "$label:$port"

@Composable
fun ColumnScope.Hosts(model: Controller) {
    var deleting by remember { mutableStateOf<Host?>(null) }
    val hosts = model.hosts
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item { Hint("SSH 主机  ·  ${hosts.size}") }
        if (hosts.isEmpty()) {
            item {
                Surface(shape = RoundedCornerShape(18.dp)) {
                    Column(Modifier.fillMaxWidth().padding(20.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Text("连接第一台主机", style = MaterialTheme.typography.titleLarge)
                        Hint("1    将设备公钥授权给运行 GladTerm 的主机。")
                        Hint("2    添加 SSH 地址，核对主机指纹。")
                        Hint("3    打开会话，按需接管终端。")
                        OutlinedButton(onClick = model::key) { Text("查看设备公钥") }
                    }
                }
            }
        }
        items(hosts) { host ->
            Surface(onClick = { model.connect(host) }, shape = RoundedCornerShape(16.dp)) {
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 14.dp, bottom = 14.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Heading(host.label, "SSH  ·  端口 ${host.port}", Modifier.weight(1f))
                    TextButton(onClick = { model.connect(host) }) { Text("连接") }
                    TextButton(onClick = { deleting = host }) {
                        Text("移除", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
    }
    Spacer(Modifier.height(12.dp))
    Primary("添加主机", !model.busy, model::add)
    Spacer(Modifier.height(16.dp))

    deleting?.let { host ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text("移除主机？") },
            text = { Text("将从手机删除 ${host.endpoint} 和指纹。要撤销访问，还需在主机上删除设备授权行。") },
            confirmButton = {
                TextButton(onClick = { model.remove(host); deleting = null }) { Text("确认移除") }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text("取消") } }
        )
    }
}

@Composable
fun DeviceKey(page: Page.Key) {
    val context = LocalContext.current
    var control by remember { mutableStateOf(false) }
    var copied by remember(control) { mutableStateOf(false) }
    val command = "~/.local/bin/gladterm mobile" + if (control) " --control" else ""
    val row = "restrict,command=\"$command\" ${page.publicKey}"
    Sections {
        Text("选择主机授予这台手机的权限")
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            FilterChip(selected = !control, onClick = { control = false }, label = { Text("只读") })
            FilterChip(selected = control, onClick = { control = true }, label = { Text("可控制") })
        }
        if (control) {
            Text("允许向已接管的终端输入命令。仅在你信任的设备上授予此权限。",
                color = MaterialTheme.colorScheme.error)
        } else {
            Hint("可查看所有会话和当前屏幕，无法发送输入。")
        }
        Hint("将下方完整的一行添加到主机登录用户的 ~/.ssh/authorized_keys。切换权限时，替换原来的授权行。")
        Code(row)
        Primary("复制授权行") {
            context.getSystemService(ClipboardManager::class.java).setPrimaryClip(
                ClipData.newPlainText("GladTerm", row))
            copied = true
        }
        if (copied) Hint("已复制。请在主机上完成授权后再连接。")
    }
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
    if (pending != null) {
        Sections {
            Heading(pending.endpoint, "Ed25519 主机指纹")
            Code(pending.fingerprint)
            Hint("请在可信的主机终端运行下方命令。仅当 SHA256 指纹完全一致时才确认。")
            Code("ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub")
            Primary("确认并连接") { model.connect(pending) }
            TextButton(onClick = model::add) { Text("修改地址") }
        }
        return
    }
    var address by remember { mutableStateOf("") }
    var user by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("22") }
    val focus = LocalFocusManager.current
    val valid = address.isNotBlank() && user.isNotBlank() &&
        (address.trim() + user.trim()).none { it.isWhitespace() || it.isISOControl() } &&
        (port.toIntOrNull() ?: 0) in 1..65535
    val known = model.hosts.any {
        it.port.toInt() == port.toIntOrNull() && it.user == user.trim() &&
            it.address.equals(address.trim(), ignoreCase = true)
    }
    Sections {
        Hint("使用主机的 IP 地址或域名。请先在主机上添加设备公钥。")
        OutlinedTextField(address, { address = it }, Modifier.fillMaxWidth(),
            singleLine = true, label = { Text("主机地址") },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedTextField(user, { user = it }, Modifier.weight(1f), singleLine = true,
                label = { Text("用户名") }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii))
            OutlinedTextField(port, { port = it }, Modifier.width(110.dp), singleLine = true,
                label = { Text("端口") }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number))
        }
        if (known) Hint("已保存此主机。请返回主机列表连接。")
        Primary("检查指纹", valid && !known && !model.busy) {
            focus.clearFocus()
            model.inspect(address.trim(), user.trim(), port.toUShort())
        }
    }
}
