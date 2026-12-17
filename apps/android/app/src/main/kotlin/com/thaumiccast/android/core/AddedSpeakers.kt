package com.thaumiccast.android.core

import android.content.Context
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/** Why a speaker could not be added by its address. */
enum class AddProblem {
    /** What was typed is not an address a Sonos speaker can have. */
    INVALID,

    /** Nothing answered there. */
    UNREACHABLE,

    /** Something answered, and it is not a Sonos speaker. */
    NOT_SONOS,

    /** The app may not reach the LAN ([LocalNetwork]). */
    NOT_ALLOWED,

    /** The phone is not using Wi-Fi: nothing answered without it, or core found none to run on. */
    NO_WIFI,

    /** Anything else. */
    OTHER,
    ;

    companion object {
        /**
         * The problem for core's error [code] (`ErrorCode` in thaumic-core, or the native library's),
         * given what is wrong with the [connection], if anything.
         */
        fun of(code: String?, connection: ConnectionProblem?): AddProblem = when (code) {
            "invalid_ip" -> INVALID
            "ip_unreachable" -> if (connection == ConnectionProblem.NO_WIFI) NO_WIFI else UNREACHABLE
            "not_sonos_device" -> NOT_SONOS
            "core_not_running" -> NO_WIFI
            else -> OTHER
        }
    }
}

/**
 * The last try at adding a speaker.
 *
 * @property typed the address, as typed.
 * @property running no answer yet.
 * @property problem why it was not added; null while [running], and once it is added.
 */
data class AddTry(val typed: String, val running: Boolean = true, val problem: AddProblem? = null) {
    /** The speaker is on the list. */
    val added: Boolean get() = !running && problem == null
}

/**
 * The speakers added by IP address, for a Wi-Fi where core's search does not find them. Core keeps
 * the list and asks each address at every search.
 *
 * Its calls block, so they run off the main thread, and not on the core-control thread, which a
 * speaker that never answers would hold up. A try outlives the screen that began it, as the call
 * cannot be stopped: whichever screen shows next finds its answer. Thread-safe.
 */
object AddedSpeakers {
    /** Keeps "Knocking politely…" on screen long enough not to flash, as the desktop app does. */
    private const val MIN_TRY_MS = 400L

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val mutableList = MutableStateFlow(emptyList<String>())
    private val mutableTry = MutableStateFlow<AddTry?>(null)

    /** The addresses, in the order added. */
    val list: StateFlow<List<String>> = mutableList

    /** The last try since the list was opened, if any. */
    val lastTry: StateFlow<AddTry?> = mutableTry

    /** Reads the list core keeps, and forgets a try that has its answer. */
    fun open(context: Context) {
        mutableTry.value?.let { if (!it.running) mutableTry.compareAndSet(it, null) }
        change(context, "read") { }
    }

    /** Adds the speaker at the address [typed], if one answers there. Ignored while a try runs. */
    fun add(context: Context, typed: String) {
        val before = mutableTry.value
        if (before?.running == true || !mutableTry.compareAndSet(before, AddTry(typed))) return
        scope.launch {
            val shown = launch { delay(MIN_TRY_MS) }
            val problem = if (LocalNetwork.allowed(context)) tryAt(context, typed) else AddProblem.NOT_ALLOWED
            shown.join()
            mutableTry.value = AddTry(typed, running = false, problem)
        }
    }

    /** Takes the speaker at [ip] off the list. */
    fun remove(context: Context, ip: String) =
        change(context, "removed") { dir -> NativeCore.nativeRemoveSpeaker(ip, dir) }

    private fun tryAt(context: Context, typed: String): AddProblem? = try {
        Log.i(TAG, "speakers: knocking")
        NativeCore.nativeAddSpeaker(typed, dirOf(context))
        Log.i(TAG, "speakers: added")
        change(context, "read") { }
        null
    } catch (e: Throwable) { // Core's code, a Rust panic as core stops meanwhile, or a missing library.
        Log.i(TAG, "speakers: not added: ${e.message}")
        AddProblem.of(e.message, Connection.problem.value)
    }

    /** Makes [change] to the list and reads it, one at a time, so an older list never shows last. */
    private fun change(context: Context, done: String, change: (String) -> Unit) {
        val dir = dirOf(context)
        scope.launch {
            synchronized(mutableList) {
                try {
                    change(dir)
                    mutableList.value = NativeCore.nativeSpeakers(dir).lines().filter(String::isNotEmpty)
                } catch (e: Throwable) {
                    Log.w(TAG, "speakers: not $done: ${e.message}")
                }
            }
        }
    }

    private fun dirOf(context: Context): String = context.filesDir.absolutePath
}
