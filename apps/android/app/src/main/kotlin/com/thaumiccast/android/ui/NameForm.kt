package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.words

/**
 * A set's name, asked for in place (P-forms): "Save these rooms as a set" in the picker
 * (C-picker) and Rename in Settings › Saved sets (C-setlist). The name field, labelled "Name
 * this set", starts as [initial], selected, and takes focus as the form opens; the error sits
 * under it after a save with no name, until the name is valid again; then Cancel and Save,
 * `--gap-target` apart at the end. Save, or the keyboard's Done, hands the name to [onSave],
 * which is false when the name is empty, and else shuts the form ([onClose]); Cancel, or Escape
 * on a keyboard, shuts it.
 */
@Composable
internal fun NameForm(initial: String, onSave: (String) -> Boolean, onClose: () -> Unit, modifier: Modifier = Modifier) {
    val words = words()
    val name = rememberTextFieldState(initial, TextRange(0, initial.length))
    var refused by rememberSaveable { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    // Not in a preview, which has no keyboard to open.
    val preview = LocalInspectionMode.current
    LaunchedEffect(Unit) { if (!preview) runCatching { focus.requestFocus() } }
    // The error clears as soon as the name is valid.
    LaunchedEffect(name) { snapshotFlow { name.text.isNotBlank() }.collect { if (it) refused = false } }
    val save = {
        if (onSave(name.text.toString())) onClose() else refused = true
    }
    val error = words.setNameRequired.takeIf { refused }
    Column(
        // Both halves of Escape are taken, so neither its fallback Back nor anything else sees it.
        modifier.onPreviewKeyEvent { event ->
            (event.key == Key.Escape).also { if (it && event.type == KeyEventType.KeyUp) onClose() }
        },
        verticalArrangement = Arrangement.spacedBy(DsSpace.s3),
    ) {
        DsTextField(
            words.nameSet,
            name,
            error,
            KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            save,
            Modifier.focusRequester(focus),
        )
        Present(error) { Note(it, warning = true, inset = 0.dp) }
        Row(Modifier.align(Alignment.End), horizontalArrangement = Arrangement.spacedBy(gapTarget)) {
            DsButton(words.cancel, onClose, kind = ButtonKind.QUIET)
            DsButton(words.save, save, kind = ButtonKind.TONAL)
        }
    }
}
