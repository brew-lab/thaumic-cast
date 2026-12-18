package com.thaumiccast.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import com.thaumiccast.android.ui.theme.DsShape
import com.thaumiccast.android.ui.theme.LocalDsColors

/** A Divider (A-divider): `--line-hair` of `--divider`, between groups inside one Card. TalkBack skips it. */
@Composable
fun DsDivider() {
    Box(
        Modifier
            .fillMaxWidth()
            .height(DsShape.lineHair)
            .background(LocalDsColors.current.divider),
    )
}
