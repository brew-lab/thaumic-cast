package com.thaumiccast.android.core

import android.annotation.SuppressLint
import android.content.Context
import android.net.wifi.WifiManager
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.settings.Settings
import java.security.SecureRandom
import java.util.concurrent.Executors

/**
 * The process's one owner of the embedded core ([NativeCore]).
 *
 * Holders name why core is wanted: a Thaumic screen showing ([screenShown]) or a live cast
 * (the capture service). Core starts with the first holder and stops [GRACE_MS] after the last
 * one leaves, so a rotation or the hand-over from the screen to a cast never restarts it. Each
 * start makes one token, which everyone shares until the stop. A start that fails (Wi-Fi still
 * connecting, say) is tried again every [RETRY_MS] while something holds core.
 *
 * While core runs, a [ControlConnection] fills the room list, so rooms are known before any
 * cast, a multicast lock keeps discovery's replies coming, and a [NetworkWatch] has core look for
 * them as soon as the phone is on another Wi-Fi. Every start and stop runs in order on one thread.
 * Thread-safe.
 */
// It holds only the application's Context, which lives as long as the process.
@SuppressLint("StaticFieldLeak")
object CoreHost {
    /** How long core outlives its last holder. */
    const val GRACE_MS = 10_000L

    /** How long after a failed start core is tried again, while something still holds it. */
    private const val RETRY_MS = 5_000L

    /** The screens' name among core's holders. */
    private const val SCREEN = "screen"

    /** Runs every start and stop in order, off the main thread, for the life of the process. */
    private val exec = Executors.newSingleThreadExecutor { Thread(it, "core-control") }
    private val main = Handler(Looper.getMainLooper())
    private val lock = Any()

    // All under lock.
    private lateinit var app: Context
    private val holders = LinkedHashMap<String, Int>()
    private var wanted = false // A start is queued or done, and no stop since.
    private var generation = 0 // Bumped by every start and stop, so a stale start is undone.
    private var running: CoreAddress? = null
    private var control: ControlConnection? = null

    // Main thread only: whether the screens hold core, once at most.
    private var screensHold = false

    // Only on the core-control thread, where a stop always runs after its start.
    private var multicastLock: WifiManager.MulticastLock? = null
    private var networkWatch: NetworkWatch? = null

    private val stopLater = Runnable { stopIfUnheld() }
    private val retry = Runnable {
        synchronized(lock) { if (holders.isNotEmpty() && !wanted) begin("trying again for ${names()}") }
    }

    /**
     * Adds a hold for [holder] (a name for the log; the same name may hold more than once) and
     * starts core if it is not running or starting. Cancels a stop waiting out its grace period,
     * and has core look again, as Android may have kept it off the network meanwhile.
     */
    fun acquire(context: Context, holder: String) {
        RoomChoice.watch(context)
        synchronized(lock) {
            app = context.applicationContext
            val unheld = holders.isEmpty()
            holders[holder] = (holders[holder] ?: 0) + 1
            main.removeCallbacks(stopLater)
            if (!wanted) begin("starting for ${names()}") else if (unheld) refresh("held again by ${names()}")
        }
    }

    /**
     * Takes one hold of [holder] away; core stops [GRACE_MS] after the last. A holder with no
     * hold is ignored.
     */
    fun release(holder: String) {
        synchronized(lock) {
            val count = holders[holder] ?: return
            if (count > 1) holders[holder] = count - 1 else holders.remove(holder)
            if (holders.isEmpty() && wanted) main.postDelayed(stopLater, GRACE_MS)
        }
    }

    /**
     * Calls [ready] on the core-control thread, after any start queued before it, with the
     * running core, or null if it did not start (or has stopped since).
     */
    fun whenReady(ready: (CoreAddress?) -> Unit) {
        exec.execute { ready(synchronized(lock) { running }) }
    }

    /**
     * Holds core once while the app is in sight ([InSight]), so rooms are found before a cast,
     * if the app may reach the LAN; asked again once it may. [screenHidden] lets go. Main thread.
     */
    fun screenShown(context: Context) {
        if (screensHold || !InSight.shown || !LocalNetwork.allowed(context)) return
        screensHold = true
        acquire(context, SCREEN)
    }

    /** Lets go of the screens' hold once no activity of the app is in sight. Main thread. */
    fun screenHidden() {
        if (!screensHold || InSight.shown) return
        screensHold = false
        release(SCREEN)
    }

    /** Has a running core take a changed head start of [ms]; a start takes the setting itself. */
    fun headStart(ms: Int) = exec.execute { setHeadStart(ms) }

    /** Queues a start. Under lock, with [wanted] false. */
    private fun begin(message: String) {
        main.removeCallbacks(retry)
        wanted = true
        val gen = ++generation
        Log.i(TAG, "core: $message")
        exec.execute { start(gen) }
    }

    /** Starts core on the core-control thread; on failure, retries while something holds it. */
    private fun start(gen: Int) {
        val context = synchronized(lock) { if (gen == generation) app else return }
        // Before core starts looking for the rooms.
        holdNetwork(context)
        val token = newToken()
        val port = try {
            NativeCore.nativeStart(token, context.filesDir.absolutePath)
        } catch (e: Throwable) { // IllegalStateException, a Rust panic, or a missing library.
            Log.w(TAG, "core: did not start: ${e.javaClass.simpleName}: ${e.message}")
            synchronized(lock) {
                if (gen == generation) {
                    wanted = false
                    generation++
                    if (holders.isNotEmpty()) main.postDelayed(retry, RETRY_MS)
                }
            }
            releaseNetwork()
            stopNative()
            return
        }
        // Before anything can cast.
        setHeadStart(Settings.flow(context).value.headStartMs)
        synchronized(lock) {
            // Stopped while starting: the stop queued behind this start stops it.
            if (gen != generation) return
            val address = CoreAddress(port, token)
            running = address
            control = ControlConnection(address)
        }
        Log.i(TAG, "core: listening on port $port")
    }

    /** Stops core, unless a holder came back during the grace period. */
    private fun stopIfUnheld() {
        synchronized(lock) {
            if (holders.isNotEmpty() || !wanted) return
            wanted = false
            generation++
            running = null
            control?.close()
            control = null
            Connection.coreStopped()
            Log.i(TAG, "core: stopping, with no holder for ${GRACE_MS / 1000} s")
            // Queued under lock, so it runs before any start that follows it.
            exec.execute {
                releaseNetwork()
                stopNative()
            }
        }
    }

    /** Stops core on the core-control thread. */
    private fun stopNative() = native("stop cleanly", NativeCore::nativeStop)

    /** Has core hand each speaker [ms] of audio in advance, on the core-control thread. */
    private fun setHeadStart(ms: Int) = native("take the head start") { NativeCore.nativeSetHeadStart(ms) }

    /** Has core look for the rooms now, on the core-control thread. */
    private fun refresh(why: String) {
        Log.i(TAG, "core: looking again, $why")
        exec.execute { native("look again", NativeCore::nativeRefresh) }
    }

    /** Makes [call] on the core-control thread; a failure to [act] is only logged. */
    private fun native(act: String, call: () -> Unit) {
        try {
            call()
        } catch (e: Throwable) { // A Rust panic arrives as a RuntimeException.
            Log.w(TAG, "core: did not $act: ${e.javaClass.simpleName}: ${e.message}")
        }
    }

    /**
     * Takes what core needs of the network: multicast replies, which Wi-Fi drops without the
     * lock, and word of a change. On the core-control thread, as each is a call to the system;
     * once until [releaseNetwork].
     */
    private fun holdNetwork(context: Context) {
        multicastLock = context.getSystemService(WifiManager::class.java)
            .createMulticastLock("thaumic:discovery")
            .apply {
                setReferenceCounted(false)
                acquire()
            }
        networkWatch = NetworkWatch(context) { refresh("on another network") }
    }

    /** On the core-control thread. */
    private fun releaseNetwork() {
        multicastLock?.let { if (it.isHeld) it.release() }
        multicastLock = null
        networkWatch?.close()
        networkWatch = null
    }

    /** The holders, for the log. Under lock. */
    private fun names(): String =
        holders.entries.joinToString { (name, n) -> if (n > 1) "$name x$n" else name }

    /** A fresh 256-bit token, as hex. */
    private fun newToken(): String = ByteArray(32).also { SecureRandom().nextBytes(it) }.toHexString()
}
