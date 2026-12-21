package com.thaumiccast.android.core

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager

/**
 * The microphone permission, under which Android files hearing other apps: a cast captures
 * their sound with it, so without it a cast has none.
 */
object Microphone {
    /** The runtime permission to ask for. */
    const val permission: String = Manifest.permission.RECORD_AUDIO

    /** Whether the app may hear other apps. */
    fun allowed(context: Context): Boolean = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED
}
