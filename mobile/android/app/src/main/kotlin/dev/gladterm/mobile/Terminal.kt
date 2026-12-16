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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.gladterm_mobile.TerminalKey

@Composable
fun ColumnScope.Terminal(page: Page.Terminal, model: Controller) {
    val frame = page.screen
    Row(Modifier.fillMaxWidth().padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(page.host.connectionTitle(), Modifier.weight(1f), fontSize = 14.sp,
            color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Chip(when {
            frame.exit != null -> R.string.ended
            frame.controlled -> R.string.in_control
            else -> R.string.read_only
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
        val lines = frame.offset.toInt()
        Row(verticalAlignment = Alignment.CenterVertically) {
            Hint(pluralStringResource(R.plurals.scrollback, lines, lines), Modifier.weight(1f))
            if (frame.controlled) {
                TextButton(onClick = { model.live(page) }) { Text(stringResource(R.string.to_bottom)) }
            }
        }
    } else if (frame.controlled && frame.exit == null) {
        Controls(page, model)
    } else {
        Hint(stringResource(if (frame.exit != null) R.string.last_screen else R.string.selection_hint),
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
            placeholder = { Text(stringResource(R.string.single_line)) },
            shape = RoundedCornerShape(14.dp),
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { focus.clearFocus() })
        )
        Button(onClick = { model.send(page, input) { input = "" } },
            enabled = input.isNotEmpty() && valid && !model.busy, shape = RoundedCornerShape(14.dp),
            modifier = Modifier.height(52.dp)) { Text(stringResource(R.string.send)) }
    }
    Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((key, icon, name) in listOf(
            Triple(TerminalKey.LEFT, R.drawable.arrow_left, R.string.key_left),
            Triple(TerminalKey.UP, R.drawable.arrow_up, R.string.key_up),
            Triple(TerminalKey.DOWN, R.drawable.arrow_down, R.string.key_down),
            Triple(TerminalKey.RIGHT, R.drawable.arrow_right, R.string.key_right),
            Triple(TerminalKey.TAB, R.drawable.arrow_right_to_line, R.string.key_tab)
        )) {
            FilledTonalButton(onClick = { model.press(page, key) }, enabled = !model.busy,
                modifier = Modifier.weight(1f),
                colors = ButtonDefaults.filledTonalButtonColors(
                    containerColor = MaterialTheme.colorScheme.surfaceVariant,
                    contentColor = MaterialTheme.colorScheme.primary),
                contentPadding = PaddingValues(2.dp)) {
                Icon(painterResource(icon), stringResource(name), Modifier.size(20.dp))
            }
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((key, label) in listOf(TerminalKey.ESCAPE to R.string.key_escape,
            TerminalKey.INTERRUPT to R.string.key_interrupt, TerminalKey.ENTER to R.string.key_enter)) {
            OutlinedButton(onClick = { model.press(page, key) },
                enabled = !model.busy && (key != TerminalKey.ENTER || input.isEmpty()),
                modifier = Modifier.weight(1f), contentPadding = PaddingValues(4.dp)) {
                Text(stringResource(label), fontFamily = FontFamily.Monospace)
            }
        }
    }
    val hint = when {
        !valid -> R.string.invalid_input
        input.isNotEmpty() -> R.string.draft_hint
        else -> R.string.send_hint
    }
    Hint(stringResource(hint), Modifier.padding(bottom = 8.dp))
}
