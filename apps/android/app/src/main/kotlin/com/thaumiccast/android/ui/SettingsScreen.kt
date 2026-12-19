package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.res.stringResource
import com.thaumiccast.android.R
import androidx.compose.ui.semantics.clearAndSetSemantics
import com.thaumiccast.android.core.AddTry
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.ui.theme.DsCh
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/** The longest head start: core's `MAX_PCM_CONNECT_BURST_MS`. */
private const val HEAD_START_MAX_MS = 2000

/** The step between head starts; the desktop app's choices are all multiples of it. */
private const val HEAD_START_STEP_MS = 250

/**
 * The settings, in three Cards: Casting is the phone's own say in any cast, Speakers belongs to
 * what feeds the speakers, which is the core built into the app, and the app's name with its
 * version under it closes the page.
 *
 * @param settings the settings now.
 * @param version the app's version.
 * @param added the addresses of the speakers added by hand.
 * @param lastTry the last try at adding one, if any.
 * @param onChange called with a change to make to the settings.
 * @param onAdd tries a typed address.
 * @param onRemove takes an added address off the list.
 * @param arrival takes focus to the title when the page arrives ([Page]).
 */
@Composable
fun SettingsScreen(
    settings: AppSettings,
    version: String,
    added: List<String>,
    lastTry: AddTry?,
    onChange: ((AppSettings) -> AppSettings) -> Unit,
    onAdd: (String) -> Unit,
    onRemove: (String) -> Unit,
    arrival: FocusRequester? = null,
) {
    val words = words()
    Page(words.settingsTitle, arrival = arrival) {
        CastingCard(
            settings,
            onLimitOn = { on -> onChange { it.copy(startLimitOn = on) } },
            onLimit = { level -> onChange { it.copy(startLimit = level) } },
        )
        DsCard(words.onboardingStepSpeakers) {
            HeadStart(settings.headStartMs) { ms -> onChange { it.copy(headStartMs = ms) } }
            DsDivider()
            AddressField(added, lastTry, onAdd, onRemove)
        }
        // The app's name over its version, in place of the extension's "About" (§11 call 109).
        DsCard(stringResource(R.string.app_name), subtitle = words.aboutVersion(version = version))
    }
}

/** The level a cast starts no louder than: a Switch, and its Slider while it is on. */
@Composable
private fun CastingCard(settings: AppSettings, onLimitOn: (Boolean) -> Unit, onLimit: (Int) -> Unit) {
    val words = words()
    DsCard(words.settingsCasting) {
        PresentColumn(DsSpace.s2) {
            DsSwitch(words.startCeilingEnable, words.startCeilingDescription, settings.startLimitOn, onLimitOn)
            // The Slider opens its room as the Switch turns on, and closes it as it turns off.
            Present(settings.startLimit.takeIf { settings.startLimitOn }) { DsSlider(words.startCeilingEnable, it, onLimit, readout = DsCh.CH_VOLUME) }
        }
    }
}

/**
 * The speaker head start, with its value on the name's line. TalkBack hears it all from the
 * slider, its name, what it does and its value, as one stop, as it hears a Switch's row.
 */
@Composable
private fun HeadStart(headStartMs: Int, onHeadStart: (Int) -> Unit) {
    val words = words()
    val shown = { ms: Int -> if (ms == 0) words.audioHeadStartValueOff else words.audioOptionMs(value = ms.toString()) }
    Column(verticalArrangement = Arrangement.spacedBy(DsSpace.s2)) {
        SettingRow(words.audioHeadStart, words.headStartDescription, Modifier.clearAndSetSemantics { }) {
            BasicText(
                shown(headStartMs),
                style = body(DsType.text4Fixed, LocalDsColors.current.onSurfaceVariant, tabular = true),
            )
        }
        DsSlider(
            label = words.audioHeadStart,
            value = headStartMs,
            onChange = onHeadStart,
            max = HEAD_START_MAX_MS,
            step = HEAD_START_STEP_MS,
            valueText = shown,
            description = words.headStartDescription,
        )
    }
}
