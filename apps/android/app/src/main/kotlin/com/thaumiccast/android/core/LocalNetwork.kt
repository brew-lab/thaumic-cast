package com.thaumiccast.android.core

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build

/**
 * The Local network permission. From API 37 every LAN connection and all UDP need it, so core
 * can neither find nor play to a speaker without it; below 37 there is no such permission.
 */
object LocalNetwork {
    /** The runtime permission to ask for, or null where the platform has none. */
    val permission: String?
        get() = if (Build.VERSION.SDK_INT >= 37) Manifest.permission.ACCESS_LOCAL_NETWORK else null

    /** Whether the app may reach the LAN. */
    fun allowed(context: Context): Boolean {
        val needed = permission ?: return true
        return context.checkSelfPermission(needed) == PackageManager.PERMISSION_GRANTED
    }
}
