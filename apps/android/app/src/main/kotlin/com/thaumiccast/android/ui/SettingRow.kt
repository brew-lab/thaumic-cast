package com.thaumiccast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import com.thaumiccast.android.ui.theme.DsSize
import com.thaumiccast.android.ui.theme.DsSpace
import com.thaumiccast.android.ui.theme.DsType
import com.thaumiccast.android.ui.theme.LocalDsColors

/**
 * A setting (M-setrow): its [label] (`--text-4-fixed`, the desktop density's) with [end] on the
 * same line, and the [description] under them.
 */
@Composable
fun SettingRow(label: String, description: String, modifier: Modifier = Modifier, end: @Composable () -> Unit) {
    val c = LocalDsColors.current
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(DsSpace.s1)) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = DsSize.controlMd),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DsSpace.s4),
        ) {
            BasicText(label, Modifier.weight(1f), style = body(DsType.text4Fixed, c.onSurface, strong = true))
            end()
        }
        BasicText(description, style = body(DsType.text2, c.onSurfaceVariant))
    }
}
