package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.DsSpace

/**
 * Where the Clacks (DESIGN.md A-clacks, the only busy indicator) goes: eight shutters, four by
 * two, at sm (`--space-1 + --line-hair` cells, `--line-hair` gaps: 15 × 7) or md
 * (`--space-2 + --line-hair` cells, `--space-1` gaps: 26 × 12). For now it holds that footprint
 * and draws nothing, so the busy Button, the busy Badge and the searching EmptyState already
 * have their places and nothing moves when the walk is drawn here. The web walks even with
 * reduced motion (a slower fade), so there is no still glyph to show meanwhile.
 */
@Composable
internal fun Clacks(small: Boolean, modifier: Modifier = Modifier) {
    val cell = if (small) DsSpace.s1 + DsShape.lineHair else DsSpace.s2 + DsShape.lineHair
    val gap = if (small) DsShape.lineHair else DsSpace.s1
    Spacer(modifier.size(cell * 4 + gap * 3, cell * 2 + gap))
}
