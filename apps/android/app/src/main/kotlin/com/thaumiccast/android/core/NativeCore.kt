package com.thaumiccast.android.core

/**
 * The embedded Thaumic core (`libthaumic_android.so`, built from `apps/android/native`).
 *
 * Only [CoreHost] calls these. A Rust panic in any of them arrives as a `RuntimeException`, and its
 * message and location go to logcat under the tag `thaumic`.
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
}
