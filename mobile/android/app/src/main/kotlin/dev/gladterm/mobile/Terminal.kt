package dev.gladterm.mobile

import androidx.compose.foundation.ScrollState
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
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.nio.charset.CharacterCodingException
import uniffi.gladterm_mobile.Snapshot
import uniffi.gladterm_mobile.TerminalKey
import uniffi.gladterm_mobile.validDraft

@Composable
fun ColumnScope.Terminal(page: Page.Terminal, model: Controller) {
    val frame = page.screen
    // A paired connection ends with the screen and needs a new code. Stay awake.
    val view = LocalView.current
    val awake = page.host == null && frame.exit == null
    DisposableEffect(view, awake) {
        view.keepScreenOn = awake
        onDispose { view.keepScreenOn = false }
    }
    val typing = frame.controlled && frame.exit == null && frame.offset == 0u
    // A draft survives rotation, but never disconnect, release, or activity recreation.
    val draft = remember(typing) { mutableStateOf(TextFieldValue()) }
    // Move the existing editor, including focus, selection and marked text.
    val footer = remember(draft) {
        movableContentOf<Page.Terminal> { current -> Footer(current, model, draft) }
    }
    // Both layouts share the position, so it survives rotation.
    val vertical = rememberScrollState()
    val horizontal = rememberScrollState()
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        if (shortScreen()) {
            // Keep the terminal visible beside the keyboard and controls.
            Row(Modifier.fillMaxSize().padding(bottom = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Screen(frame, vertical, horizontal, Modifier.weight(1f).fillMaxHeight())
                Column(Modifier.width(300.dp).fillMaxHeight().verticalScroll(rememberScrollState())) {
                    footer(page)
                    Status(page)
                }
            }
        } else {
            val maxControlsHeight = maxHeight * 0.78f
            Column {
                Status(page)
                Screen(frame, vertical, horizontal, Modifier.weight(1f).fillMaxWidth())
                Column(Modifier.heightIn(max = maxControlsHeight).verticalScroll(rememberScrollState())) {
                    footer(page)
                }
            }
        }
    }
}

@Composable
private fun Status(page: Page.Terminal) {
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
}

@Composable
private fun Screen(frame: Snapshot, vertical: ScrollState, horizontal: ScrollState, modifier: Modifier) {
    Surface(modifier, shape = RoundedCornerShape(14.dp),
        color = Color(0xFF070E18), contentColor = Color(0xFFD8E6FA)) {
        // Measured from the end: the prompt shows first and stays above the keyboard.
        Box(Modifier.padding(12.dp).verticalScroll(vertical, reverseScrolling = true).horizontalScroll(horizontal)) {
            SelectionContainer {
                Text(frame.text, softWrap = false, fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp, lineHeight = 18.sp)
            }
        }
    }
}

@Composable
private fun Footer(page: Page.Terminal, model: Controller, draft: MutableState<TextFieldValue>) {
    val frame = page.screen
    if (frame.offset > 0u) {
        val lines = frame.offset.toInt()
        Row(verticalAlignment = Alignment.CenterVertically) {
            Hint(pluralStringResource(R.plurals.scrollback, lines, lines), Modifier.weight(1f))
            if (frame.controlled) {
                TextButton(onClick = { model.live(page) }) { Text(stringResource(R.string.to_bottom)) }
            }
        }
    } else if (frame.controlled && frame.exit == null) {
        Controls(page, model, draft)
    } else {
        Hint(stringResource(if (frame.exit != null) R.string.last_screen else R.string.selection_hint),
            Modifier.padding(vertical = 14.dp))
    }
}

@Composable
private fun Controls(page: Page.Terminal, model: Controller, draft: MutableState<TextFieldValue>) {
    var input by draft
    // Do not wait for the end of a composition. Some keyboards also mark an
    // ordinary word, and Send types exactly the text that is visible.
    val valid = remember(input.text) {
        try {
            validDraft(input.text)
        } catch (_: CharacterCodingException) {
            // UniFFI rejects an incomplete UTF-16 pair during editing.
            false
        }
    }
    val focus = LocalFocusManager.current
    Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        OutlinedTextField(
            value = input,
            onValueChange = { input = it },
            isError = !valid,
            modifier = Modifier.weight(1f),
            singleLine = true,
            label = { Text(stringResource(R.string.single_line)) },
            shape = RoundedCornerShape(14.dp),
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { focus.clearFocus() })
        )
        // A new frame disposes the pressed button and cancels its gesture.
        // Never replace the editor itself when the terminal redraws.
        key(page.screen.revision, input.text) {
            val text = input.text
            // The field stays editable, or the keyboard would close. Keep later typing.
            val sent = {
                if (input.text.startsWith(text)) {
                    val rest = input.text.removePrefix(text)
                    input = TextFieldValue(rest, TextRange(rest.length))
                }
            }
            Button(onClick = { model.send(page, text, sent) },
                enabled = input.text.isNotEmpty() && valid && !model.busy, shape = RoundedCornerShape(14.dp),
                modifier = Modifier.heightIn(min = 52.dp)) { Text(stringResource(R.string.send)) }
        }
    }
    Keys(page, model, input.text.isEmpty())
    val hint = when {
        !valid -> R.string.invalid_input
        input.text.isNotEmpty() -> R.string.draft_hint
        else -> R.string.send_hint
    }
    Hint(stringResource(hint), Modifier.padding(bottom = 8.dp))
}

@Composable
private fun Keys(page: Page.Terminal, model: Controller, allowEnter: Boolean) {
    Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((code, icon, name) in listOf(
            Triple(TerminalKey.LEFT, R.drawable.arrow_left, R.string.key_left),
            Triple(TerminalKey.UP, R.drawable.arrow_up, R.string.key_up),
            Triple(TerminalKey.DOWN, R.drawable.arrow_down, R.string.key_down),
            Triple(TerminalKey.RIGHT, R.drawable.arrow_right, R.string.key_right),
            Triple(TerminalKey.TAB, R.drawable.arrow_right_to_line, R.string.key_tab)
        )) {
            key(page.screen.revision) {
                FilledTonalButton(onClick = { model.press(page, code) }, enabled = !model.busy,
                    modifier = Modifier.weight(1f),
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = MaterialTheme.colorScheme.surfaceVariant,
                        contentColor = MaterialTheme.colorScheme.primary),
                    contentPadding = PaddingValues(2.dp)) {
                    Icon(painterResource(icon), stringResource(name), Modifier.size(20.dp))
                }
            }
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((code, label) in listOf(TerminalKey.ESCAPE to R.string.key_escape,
            TerminalKey.INTERRUPT to R.string.key_interrupt, TerminalKey.ENTER to R.string.key_enter)) {
            // Ctrl+C answers no prompt, so a new frame does not cancel its tap.
            key(if (code == TerminalKey.INTERRUPT) null else page.screen.revision) {
                OutlinedButton(onClick = { model.press(page, code) },
                    enabled = !model.busy && (code != TerminalKey.ENTER || allowEnter),
                    modifier = Modifier.weight(1f), contentPadding = PaddingValues(4.dp)) {
                    Text(stringResource(label), fontFamily = FontFamily.Monospace)
                }
            }
        }
    }
}
