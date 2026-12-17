package com.thaumiccast.android.core

/**
 * The embedded Thaumic core (`libthaumic_android.so`, built from `apps/android/native`).
 *
 * Only [CoreHost] and [AddedSpeakers] call these. A Rust panic in any of them arrives as a
 * `RuntimeException`, and its message and location go to logcat under the tag `thaumic`.
 */
internal object NativeCore {
    init {
        System.loadLibrary("thaumic_android")
    }

    /**
     * Starts core, stopping a running one first, and returns the port it serves on (49400-49410).
     * [token] locks `/ws` and the stream routes to this app; [dataDir] is the app's files
     * directory. Blocks for up to a few seconds: never call it on the main thread.
     *
     * @throws IllegalStateException if core cannot start (no address, no free port).
     */
    @JvmStatic external fun nativeStart(token: String, dataDir: String): Int

    /** Ends every cast and stops core. Idempotent. Blocks: never call it on the main thread. */
    @JvmStatic external fun nativeStop()

    /** Has a running core check the phone's address and read the rooms now. Does nothing without one. */
    @JvmStatic external fun nativeRefresh()

    /** Sets a running core's speaker head start, from each speaker's next connection. */
    @JvmStatic external fun nativeSetHeadStart(ms: Int)

    /**
     * Keeps the speaker at the address [typed] once a Sonos speaker answers there. Needs a running
     * core. Blocks until the speaker answers or the request times out.
     *
     * @throws IllegalArgumentException if it was not added, with core's code for why as its message.
     */
    @JvmStatic external fun nativeAddSpeaker(typed: String, dataDir: String)

    /** Forgets the speaker kept at [ip]. Writes a file: not for the main thread. */
    @JvmStatic external fun nativeRemoveSpeaker(ip: String, dataDir: String)

    /** The addresses kept, one to a line. Reads a file: not for the main thread. */
    @JvmStatic external fun nativeSpeakers(dataDir: String): String
}
