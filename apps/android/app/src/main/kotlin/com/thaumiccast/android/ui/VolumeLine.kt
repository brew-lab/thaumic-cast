package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import com.thaumiccast.android.ui.theme.DsCh
import com.thaumiccast.android.ui.theme.DsGlyphs
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.words
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * One volume line (DESIGN.md M-roomrow `cast`, M-groupvol; packages/ui VolumeLine): mute
 * (IconButton quiet md, pressed swaps the glyph, no fill) › Slider › its value in a
 * `--ch-volume` box › with [slot], the Remove slot, an IconButton wide, holding [trailing] or
 * nothing, so every row of a cast lines up. A cast's only room and the master keep no slot, so
 * their line runs the card's full width. It owns the timing ([VolumeLineControl]): the slider
 * answers at once, the speaker is told after a pause, and levels from the speaker wait until the
 * hand is still.
 *
 * @param name who it is for ("Kitchen").
 * @param volume the speaker's level, or null while not known ("…").
 * @param muted whether the speaker is muted.
 * @param fixed a fixed output: mute and the slider are disabled; the value stays readable.
 * @param onVolume tells the speaker a new level, after the pause, and unmutes a muted one;
 *   false when it could not, so the slider goes back to the speaker's level.
 * @param onMute mutes (true) or unmutes.
 * @param disabled inert for now (no room plays the cast yet, or the room is joining): mute and
 *   the slider keep their places, drawn disabled.
 * @param slot keep the Remove slot at the end.
 * @param trailing what the slot holds (Remove), if anything.
 */
@Composable
fun VolumeLine(
    name: String,
    volume: Int?,
    muted: Boolean,
    fixed: Boolean,
    onVolume: (Int) -> Boolean,
    onMute: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    disabled: Boolean = false,
    slot: Boolean = false,
    trailing: (@Composable () -> Unit)? = null,
) {
    val words = words()
    val scope = rememberCoroutineScope()
    var level by remember { mutableStateOf(volume) }
    val control = remember {
        VolumeLineControl(
            volume,
            { ms, action -> scope.launch { delay(ms); action() }.let { job -> Timer { job.cancel() } } },
        ) { level = it }
    }
    control.onVolume = onVolume
    control.onMuteToggle = { onMute(!control.muted) }
    control.muted = muted
    LaunchedEffect(volume) { control.external(volume) }
    DisposableEffect(control) { onDispose { control.dispose() } }

    Row(
        modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DsSpace.s3),
    ) {
        DsToggleIconButton(
            glyph = DsGlyphs.volume,
            pressedGlyph = DsGlyphs.volumeOff,
            label = words.muteSpeaker(name = name),
            pressed = muted,
            stateText = if (muted) words.stateMuted else words.stateNotMuted,
            onPress = control::toggleMute,
            enabled = !fixed && !disabled,
        )
        DsSlider(
            label = words.volumeSpeaker(name = name),
            value = level,
            onChange = control::change,
            modifier = Modifier.weight(1f),
            valueText = if (fixed) { _ -> words.volumeFixedHint } else Int::toString,
            unknownText = words.volumeNotKnown,
            enabled = !fixed && !disabled,
            readout = DsCh.CH_VOLUME,
            onPointerDown = control::pointerDown,
            onPointerUp = control::pointerUp,
        )
        if (slot) Box(Modifier.size(DsSize.controlSm), contentAlignment = Alignment.Center) { trailing?.invoke() }
    }
}
