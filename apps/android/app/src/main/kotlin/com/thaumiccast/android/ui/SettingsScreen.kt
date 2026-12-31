package com.thaumiccast.android.ui

import android.util.Log
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.UriHandler
import androidx.compose.ui.res.stringResource
import com.thaumiccast.android.R
import androidx.compose.ui.semantics.clearAndSetSemantics
import com.thaumiccast.android.core.AddTry
import com.thaumiccast.android.rooms.RemovedSet
import com.thaumiccast.android.rooms.SavedSet
import com.thaumiccast.android.settings.AppSettings
import com.thaumiccast.android.settings.waitsForNextCast
import com.thaumiccast.android.ui.theme.DsCh
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors
import com.thaumiccast.android.words

/** The longest head start: core's `MAX_PCM_CONNECT_BURST_MS`. */
private const val HEAD_START_MAX_MS = 2000

/** The step between head starts; the desktop app's choices are all multiples of it. */
private const val HEAD_START_STEP_MS = 250

/** The privacy policy, on the website; Google Play asks for a link to it in the app. */
private const val PRIVACY_URL = "https://www.thaumiccast.com/privacy/"

/**
 * Settings › Saved sets: the [saved] sets, which [onRename] renames (false for an empty name)
 * and [onRemove] removes at once; the set [removed] last, if its Toast still shows, which
 * [onUndo] puts back and [onDismiss] puts away.
 */
class SettingsSets(
    val saved: List<SavedSet>,
    val removed: RemovedSet?,
    val onRename: (String, String) -> Boolean,
    val onRemove: (SavedSet) -> Unit,
    val onUndo: () -> Unit,
    val onDismiss: () -> Unit,
)

/**
 * The settings, in four Cards: Casting is the phone's own say in any cast, Speakers belongs to
 * what feeds the speakers, which is the core built into the app, Saved sets lists the sets saved
 * on the main screen ([SetList]), and the app's name with its version under it closes the page,
 * with Introduction, whose Show again goes through the first-run tour again, and Privacy policy.
 * A set removed shows the Toast at the page's end, "{{name}} removed." with Undo (M-toast),
 * until the next action on the list, its X, or leaving the page.
 *
 * @param settings the settings now.
 * @param version the app's version.
 * @param added the addresses of the speakers added by hand.
 * @param lastTry the last try at adding one, if any.
 * @param onChange called with a change to make to the settings.
 * @param onAdd tries a typed address.
 * @param onRemove takes an added address off the list.
 * @param arrival takes focus to the title when the page arrives ([Page]).
 * @param sets the saved sets and what can be done to them; without, no Saved sets card.
 * @param onIntroduction shows the first-run tour again; without, no Introduction row.
 * @param startedWith the settings the live cast started with, if one is live.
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
    sets: SettingsSets? = null,
    onIntroduction: (() -> Unit)? = null,
    startedWith: AppSettings? = null,
) {
    val words = words()
    val browser = LocalUriHandler.current
    // The Toast rises in as it opens its room, and stays shown while it leaves.
    val removed = rememberPresent(sets?.removed, TOAST)
    val toast: (@Composable () -> Unit)? = removed.value?.let { r ->
        {
            Slot(removed, rise = true) {
                DsToast(words.setRemoved(name = r.set.name), { sets?.onDismiss?.invoke() }, action = NoticeAction(words.undo) { sets?.onUndo?.invoke() })
            }
        }
    }
    Page(words.settingsTitle, arrival = arrival, toast = toast) {
        CastingCard(
            settings,
            startedWith,
            onLimitOn = { on -> onChange { it.copy(startLimitOn = on) } },
            onLimit = { level -> onChange { it.copy(startLimit = level) } },
            onLowDelay = { on -> onChange { it.copy(lowDelay = on) } },
            onMute = { on -> onChange { it.copy(mutePhone = on) } },
        )
        DsCard(words.onboardingStepSpeakers) {
            PresentColumn(DsSpace.s4) {
                // Every cast from this phone goes without a head start while Low delay is on.
                Present(settings.headStartMs.takeIf { !settings.lowDelay }) { headStartMs ->
                    PresentColumn(DsSpace.s4) {
                        HeadStart(headStartMs) { ms -> onChange { it.copy(headStartMs = ms) } }
                        NextCastNotice(startedWith, settings) { it.headStartMs }
                        DsDivider()
                    }
                }
                AddressField(added, lastTry, onAdd, onRemove)
            }
        }
        sets?.let {
            DsCard(words.setsSectionTitle, subtitle = words.savedSetsHint(action = words.saveSet)) {
                SetList(it.saved, it.onRename, it.onRemove, onEdit = it.onDismiss)
            }
        }
        // The app's name over its version, in place of the extension's "About" (§11 call 109).
        // Show again leaves out the steps already done, so it also mends a permission refused.
        DsCard(stringResource(R.string.app_name), subtitle = words.aboutVersion(version = version)) {
            onIntroduction?.let {
                SettingRow(words.settingsIntroduction, words.settingsIntroductionDescription) {
                    DsButton(words.settingsIntroductionShow, it, kind = ButtonKind.QUIET, small = true)
                }
            }
            SettingRow(words.privacyPolicy, words.privacyPolicyDescription) {
                DsButton(words.privacyPolicyRead, { browser.openOrLog(PRIVACY_URL) }, kind = ButtonKind.QUIET, small = true)
            }
        }
    }
}

/** Opens [url] in the browser; on a phone with none, where openUri throws, only logs it. */
private fun UriHandler.openOrLog(url: String) {
    try {
        openUri(url)
    } catch (e: IllegalArgumentException) {
        Log.w("SettingsScreen", "nothing opens $url", e)
    }
}

/**
 * The level a cast starts no louder than, a Switch and its Slider while it is on; whether it
 * starts with low delay; and whether the phone is muted while it casts.
 */
@Composable
private fun CastingCard(
    settings: AppSettings,
    startedWith: AppSettings?,
    onLimitOn: (Boolean) -> Unit,
    onLimit: (Int) -> Unit,
    onLowDelay: (Boolean) -> Unit,
    onMute: (Boolean) -> Unit,
) {
    val words = words()
    DsCard(words.settingsCasting) {
        PresentColumn(DsSpace.s2) {
            DsSwitch(words.startCeilingEnable, words.startCeilingDescription, settings.startLimitOn, onLimitOn)
            // The Slider opens its room as the Switch turns on, and closes it as it turns off.
            Present(settings.startLimit.takeIf { settings.startLimitOn }) { DsSlider(words.startCeilingEnable, it, onLimit, readout = DsCh.CH_VOLUME) }
        }
        DsDivider()
        PresentColumn(DsSpace.s2) {
            DsSwitch(words.lowDelayEnable, words.lowDelayDescription, settings.lowDelay, onLowDelay)
            NextCastNotice(startedWith, settings) { it.lowDelay }
        }
        DsDivider()
        DsSwitch(words.mutePhone, words.mutePhoneDescription, settings.mutePhone, onMute)
    }
}

/**
 * Says that the cast playing now keeps the setting [of] reads as it was, while that is so
 * ([waitsForNextCast]). It opens under the setting, so the control stays where the finger is.
 */
@Composable
private fun NextCastNotice(startedWith: AppSettings?, now: AppSettings, of: (AppSettings) -> Any) {
    Present(Unit.takeIf { waitsForNextCast(startedWith, now, of) }) { DsNotice(Tone.INFO, lead = null, text = words().nextCastNotice(count = 1)) }
}

/**
 * The speaker head start, with its value on the name's line. TalkBack hears it all from the
 * slider, its name, what it does and its value, as one stop, as it hears a Switch's row.
 */
@Composable
private fun HeadStart(headStartMs: Int, onHeadStart: (Int) -> Unit) {
    val words = words()
    val shown = { ms: Int -> if (ms == 0) words.audioHeadStartValueOff else words.audioOptionMs(value = ms) }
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
