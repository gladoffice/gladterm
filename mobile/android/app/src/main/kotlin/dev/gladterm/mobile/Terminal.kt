package dev.gladterm.mobile

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun ColumnScope.Terminal(page: Page.Terminal, model: Controller) {
    val frame = page.screen
    Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(page.host.endpoint, Modifier.weight(1f), fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Chip(when {
            frame.exit != null -> "已结束"
            frame.controlled -> "控制中"
            else -> "只读"
        }, frame.controlled)
    }

    Surface(Modifier.weight(1f).fillMaxWidth(), shape = RoundedCornerShape(14.dp),
        color = Color(0xFF070E18), contentColor = Color(0xFFD8E6FA)) {
        Box(Modifier.padding(12.dp).verticalScroll(rememberScrollState()).horizontalScroll(rememberScrollState())) {
            SelectionContainer {
                Text(frame.text, softWrap = false, fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp, lineHeight = 18.sp)
            }
        }
    }

    if (frame.offset > 0u) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Hint("正在查看历史 · ${frame.offset} 行", Modifier.weight(1f))
            if (frame.controlled) {
                TextButton(onClick = { model.live(page) }) { Text("回到底部") }
            }
        }
    } else if (frame.controlled && frame.exit == null) {
        Controls(page, model)
    } else {
        Hint(if (frame.exit != null) "会话已结束，显示最后一屏。" else "长按选择并复制。拖动查看屏幕其余部分。",
            Modifier.padding(vertical = 14.dp))
    }
}

@Composable
private fun Controls(page: Page.Terminal, model: Controller) {
    // A draft never survives disconnect, release, or activity recreation.
    var input by remember { mutableStateOf("") }
    val valid = input.none(Char::isISOControl) && input.encodeToByteArray().size <= 4095
    val focus = LocalFocusManager.current
    Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        OutlinedTextField(
            value = input,
            onValueChange = { input = it },
            isError = !valid,
            modifier = Modifier.weight(1f),
            readOnly = model.busy,
            singleLine = true,
            placeholder = { Text("单行输入") },
            shape = RoundedCornerShape(14.dp),
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { focus.clearFocus() })
        )
        Button(onClick = { model.send(page, input) { input = "" } },
            enabled = input.isNotEmpty() && valid && !model.busy, shape = RoundedCornerShape(14.dp),
            modifier = Modifier.height(52.dp)) { Text("发送") }
    }
    Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((key, text) in listOf("Esc" to "\u001b", "Ctrl+C" to "\u0003", "Enter" to "\r")) {
            OutlinedButton(onClick = { model.send(page, text) },
                enabled = !model.busy && (text != "\r" || input.isEmpty()),
                modifier = Modifier.weight(1f), contentPadding = PaddingValues(4.dp)) {
                Text(key, fontFamily = FontFamily.Monospace)
            }
        }
    }
    val hint = when {
        !valid -> "请使用不含控制字符的单行文字，最多 4095 字节。"
        input.isNotEmpty() -> "先发送或清空草稿，再按 Enter。"
        else -> "发送只输入文本。核对终端后，按 Enter 回车。"
    }
    Hint(hint, Modifier.padding(bottom = 8.dp))
}
