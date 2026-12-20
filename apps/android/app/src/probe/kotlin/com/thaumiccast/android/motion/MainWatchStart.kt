package com.thaumiccast.android.motion

import android.content.ContentProvider
import android.content.ContentValues
import android.net.Uri

/**
 * Starts [MainWatch] in debug and benchmark builds. A provider is created in the application's
 * bind, before any activity's launch message, so the watch times that message whole; the
 * probe's manifest declares it, so a release build has none. It serves nothing.
 */
internal class MainWatchStart : ContentProvider() {
    override fun onCreate(): Boolean {
        MainWatch.watch()
        return true
    }

    override fun query(uri: Uri, projection: Array<String>?, selection: String?, args: Array<String>?, sort: String?) = null

    override fun getType(uri: Uri): String? = null

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, selection: String?, args: Array<String>?) = 0

    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<String>?) = 0
}
