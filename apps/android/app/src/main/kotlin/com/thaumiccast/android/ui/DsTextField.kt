package com.thaumiccast.android.ui

import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.LayoutDirection
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.ui.theme.MorphShape
import com.thaumiccast.android.ui.theme.controlSurface

/**
 * A-text at md under its [label], drawn natively: one line of text in a box that never reshapes.
 * Its edge is `--line-hair` `--outline`; `--line-bold` `--primary` with the ring on focus;
 * `--line-bold` `--danger-ink` while there is an [error]. The label is part of the field, so a
 * press on it starts the typing, and TalkBack reads it with the text and the error. The
 * [placeholder] shows while the field is empty. An [address] (A-text `address`) takes tabular
 * figures, and its text, placeholder and caret run left to right even in a right-to-left
 * language; any other text (a set's name) runs in the language's direction.
 */
@Composable
fun DsTextField(
    label: String,
    state: TextFieldState,
    error: String?,
    keyboard: KeyboardOptions,
    onDone: () -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String? = null,
    readOnly: Boolean = false,
    input: InputTransformation? = null,
    address: Boolean = false,
) {
    val c = LocalDsColors.current
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    // An address reads left to right in every language (A-text `address`, `dir="ltr"`).
    val plain = body(DsType.text4Fixed, c.onSurface, tabular = address)
    val style = if (address) plain.copy(textDirection = TextDirection.Ltr) else plain
    val shape = MorphShape(DsShape.radiusControl, DsShape.shapeBevel, 0f)
    val (width, edge) = when {
        error != null -> DsShape.lineBold to c.dangerInk
        focused -> DsShape.lineBold to c.primary
        else -> DsShape.lineHair to c.outline
    }
    BasicTextField(
        state,
        modifier.fillMaxWidth().semantics(mergeDescendants = true) { error?.let { error(it) } },
        readOnly = readOnly,
        inputTransformation = input,
        textStyle = style,
        keyboardOptions = keyboard,
        onKeyboardAction = { onDone() },
        lineLimits = TextFieldLineLimits.SingleLine,
        interactionSource = source,
        cursorBrush = SolidColor(c.primary),
        decorator = { text ->
            Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
                FieldName(label)
                // An address's box is laid out left to right too, so it starts at its left.
                CompositionLocalProvider(LocalLayoutDirection provides if (address) LayoutDirection.Ltr else LocalLayoutDirection.current) {
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .heightIn(min = DsSize.controlMd)
                            .controlSurface(shape, c.fieldBg, focused, c.surface, c.focus)
                            .border(width, edge, shape)
                            .padding(horizontal = DsSpace.s4),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        if (placeholder != null && state.text.isEmpty()) BasicText(placeholder, style = style.copy(color = c.onSurfaceVariant))
                        text()
                    }
                }
            }
        },
    )
}

/** The name over a field or a list, at the desktop density's `--text-4-fixed` (M-field). */
@Composable
internal fun FieldName(text: String) =
    BasicText(text, style = body(DsType.text4Fixed, LocalDsColors.current.onSurface, strong = true))
