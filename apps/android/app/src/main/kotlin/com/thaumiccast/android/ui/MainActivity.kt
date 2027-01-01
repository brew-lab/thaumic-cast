package com.thaumiccast.android.ui

import android.app.PendingIntent
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.os.MessageQueue
import android.provider.Settings as SystemSettings
import android.view.MotionEvent
import androidx.activity.BackEventCompat
import androidx.activity.ComponentActivity
import androidx.activity.compose.PredictiveBackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalLocale
import androidx.core.view.WindowCompat
import com.thaumiccast.android.cast.CaptureService
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.CastTileService
import com.thaumiccast.android.cast.CastVolume
import com.thaumiccast.android.cast.ConsentActivity
import com.thaumiccast.android.cast.PhoneMute
import com.thaumiccast.android.cast.RoomLeftNotice
import com.thaumiccast.android.cast.StartLevels
import com.thaumiccast.android.core.AddedSpeakers
import com.thaumiccast.android.core.Connection
import com.thaumiccast.android.core.ConnectionProblem
import com.thaumiccast.android.core.CoreHost
import com.thaumiccast.android.core.InSight
import com.thaumiccast.android.core.LocalNetwork
import com.thaumiccast.android.core.Microphone
import com.thaumiccast.android.motion.MotionTrace
import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.RemovedSet
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.RoomChoice
import com.thaumiccast.android.rooms.RoomSetStore
import com.thaumiccast.android.rooms.Rooms
import com.thaumiccast.android.rooms.SetView
import com.thaumiccast.android.rooms.choiceOnOpen
import com.thaumiccast.android.rooms.choiceOnceFound
import com.thaumiccast.android.rooms.chosenOf
import com.thaumiccast.android.rooms.refOf
import com.thaumiccast.android.settings.Asks
import com.thaumiccast.android.settings.Refusable
import com.thaumiccast.android.settings.Settings
import com.thaumiccast.android.R
import com.thaumiccast.android.Words
import com.thaumiccast.android.words
import com.thaumiccast.android.ui.theme.DsMotion
import com.thaumiccast.android.ui.theme.DsTheme
import com.thaumiccast.android.ui.theme.PROGRESS_THRESHOLD
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.job
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume
import kotlin.math.roundToInt

/**
 * The app's main screen ([CastScreen]), and the settings ([SettingsScreen]) in its place once
 * opened, a short slide from the end edge that fades through, and back on Android's back, which
 * the back gesture scrubs ([ScreenSwap]). On
 * the main one, choose rooms, then cast the phone's audio to them; during the cast, change each
 * room's level and the cast's, add rooms, remove them (with Undo), or stop.
 *
 * While it shows, it holds the embedded core ([CoreHost]), so rooms are found before a cast.
 * That needs the Local network permission, and a cast needs the microphone's, under which
 * Android files hearing other apps. Neither is asked for until a press that follows the words
 * saying why: the banner's Allow, and Cast, which reads "Allow and cast" until the microphone is
 * granted. A refusal for good is learnt only from a request's answer, and kept ([Asks]); a press
 * still asks first, so a permission reset to "Ask every time" is asked for at once. Where each
 * stands is checked again on every resume, as the capture consent and App info only pause it.
 *
 * On a first launch the first-run tour ([Onboarding]) shows in its place until it is finished or
 * skipped, saying why before each request as the screen does, and again from Settings' Show
 * again. Someone who used the app before the tour existed is not toured. Once the first cast
 * plays, the screen offers the Quick Settings tile, for that cast only ([offersTile]).
 */
class MainActivity : ComponentActivity() {
    private var network by mutableStateOf(Permit.UNASKED)
    private var microphone by mutableStateOf(Permit.UNASKED)
    private var onboarding by mutableStateOf(false)

    // The tour shown again from Settings, whose Back on the first step ends it. Kept across
    // recreation only, so one left unfinished does not come back on the next launch.
    private var replaying by mutableStateOf(false)
    private var tileOffer by mutableStateOf(false)

    // Whether the microphone's answer starts the cast: from Cast, not from the tour.
    private var castAfterSound = false

    // Refused since the screen opened. Kept across recreation, not launches: Android asks again,
    // so a new launch says why first, as before the first request.
    private var networkRefused = false
    private var microphoneRefused = false
    private var settingsOpen by mutableStateOf(false)

    // The start levels set by hand, for the picker and the add list.
    private val starts = StartLevels.next

    private val version: String by lazy {
        MotionTrace.section("getPackageInfo") { packageManager.getPackageInfo(packageName, 0).versionName.orEmpty() }
    }
    private val askForNetwork = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        val permission = LocalNetwork.permission ?: return@registerForActivityResult
        val wasForGood = Asks.refusedForGood(this, Refusable.LOCAL_NETWORK)
        val answer = answered(Refusable.LOCAL_NETWORK, permission, granted)
        networkRefused = answer != Permit.ALLOWED
        checkAsks()
        if (opensAppInfo(answer, wasForGood)) openAppInfo()
    }

    // The microphone, behind Cast (once granted, the cast) and the tour (whose answer starts none).
    private val askForSound = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) { answers ->
        if (soundAnswered(answers) == Permit.ALLOWED && castAfterSound) startActivity(ConsentActivity.intent(this))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        warmText(applicationContext)
        // Under transparent system bars on every version, not only from Android 15 (target 35),
        // where it is forced; the bars' icons keep the theme's tone (ds_light_bars), and Page
        // keeps the content clear of them.
        WindowCompat.enableEdgeToEdge(window)
        // enableEdgeToEdge turns contrast enforcement off for both bars. Back it on for the
        // navigation bar, as ComponentActivity.enableEdgeToEdge did: 3-button navigation then
        // gets a scrim, as the page can scroll under it; gesture navigation gets none. The
        // status bar stays clear, as Page keeps content below it and only ground shows there.
        window.isNavigationBarContrastEnforced = true
        networkRefused = savedInstanceState?.getBoolean(NETWORK_REFUSED) ?: false
        microphoneRefused = savedInstanceState?.getBoolean(MICROPHONE_REFUSED) ?: false
        settingsOpen = savedInstanceState?.getBoolean(SETTINGS_OPEN) ?: false
        castAfterSound = savedInstanceState?.getBoolean(CAST_AFTER_SOUND) ?: false
        replaying = savedInstanceState?.getBoolean(REPLAYING) ?: false
        onboarding = savedInstanceState?.getBoolean(ONBOARDING) ?: !tourDone()
        tileOffer = savedInstanceState?.getBoolean(TILE_OFFER)
            ?: offersTile(Build.VERSION.SDK_INT, { Asks.tileOfferDone(this) }, { Asks.tileAdded(this) })
        if (savedInstanceState == null) MotionTrace.section("chooseOnOpen") { chooseOnOpen() }
        setContent {
            DsTheme {
                val rooms by Rooms.list.collectAsState()
                val problemNow by Connection.problem.collectAsState()
                // Late to show, never to go: moving between networks, or coming back to the app,
                // leaves a problem that the next answer clears.
                val problem by produceState<ConnectionProblem?>(null, problemNow) {
                    if (problemNow != null) delay(PROBLEM_DELAY_MS)
                    value = problemNow
                }
                val cast by CastState.flow.collectAsState()
                val levels by CastVolume.flow.collectAsState()
                val settings by remember { Settings.flow(this) }.collectAsState()
                val roomSets by remember { RoomSetStore.flow(this) }.collectAsState()
                var chosen by rememberSaveable { mutableStateOf(RoomChoice.get(this).map { it.id }) }
                // Opened on no room found yet (no Last cast, or its rooms gone for good): once
                // the rooms found have settled, the first free one (P-picker, choiceOnceFound).
                // Settled, as play states come a moment after the rooms, and a new room restarts
                // the wait; a room chosen meanwhile, or a cast, is left alone.
                var seeded by rememberSaveable { mutableStateOf(false) }
                val roomIds = remember(rooms) { rooms.map { it.id } }
                LaunchedEffect(seeded, roomIds) {
                    if (seeded || roomIds.isEmpty()) return@LaunchedEffect
                    delay(SEED_SETTLE_MS)
                    seeded = true
                    if (cast.live) return@LaunchedEffect
                    val ids = choiceOnceFound(chosen, rooms) ?: return@LaunchedEffect
                    RoomChoice.set(this@MainActivity, ids.mapNotNull { id -> rooms.firstOrNull { it.id == id }?.let(::chosenOf) })
                    chosen = ids
                }
                // The saved set removed in Settings, while its Toast offers Undo; leaving ends it.
                var removedSet by remember { mutableStateOf<RemovedSet?>(null) }
                LaunchedEffect(settingsOpen) { if (!settingsOpen) removedSet = null }
                var noReplyDismissed by remember { mutableStateOf(false) }
                var expanded by rememberSaveable { mutableStateOf(false) }
                var addOpen by rememberSaveable { mutableStateOf(false) }
                var toAdd by rememberSaveable { mutableStateOf(emptyList<String>()) }
                // "No reply" put away stays away until it clears; if it comes back, it is said again.
                LaunchedEffect(problem) { if (problem != ConnectionProblem.NOT_RESPONDING) noReplyDismissed = false }
                // A new cast starts with the fold shut and no add list; once it ends, the picker
                // shows the rooms it played in (or chosen since), as the tile casts to them.
                LaunchedEffect(cast.live) {
                    expanded = false
                    addOpen = false
                    toAdd = emptyList()
                    if (!cast.live) chosen = RoomChoice.get(this@MainActivity).map { it.id }
                    // The tile's offer is made for the one cast it shows in.
                    if (!cast.live && tileOffer && Asks.tileOfferDone(this@MainActivity)) tileOffer = false
                }
                val addable = rooms.filter { !cast.has(it.id) }
                // Nothing left to add: "Add a room" goes, and an open add list shuts.
                LaunchedEffect(addable.isEmpty()) { if (addable.isEmpty()) addOpen = false }
                val add = addable.takeIf { cast.live && it.isNotEmpty() }?.let { list ->
                    val picked = toAdd.filter { id -> list.any { it.id == id } }
                    AddRooms(addOpen, list, picked, barLine(picked, rooms, words(), LocalLocale.current.platformLocale))
                }
                // One object for the screen's life: it reads the state above when called, so
                // nothing under it recomposes for a new one.
                val actions = remember {
                    object : CastActions {
                        override fun toggle(room: Room) {
                            val now = RoomChoice.get(this@MainActivity)
                            choose(if (now.any { it.id == room.id }) now.filter { it.id != room.id } else now + chosenOf(room))
                        }

                        override fun chooseSet(set: SetView) = choose(set.present.map(::chosenOf))

                        /** Chooses [next] for the next cast, which the tile casts to too. */
                        private fun choose(next: List<ChosenRoom>) {
                            RoomChoice.set(this@MainActivity, next)
                            chosen = next.map { it.id }
                            // The Toast saying why the last cast ended goes on the next action (M-toast).
                            if (cast.problem?.let(::endsInToast) == true) CastState.dismissEnded()
                        }

                        override fun saveSet(name: String): Boolean {
                            val present = chosen.mapNotNull { id -> rooms.firstOrNull { it.id == id }?.let(::refOf) }
                            return RoomSetStore.save(this@MainActivity, name, present) != null
                        }

                        override fun chooseLowDelay(on: Boolean) {
                            Settings.update(this@MainActivity) { it.copy(lowDelayChosen = on) }
                        }

                        override fun cast() {
                            // Only the chosen rooms found on this Wi-Fi are cast to; Cast is disabled without one.
                            val present = RoomChoice.get(this@MainActivity).filter { c -> rooms.any { it.id == c.id } }
                            if (present.isEmpty()) return
                            RoomChoice.set(this@MainActivity, present)
                            // A cast called off is said until the next Cast.
                            if (cast.problem == CastProblem.CALLED_OFF) CastState.dismissEnded()
                            this@MainActivity.cast()
                        }

                        override fun stop() {
                            // The screen hears the cast has ended in this tap's snapshot, so the
                            // change starts on the next frame; the service then lets the capture go.
                            CastState.stopped()
                            chosen = RoomChoice.get(this@MainActivity).map { it.id }
                            startService(CaptureService.stopIntent(this@MainActivity, "app"))
                        }

                        override fun undo(removed: CastNote.Removed) {
                            val levels = removed.level?.let { mapOf(removed.room.id to it) }.orEmpty()
                            startService(CaptureService.addIntent(this@MainActivity, listOf(removed.room), "app's Undo", levels))
                        }

                        override fun allowNetwork() = this@MainActivity.allowNetwork()

                        override fun openAppInfo() = this@MainActivity.openAppInfo()

                        override fun openSettings() {
                            settingsOpen = true
                        }

                        override fun addTile() = this@MainActivity.addTile()

                        override fun dismissTileOffer() = endTileOffer()

                        override fun tileOfferSeen() = Asks.keepTileOfferDone(this@MainActivity)

                        override fun dismiss() = CastState.dismissRemoved()

                        override fun dismissNote(note: CastNote) = CastState.dismissNote(note)

                        override fun dismissEnded() = CastState.dismissEnded()

                        override fun dismissNoReply() {
                            noReplyDismissed = true
                        }

                        override fun volume(ip: String?, volume: Int): Boolean {
                            CastState.dismissRemoved()
                            return CastVolume.set(volume, from(ip), ip)
                        }

                        override fun mute(ip: String?, muted: Boolean) {
                            CastState.dismissRemoved()
                            CastVolume.setMuted(muted, from(ip), ip)
                        }

                        override fun remove(room: ChosenRoom) {
                            startService(CaptureService.removeIntent(this@MainActivity, room, "app"))
                        }

                        override fun fold(open: Boolean) {
                            CastState.dismissRemoved()
                            expanded = open
                        }

                        override fun openAdd(open: Boolean) {
                            CastState.dismissRemoved()
                            addOpen = open
                            toAdd = emptyList()
                            // As it opens, not as it shuts: the list slides away as it was.
                            if (open) starts.clear()
                        }

                        override fun toggleAdd(room: Room) {
                            CastState.dismissRemoved()
                            toAdd = if (room.id in toAdd) toAdd - room.id else toAdd + room.id
                        }

                        override fun addChosen() {
                            val picked = toAdd.mapNotNull { id -> rooms.firstOrNull { it.id == id }?.let(::chosenOf) }
                            addOpen = false
                            toAdd = emptyList()
                            if (picked.isEmpty()) return
                            // The new rows show in the fold, as the extension opens it on Add.
                            expanded = true
                            startService(CaptureService.addIntent(this@MainActivity, picked, "app", starts.levelsFor(picked.map { it.id })))
                        }

                        /** The app's control at [ip], for the log: the cast's line, or a room's. */
                        private fun from(ip: String?): String = if (ip == null) "the app" else "the app's room line"
                    }
                }
                // 0 shows the main screen, 1 Settings; between, the swap (ScreenSwap), on one
                // SPRING_SPATIAL progress that a back gesture scrubs.
                val swap = remember { Animatable(if (settingsOpen) 1f else 0f, PROGRESS_THRESHOLD) }
                val scope = rememberCoroutineScope()
                // A back gesture let go: it closes Settings answering no tap (MotionTrace), and hands
                // the finger's speed to the spring.
                val handoff = remember { floatArrayOf(0f) }
                val backed = remember { booleanArrayOf(false) }
                LaunchedEffect(settingsOpen) {
                    val to = if (settingsOpen) 1f else 0f
                    if (settingsOpen) AddedSpeakers.open(applicationContext)
                    // Debug and benchmark builds time it (MotionTrace), unless it is already at
                    // rest (the app starting); after a back gesture let go, it ends that too.
                    val anchor = if (backed[0]) null else "tap"
                    val velocity = if (backed[0]) handoff[0] else swap.velocity
                    backed[0] = false
                    if (MotionTrace.ENABLED) {
                        val trace = if (settingsOpen) "settings-open" else "settings-close"
                        val id = if (swap.value == to) 0 else MotionTrace.begin(trace, "from${(swap.value * 100).roundToInt()}", anchor)
                        val open = settingsOpen
                        coroutineContext.job.invokeOnCompletion {
                            if (id != 0) MotionTrace.end(trace, if (it == null) "done" else "cut", id)
                            if (!open) MotionTrace.end("settings-back", "commit")
                        }
                    }
                    swap.settleTo(to, DsMotion.SPRING_SPATIAL, velocity)
                }
                // Android 14's predictive back: the swap follows the finger, with the main screen
                // behind; letting go hands its speed to the close, giving up returns swiftly. The
                // back button sends no progress, so it closes as a tap on Back would.
                PredictiveBackHandler(enabled = settingsOpen) { gesture ->
                    val traced = MotionTrace.begin("settings-back")
                    var first = true
                    // Three-button navigation's Back comes with no edge, or before Android 16 with
                    // no events at all: debug and benchmark builds log it apart from a swipe.
                    var swipe = false
                    val kind = { if (swipe) "swipe" else "button" }
                    val scrub = BackScrub(swap)
                    try {
                        gesture.collect {
                            if (first) MotionTrace.mark("settings-back", "first")
                            first = false
                            if (it.swipeEdge != BackEventCompat.EDGE_NONE) swipe = true
                            scrub.follow(it)
                        }
                        MotionTrace.release("settings-back", "commit", kind())
                        val velocity = scrub.released()
                        backed[0] = velocity != null
                        handoff[0] = velocity ?: 0f
                        settingsOpen = false
                    } catch (e: CancellationException) {
                        MotionTrace.release("settings-back", "cancel", kind())
                        // Unless Settings was closed meanwhile (a new intent), which takes the swap home.
                        scrub.giveUp(scope, returns = { settingsOpen }) { MotionTrace.end("settings-back", "cancel", traced) }
                        throw e
                    }
                }
                // Settings is composed once the first frame is up and the main thread is idle, so
                // opening it builds nothing and launch's frames are not slowed; after that both
                // screens stay composed.
                var settingsComposed by remember { mutableStateOf(settingsOpen) }
                LaunchedEffect(Unit) {
                    withFrameNanos { }
                    awaitIdle()
                    settingsComposed = true
                }
                // Apart from the rest of the cast, whose changes would recompose Settings while it is hidden.
                val castHeadStartMs by remember { derivedStateOf { cast.headStartMs } }
                val settled by remember { derivedStateOf { swap.value == if (settingsOpen) 1f else 0f } }
                // The screen the swap last came to rest on (true: Settings). It stays on screen
                // through a back gesture given up, so nothing on it is said twice.
                var restsOn by remember { mutableStateOf(settingsOpen) }
                // Focus goes to Settings' title on arrival, and back to the Settings button after.
                val settingsFocus = remember { FocusRequester() }
                val titleFocus = remember { FocusRequester() }
                LaunchedEffect(settled) {
                    if (!settled || restsOn == settingsOpen) return@LaunchedEffect
                    restsOn = settingsOpen
                    runCatching { (if (settingsOpen) titleFocus else settingsFocus).requestFocus() }
                }
                // The tour ended: focus goes to the main screen as it comes back, as from Settings.
                var arrives by remember { mutableStateOf(false) }
                val tour = remember {
                    object : OnboardingActions {
                        override fun allowNetwork() = this@MainActivity.allowNetwork()

                        override fun allowSound() {
                            castAfterSound = false
                            askForSound.launch(arrayOf(Microphone.permission))
                        }

                        override fun finish() {
                            Asks.keepDone(this@MainActivity, true)
                            onboarding = false
                            replaying = false
                            arrives = true
                        }
                    }
                }
                if (onboarding) {
                    Onboarding(network, microphone, replaying, tour)
                } else {
                    LaunchedEffect(arrives) {
                        if (!arrives) return@LaunchedEffect
                        arrives = false
                        runCatching { settingsFocus.requestFocus() }
                    }
                    ScreenSwap(
                        progress = { swap.value },
                        open = settingsOpen,
                        arrived = restsOn == settingsOpen,
                        // Debug and benchmark builds trace each screen's composition from here
                        // (MotionTrace): not its own scopes recomposing, nor its measure or draw.
                        main = {
                                MotionTrace.beginSection("CastScreen")
                                CastScreen(
                                    rooms = rooms,
                                    chosen = chosen,
                                    cast = cast,
                                    levels = levels,
                                    network = network,
                                    microphone = microphone,
                                    problem = problem,
                                    noReplyDismissed = noReplyDismissed,
                                    limit = settings.limit,
                                    expanded = expanded,
                                    add = add,
                                    actions = actions,
                                    arrival = settingsFocus,
                                    roomSets = roomSets,
                                    tileOffer = tileOffer,
                                    starts = starts,
                                    lowDelay = settings.nextLowDelay,
                                )
                                MotionTrace.endSection()
                        },
                        settings = if (!settingsComposed) null else {
                            {
                                MotionTrace.beginSection("SettingsScreen")
                                val added by AddedSpeakers.list.collectAsState()
                                val lastTry by AddedSpeakers.lastTry.collectAsState()
                                SettingsScreen(
                                    settings,
                                    version,
                                    added,
                                    lastTry,
                                    onChange = { Settings.update(this@MainActivity, it) },
                                    onAdd = { AddedSpeakers.add(applicationContext, it) },
                                    onRemove = { AddedSpeakers.remove(applicationContext, it) },
                                    arrival = titleFocus,
                                    sets = SettingsSets(
                                        roomSets.saved,
                                        removedSet,
                                        onRename = { id, name -> RoomSetStore.rename(this@MainActivity, id, name) },
                                        onRemove = { removedSet = RoomSetStore.remove(this@MainActivity, it.id) },
                                        onUndo = {
                                            removedSet?.let { RoomSetStore.restore(this@MainActivity, it) }
                                            removedSet = null
                                        },
                                        onDismiss = { removedSet = null },
                                    ),
                                    onIntroduction = {
                                        settingsOpen = false
                                        replaying = true
                                        onboarding = true
                                    },
                                    castHeadStartMs = castHeadStartMs,
                                )
                                MotionTrace.endSection()
                            }
                        },
                    )
                }
            }
        }
        MotionTrace.install(this)
    }

    /** Debug and benchmark builds note each touch, to time what it starts from its input (MotionTrace). */
    override fun dispatchTouchEvent(ev: MotionEvent): Boolean {
        if (MotionTrace.ENABLED) MotionTrace.touch(ev)
        return super.dispatchTouchEvent(ev)
    }

    /** The tile, the notification and the media controls open the rooms or the cast, not the settings. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (intent.action != Intent.ACTION_MAIN) settingsOpen = false
    }

    override fun onStart() {
        super.onStart()
        InSight.started()
        RoomLeftNotice.clear(this)
        // What a cast that ended with the process, as in a crash, could not undo.
        if (!CastState.flow.value.live) PhoneMute.of(this).putBack()
    }

    override fun onResume() {
        super.onResume()
        checkAsks()
    }

    override fun onStop() {
        InSight.stopped()
        CoreHost.screenHidden()
        super.onStop()
    }

    override fun onDestroy() {
        // Closed for good, not made again: the choice is put away, and the levels set by hand with
        // it (P-start), or the tile would start a room at one that no screen shows any more.
        if (isFinishing) starts.clear()
        super.onDestroy()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putBoolean(NETWORK_REFUSED, networkRefused)
        outState.putBoolean(MICROPHONE_REFUSED, microphoneRefused)
        outState.putBoolean(SETTINGS_OPEN, settingsOpen)
        outState.putBoolean(CAST_AFTER_SOUND, castAfterSound)
        outState.putBoolean(ONBOARDING, onboarding)
        outState.putBoolean(REPLAYING, replaying)
        outState.putBoolean(TILE_OFFER, tileOffer)
    }

    /**
     * Whether the first-run tour is over. The first launch that asks decides it, and keeps it:
     * done for someone who has cast or chosen a room before, who used the app before the tour
     * existed, else not done, as for a new install. It is read before any room is chosen, by
     * this launch or by discovery, so only an earlier choice counts.
     */
    private fun tourDone(): Boolean = Asks.done(this)
        ?: (RoomSetStore.flow(this).value.lastCast.isNotEmpty() || RoomChoice.get(this).isNotEmpty()).also { Asks.keepDone(this, it) }

    /**
     * The rooms chosen as the screen opens (P-picker, [choiceOnOpen]): Last cast's, which the
     * tile then casts to too, as it casts to what the screen shows. During a cast the choice is
     * the cast's own, which the screen shows again once it ends, so it is left alone.
     */
    private fun chooseOnOpen() {
        if (CastState.flow.value.live) return
        val sets = RoomSetStore.flow(this).value
        val rooms = Rooms.list.value
        val ids = choiceOnOpen(sets, rooms)
        RoomChoice.set(this, ids.mapNotNull { id -> rooms.firstOrNull { it.id == id }?.let(::chosenOf) ?: sets.lastCast.firstOrNull { it.id == id } })
    }

    /**
     * Where each permission stands now ([permitOf]), and core held once Local network is
     * granted. One found granted is no longer refused, for good or otherwise, so if it is
     * revoked later the screen says why before asking again; the refusal kept for good is
     * cleared once only, as a permission found granted is not read from [Asks] again.
     */
    private fun checkAsks() {
        val networkGranted = LocalNetwork.allowed(this)
        val microphoneGranted = Microphone.allowed(this)
        if (networkGranted && network != Permit.ALLOWED) {
            networkRefused = false
            Asks.keepRefusedForGood(this, Refusable.LOCAL_NETWORK, false)
        }
        if (microphoneGranted && microphone != Permit.ALLOWED) {
            microphoneRefused = false
            Asks.keepRefusedForGood(this, Refusable.MICROPHONE, false)
        }
        network = permitOf(networkGranted, networkRefused, !networkGranted && Asks.refusedForGood(this, Refusable.LOCAL_NETWORK))
        microphone = permitOf(microphoneGranted, microphoneRefused, !microphoneGranted && Asks.refusedForGood(this, Refusable.MICROPHONE))
        if (networkGranted) MotionTrace.section("holdCore") { CoreHost.screenShown(this) }
    }

    /**
     * What a request for the microphone came back as ([answers]), or null when it was cut short
     * and nothing was learnt from it; Android refusing without asking opens App info, where it
     * can be allowed.
     */
    private fun soundAnswered(answers: Map<String, Boolean>): Permit? {
        if (answers.isEmpty()) return null
        val wasForGood = Asks.refusedForGood(this, Refusable.MICROPHONE)
        val answer = answered(Refusable.MICROPHONE, Microphone.permission, Microphone.allowed(this))
        microphoneRefused = answer != Permit.ALLOWED
        checkAsks()
        if (opensAppInfo(answer, wasForGood)) openAppInfo()
        return answer
    }

    /** What a request for [permission] ([name]) came back as, keeping whether it is refused for good. */
    private fun answered(permission: Refusable, name: String, granted: Boolean): Permit {
        val answer = outcomeOf(granted, shouldShowRequestPermissionRationale(name))
        Asks.keepRefusedForGood(this, permission, answer == Permit.REFUSED_FOR_GOOD)
        return answer
    }

    /**
     * Casts to the chosen rooms ([ConsentActivity]), asking for the microphone first while it is
     * missing. Notifications are never asked for: the cast's own is a media session's, which
     * Android shows without them.
     */
    private fun cast() {
        if (microphone == Permit.ALLOWED) {
            startActivity(ConsentActivity.intent(this))
            return
        }
        castAfterSound = true
        askForSound.launch(arrayOf(Microphone.permission))
    }

    /**
     * Asks Android to add the Quick Settings tile, which ends the offer whatever the answer, as
     * Android stops asking after a few refusals; a tile added notes itself.
     */
    private fun addTile() {
        endTileOffer()
        if (Build.VERSION.SDK_INT < 33) return
        getSystemService(StatusBarManager::class.java).requestAddTileService(
            ComponentName(this, CastTileService::class.java),
            Words(resources).tileLabel,
            Icon.createWithResource(this, R.drawable.ic_mark),
            mainExecutor,
        ) { }
    }

    /** Ends the tile's offer for good, answered or put away. */
    private fun endTileOffer() {
        Asks.keepTileOfferDone(this)
        tileOffer = false
    }

    /**
     * Asks for the Local network permission. Refused for good, the banner reads Open App info,
     * but it still asks first, and opens App info only if Android refuses without asking.
     */
    private fun allowNetwork() {
        LocalNetwork.permission?.let(askForNetwork::launch)
    }

    /** Opens the app's page in Android's settings, where a permission refused for good is granted. */
    private fun openAppInfo() {
        startActivity(Intent(SystemSettings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
    }

    private companion object {
        /** How long a connection problem has to last before the screen says so. */
        const val PROBLEM_DELAY_MS = 1_500L

        /** How long the rooms found must hold still before the choice falls back to a free one. */
        const val SEED_SETTLE_MS = 1_500L
        const val NETWORK_REFUSED = "networkRefused"
        const val MICROPHONE_REFUSED = "microphoneRefused"
        const val SETTINGS_OPEN = "settingsOpen"
        const val CAST_AFTER_SOUND = "castAfterSound"
        const val ONBOARDING = "onboarding"
        const val REPLAYING = "replaying"
        const val TILE_OFFER = "tileOffer"
    }
}

/**
 * How long after the consent given debug and benchmark builds still time a cast's start from
 * it (MotionTrace): the start includes the rooms' own start, so it can take seconds.
 */
internal const val CONSENT_ANCHOR_MS = 60_000L

/** Waits until the main thread's queue next runs dry, so work after it lands between frames. */
private suspend fun awaitIdle() = suspendCancellableCoroutine { done ->
    val queue = Looper.myQueue()
    val idle = MessageQueue.IdleHandler {
        done.resume(Unit)
        false
    }
    queue.addIdleHandler(idle)
    done.invokeOnCancellation { queue.removeIdleHandler(idle) }
}

/**
 * Opens the main screen, as tapping the cast's notification, its media card or the notice that
 * a room left does.
 */
internal fun openMainScreen(context: Context): PendingIntent =
    PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
