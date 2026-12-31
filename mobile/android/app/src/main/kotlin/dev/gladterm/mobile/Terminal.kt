package dev.gladterm.mobile

import android.view.KeyEvent
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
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
import androidx.compose.ui.unit.Constraints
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
    // Only sending, the person or leaving this page ends a draft. It survives a release
    // and the end of the session, but never a disconnect or activity recreation.
    val draft = remember { mutableStateOf(TextFieldValue()) }
    val short = shortScreen()
    // Rotation only places these parts differently. An editor that moves to another
    // parent loses its focus, which closes the keyboard and ends a composition.
    Layout(content = {
        Screen(frame)
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Footer(page, model, draft)
            if (short) Status(page)
        }
        if (!short) Status(page)
    }, modifier = Modifier.weight(1f).fillMaxWidth()) { parts, area ->
        val width = area.maxWidth
        val height = area.maxHeight
        if (short) {
            // Keep the terminal visible beside the keyboard and controls.
            val side = 300.dp.roundToPx()
            val bottom = (height - 8.dp.roundToPx()).coerceAtLeast(0)
            val screen = parts[0].measure(Constraints.fixed(width - side - 12.dp.roundToPx(), bottom))
            val controls = parts[1].measure(Constraints(side, side, 0, bottom))
            layout(width, height) {
                screen.place(0, 0)
                controls.place(width - side, 0)
            }
        } else {
            val status = parts[2].measure(Constraints.fixedWidth(width))
            val controls = parts[1].measure(Constraints(width, width, 0, (height * 0.78f).toInt()))
            val rest = (height - status.height - controls.height).coerceAtLeast(0)
            val screen = parts[0].measure(Constraints.fixed(width, rest))
            layout(width, height) {
                status.place(0, 0)
                screen.place(0, status.height)
                controls.place(0, status.height + rest)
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
private fun Screen(frame: Snapshot) {
    Surface(shape = RoundedCornerShape(14.dp),
        color = Color(0xFF070E18), contentColor = Color(0xFFD8E6FA)) {
        // Measured from the end: the prompt shows first and stays above the keyboard.
        Box(Modifier.padding(12.dp).verticalScroll(rememberScrollState(), reverseScrolling = true)
            .horizontalScroll(rememberScrollState())) {
            SelectionContainer {
                // A selection ends when its text changes. With one text for each row it
                // survives output elsewhere, and copying still joins rows with line ends.
                Column {
                    for (row in frame.text.split('\n')) {
                        Text(row, softWrap = false, fontFamily = FontFamily.Monospace,
                            fontSize = 13.sp, lineHeight = 18.sp)
                    }
                }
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
        return
    } else {
        Hint(stringResource(if (frame.exit != null) R.string.last_screen else R.string.selection_hint),
            Modifier.padding(vertical = 14.dp))
    }
    if (draft.value.text.isNotEmpty()) {
        // Without control this text has nowhere to go. It can still be copied.
        OutlinedTextField(value = draft.value.text, onValueChange = {}, readOnly = true,
            modifier = Modifier.fillMaxWidth().padding(bottom = 8.dp), singleLine = true,
            label = { Text(stringResource(R.string.unsent)) }, shape = RoundedCornerShape(14.dp))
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
        val shown = page.screen.revision to input.text
        // The field stays editable, or the keyboard would close. Take the text out
        // so it cannot be sent twice. Put it back only if the host refuses it.
        Button(onClick = {
            if (!model.busy) {
                val text = input.text
                input = TextFieldValue()
                model.send(page, text) {
                    val all = text + input.text
                    input = TextFieldValue(all, TextRange(all.length))
                }
            }
        },
            enabled = input.text.isNotEmpty() && valid && !model.busy, shape = RoundedCornerShape(14.dp),
            interactionSource = pressesFor(shown),
            modifier = Modifier.heightIn(min = 52.dp).touchesFor(shown)) { Text(stringResource(R.string.send)) }
    }
    Keys(page, model, input.text.isEmpty())
    val hint = when {
        !valid -> R.string.invalid_input
        input.text.isNotEmpty() -> R.string.draft_hint
        else -> R.string.send_hint
    }
    Hint(stringResource(hint), Modifier.padding(bottom = 8.dp))
}

// The keys that click a focused button.
private val CLICK_KEYS = setOf(KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER,
    KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_SPACE)

// A press must not outlive the screen it was meant for. Do not replace the button for
// that: a screen reader would lose its place at every new frame. These two cancel a held
// touch and a held key of a keyboard when SHOWN changes, and the button stays.
@Composable
private fun Modifier.touchesFor(shown: Any?): Modifier {
    val current by rememberUpdatedState(shown)
    // A repeated key would count as a new press after that.
    return onPreviewKeyEvent {
        it.nativeKeyEvent.repeatCount > 0 && it.nativeKeyEvent.keyCode in CLICK_KEYS
    }.pointerInput(Unit) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val pressed = current
            do {
                // The button sees the release after this and drops a consumed one.
                // Movements stay, so that a drag still scrolls the controls.
                val event = awaitPointerEvent(PointerEventPass.Initial)
                if (current != pressed) event.changes.forEach { if (it.changedToUp()) it.consume() }
            } while (event.changes.any { it.pressed })
        }
    }
}

@Composable
private fun pressesFor(shown: Any?) = remember(shown) { MutableInteractionSource() }

@Composable
private fun Keys(page: Page.Terminal, model: Controller, allowEnter: Boolean) {
    val shown = page.screen.revision
    Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((code, icon, name) in listOf(
            Triple(TerminalKey.LEFT, R.drawable.arrow_left, R.string.key_left),
            Triple(TerminalKey.UP, R.drawable.arrow_up, R.string.key_up),
            Triple(TerminalKey.DOWN, R.drawable.arrow_down, R.string.key_down),
            Triple(TerminalKey.RIGHT, R.drawable.arrow_right, R.string.key_right),
            Triple(TerminalKey.TAB, R.drawable.arrow_right_to_line, R.string.key_tab)
        )) {
            FilledTonalButton(onClick = { model.press(page, code) }, enabled = !model.busy,
                modifier = Modifier.weight(1f).touchesFor(shown),
                interactionSource = pressesFor(shown),
                colors = ButtonDefaults.filledTonalButtonColors(
                    containerColor = MaterialTheme.colorScheme.surfaceVariant,
                    contentColor = MaterialTheme.colorScheme.primary),
                contentPadding = PaddingValues(2.dp)) {
                Icon(painterResource(icon), stringResource(name), Modifier.size(20.dp))
            }
        }
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((code, label) in listOf(TerminalKey.ESCAPE to R.string.key_escape,
            TerminalKey.INTERRUPT to R.string.key_interrupt, TerminalKey.ENTER to R.string.key_enter)) {
            // Ctrl+C answers no prompt, so a new frame does not cancel its tap.
            val pressed = shown.takeIf { code != TerminalKey.INTERRUPT }
            OutlinedButton(onClick = { model.press(page, code) },
                enabled = !model.busy && (code != TerminalKey.ENTER || allowEnter),
                modifier = Modifier.weight(1f).touchesFor(pressed),
                interactionSource = pressesFor(pressed), contentPadding = PaddingValues(4.dp)) {
                Text(stringResource(label), fontFamily = FontFamily.Monospace)
            }
        }
    }
}
