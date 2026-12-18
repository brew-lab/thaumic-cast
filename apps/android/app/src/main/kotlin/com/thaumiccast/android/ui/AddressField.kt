package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.thaumiccast.android.Words
import com.thaumiccast.android.core.AddProblem
import com.thaumiccast.android.core.AddTry
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/**
 * AddressField for a speaker (DESIGN.md M-address), drawn natively: the addresses added, each with
 * Remove, then the field and its button. One try at a time, and only the button shows it: busy
 * ("Knocking politely…", the Clacks in its glyph slot). After a failure the button is failed,
 * "Try again" on the danger container, and a line says why, until the address changes; an address that cannot be right also
 * marks the field. Once its speaker is added the field clears. Each answer is said once. The
 * keyboard closes on a try, so it covers none of this.
 *
 * @param added the addresses added.
 * @param last the last try, if any.
 * @param onAdd tries the typed address.
 * @param onRemove takes an address off the list.
 */
@Composable
fun AddressField(added: List<String>, last: AddTry?, onAdd: (String) -> Unit, onRemove: (String) -> Unit) {
    val words = words()
    val focus = LocalFocusManager.current
    val field = rememberTextFieldState()
    val typed = field.text.toString()
    val busy = last?.running == true
    val problem = last?.problem?.takeIf { typed == last.typed }
    val why = problem?.let { problemText(it, words) }
    val add = {
        if (!busy && typed.isNotBlank()) {
            focus.clearFocus()
            onAdd(typed)
        }
    }
    LaunchedEffect(last) { if (last?.added == true && field.text.toString() == last.typed) field.clearText() }
    Box(Modifier.fillMaxWidth()) {
        DsAnnouncer(
            when {
                busy -> words.onboardingSpeakersManualTesting
                last?.added == true && typed.isEmpty() -> words.settingsManualAdded(address = last.typed.trim())
                else -> why.orEmpty()
            },
        )
        Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s3)) {
            if (added.isNotEmpty()) Added(added, onRemove)
            DsTextField(
                label = words.settingsAddSpeaker,
                state = field,
                placeholder = words.onboardingSpeakersManualIpPlaceholder,
                readOnly = busy,
                error = why.takeIf { problem == AddProblem.INVALID },
                keyboard = KeyboardOptions(
                    autoCorrectEnabled = false,
                    keyboardType = KeyboardType.Decimal,
                    imeAction = ImeAction.Done,
                ),
                input = addressInput,
                onDone = add,
            )
            why?.let { Note(it, warning = true, inset = 0.dp) }
            DsButton(
                when {
                    busy -> words.onboardingSpeakersManualTesting
                    problem != null -> words.tryAgain
                    else -> words.onboardingSpeakersManualAdd
                },
                add,
                Modifier.fillMaxWidth(),
                kind = ButtonKind.TONAL,
                enabled = typed.isNotBlank(),
                status = when {
                    busy -> ButtonStatus.BUSY
                    problem != null -> ButtonStatus.FAILED
                    else -> ButtonStatus.IDLE
                },
            )
        }
    }
}

/**
 * The addresses added, each in a row tall enough to press its Remove: the X, as the desktop's
 * address Chip removes one with its ×, not the square that takes a room out of a cast.
 */
@Composable
private fun Added(addresses: List<String>, onRemove: (String) -> Unit) {
    val words = words()
    Column {
        FieldName(words.settingsManualSpeakers)
        for (address in addresses) {
            key(address) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = DsSize.hitMin),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    BasicText(
                        address,
                        Modifier.weight(1f),
                        style = body(DsType.text4Fixed, LocalDsColors.current.onSurface, tabular = true),
                    )
                    DsIconButton(
                        DsGlyphs.x,
                        words.settingsRemoveSpeakerAddress(address = address),
                        { onRemove(address) },
                    )
                }
            }
        }
    }
}

/** Takes what some languages' number keyboards type: a comma for the point, and their own digits. */
private val addressInput = InputTransformation {
    for (i in 0 until length) {
        val typed = charAt(i)
        val digit = Character.digit(typed, 10)
        val plain = if (digit >= 0) '0' + digit else if (typed == ',' || typed == '\u066B') '.' else typed
        if (plain != typed) replace(i, i + 1, plain.toString())
    }
}

/** The words for [problem]: the desktop app's, and the main screen's for the Wi-Fi. */
private fun problemText(problem: AddProblem, words: Words): String = when (problem) {
    AddProblem.INVALID -> words.onboardingSpeakersManualErrorInvalid
    AddProblem.UNREACHABLE -> words.onboardingSpeakersManualErrorUnreachable
    AddProblem.NOT_SONOS -> words.onboardingSpeakersManualErrorNotSonos
    AddProblem.NOT_ALLOWED -> words.localNetworkNeeded
    AddProblem.NO_WIFI -> words.connectionNoWifi
    AddProblem.OTHER -> words.onboardingSpeakersManualErrorGeneric
}
