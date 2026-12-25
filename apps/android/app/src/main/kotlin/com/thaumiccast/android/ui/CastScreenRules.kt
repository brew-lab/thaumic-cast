package com.thaumiccast.android.ui

import com.thaumiccast.android.cast.CastLevels
import com.thaumiccast.android.cast.CastNote
import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastProblem
import com.thaumiccast.android.cast.CastState
import com.thaumiccast.android.cast.LeftReason
import com.thaumiccast.android.core.ConnectionProblem

/** What the room picker shows (packages/ui RoomPicker `state`). */
enum class PickerState {
    /** The rooms, to choose from. */
    READY,

    /** No room has answered yet, and nothing says one will not: the searching EmptyState. */
    SEARCHING,

    /** The search ended and found no room: the empty EmptyState. */
    EMPTY,

    /** The speakers cannot be reached from here at all: the offline EmptyState. */
    OFFLINE,
}

/**
 * What the picker shows, as the extension's popup decides it. Without the Local network
 * permission, or off Wi-Fi, no room can be reached, so rooms found earlier are not offered (the
 * popup's `disconnected`). Core reports "no speaker can be reached" (or UPnP switched off) when a
 * search ends with nothing, so that and no rooms is the empty state; no rooms otherwise is a
 * search still under way.
 */
internal fun pickerState(networkAllowed: Boolean, problem: ConnectionProblem?, rooms: Int): PickerState = when {
    !networkAllowed || problem == ConnectionProblem.NO_WIFI -> PickerState.OFFLINE
    rooms > 0 -> PickerState.READY
    problem == ConnectionProblem.UNREACHABLE || problem == ConnectionProblem.UPNP_OFF -> PickerState.EMPTY
    else -> PickerState.SEARCHING
}

/**
 * Where a permission the screen needs stands ([permitOf]): what its notice says, and whether
 * pressing it asks Android or sends the user to App info. A request's answer is one of these
 * too ([outcomeOf]), never [UNASKED].
 */
enum class Permit {
    /** Granted, for good or only this time. */
    ALLOWED,

    /** Not granted, and not refused since this screen opened: the next press asks, after saying why. */
    UNASKED,

    /** Refused when last asked: Android will ask again. */
    REFUSED,

    /** Refused for good: Android answers a request without asking, so App info is the way back. */
    REFUSED_FOR_GOOD,
}

/**
 * Where a permission stands: [granted] now, else refused for good if Android last answered so
 * ([forGood], kept across launches), else [refused] if it was refused since the screen opened,
 * else still to ask. An "Only this time" grant that has lapsed was never refused, so it is to ask
 * again, with the words that come before asking.
 */
internal fun permitOf(granted: Boolean, refused: Boolean, forGood: Boolean): Permit = when {
    granted -> Permit.ALLOWED
    forGood -> Permit.REFUSED_FOR_GOOD
    refused -> Permit.REFUSED
    else -> Permit.UNASKED
}

/**
 * What a request's answer means: [granted], else refused, and refused for good when Android
 * would show no rationale after it ([rationaleAfter]), which is how it says it will not ask
 * again. Only an answer decides it, never what was kept before: a lapsed "Only this time" grant,
 * or a permission reset to "Ask every time" in App info, looks refused for good until it is asked.
 */
internal fun outcomeOf(granted: Boolean, rationaleAfter: Boolean): Permit = when {
    granted -> Permit.ALLOWED
    rationaleAfter -> Permit.REFUSED
    else -> Permit.REFUSED_FOR_GOOD
}

/**
 * Whether the answer to a press that asked again opens App info: only when Android refused
 * without asking, that is, refused for good when it was already refused for good ([wasForGood]).
 * A press always asks first, so a permission reset to "Ask every time" is asked for at once.
 */
internal fun opensAppInfo(answer: Permit, wasForGood: Boolean): Boolean = wasForGood && answer == Permit.REFUSED_FOR_GOOD

/**
 * The one Notice over the card (the popup's banner, P-notices): why the speakers cannot be used.
 *
 * @property tone info before Local network is asked for, as nothing has gone wrong yet; danger
 *   for what blocks every cast; warning for "no reply", which may pass.
 * @property dismissible only "no reply" has an X: a blocking danger notice has none (M-notice).
 */
enum class Banner(val tone: Tone, val dismissible: Boolean) {
    /** Local network not asked for yet: its Allow asks, with why before it. */
    LOCAL_NETWORK_ASK(Tone.INFO, false),

    /** Local network refused: its Allow asks again. */
    LOCAL_NETWORK(Tone.DANGER, false),

    /** Local network refused for good: its action still asks first, and opens App info if Android will not. */
    LOCAL_NETWORK_FOR_GOOD(Tone.DANGER, false),

    /** The phone is not on Wi-Fi. */
    NO_WIFI(Tone.DANGER, false),

    /** No speaker answers. */
    UNREACHABLE(Tone.DANGER, false),

    /** The speakers refuse control: Sonos UPnP is off. */
    UPNP_OFF(Tone.DANGER, false),

    /** The speakers answer, but nothing they send arrives (the popup's section notice). */
    NO_REPLY(Tone.WARNING, true),
}

/**
 * The banner for what stands between the app and the speakers, or null: the [network] permission
 * first, as nothing else can be known without it, then the connection [problem]. "No reply" stays
 * put away once [noReplyDismissed], as the popup keeps it for its session.
 */
internal fun bannerOf(network: Permit, problem: ConnectionProblem?, noReplyDismissed: Boolean): Banner? = when (network) {
    Permit.UNASKED -> Banner.LOCAL_NETWORK_ASK
    Permit.REFUSED -> Banner.LOCAL_NETWORK
    Permit.REFUSED_FOR_GOOD -> Banner.LOCAL_NETWORK_FOR_GOOD
    Permit.ALLOWED -> when (problem) {
        null -> null
        ConnectionProblem.NO_WIFI -> Banner.NO_WIFI
        ConnectionProblem.UNREACHABLE -> Banner.UNREACHABLE
        ConnectionProblem.UPNP_OFF -> Banner.UPNP_OFF
        ConnectionProblem.NOT_RESPONDING -> Banner.NO_REPLY.takeUnless { noReplyDismissed }
    }
}

/** The NoticeLine above Cast in the CastBar (C-castbar), of which [castLineOf] picks one. */
internal enum class CastLine {
    /** The microphone refused: a danger line, and Cast asks again. */
    MICROPHONE_REFUSED,

    /** The microphone refused for good: the same, with Open App info. */
    MICROPHONE_FOR_GOOD,

    /** The microphone not asked for yet: what Android is about to ask, and why (an info line). */
    ASKS,


    /** The last cast failed to start. */
    CAST_FAILED,

    /** The last cast started and no room played it. */
    PLAYBACK_FAILED,

    /** No room played the last cast, and one did not answer. */
    ROOM_NOT_ANSWERING,

    /** The capture consent was cancelled. */
    CALLED_OFF,
}

/**
 * The one line above Cast, highest first: the [microphone] refused, then what Android is about
 * to ask, then why the last cast did not start
 * ([problem]: a failure, or a capture consent called off; one that ends in the Toast has no
 * line). While the microphone is missing its line comes first, so the words that explain a
 * request are always in view when Cast makes it, whatever else happened before.
 */
internal fun castLineOf(microphone: Permit, problem: CastProblem?): CastLine? = when (microphone) {
    Permit.REFUSED_FOR_GOOD -> CastLine.MICROPHONE_FOR_GOOD
    Permit.REFUSED -> CastLine.MICROPHONE_REFUSED
    Permit.UNASKED -> CastLine.ASKS
    Permit.ALLOWED -> when (problem) {
        CastProblem.CAST_FAILED -> CastLine.CAST_FAILED
        CastProblem.PLAYBACK_FAILED -> CastLine.PLAYBACK_FAILED
        CastProblem.ROOM_NOT_ANSWERING -> CastLine.ROOM_NOT_ANSWERING
        CastProblem.CALLED_OFF -> CastLine.CALLED_OFF
        else -> null
    }
}

/** What Cast reads ([castLabelOf]). */
internal enum class CastLabel {
    /** "Starting…", busy. */
    STARTING,

    /** "Allow and cast": the press asks Android for the microphone first. */
    ALLOW,

    /** "Cast to {{count}} rooms". */
    CAST_TO,

    /** "Cast", with no room to cast to yet. */
    CAST,
}

/**
 * What Cast reads: "Starting…" while a cast is [starting]; "Allow and cast" while the
 * [microphone] is not granted, whichever line shows, as the press then asks for it, the
 * agreement that follows the line's explanation; else "Cast to {{count}} rooms" once it is
 * [ready], or "Cast".
 */
internal fun castLabelOf(starting: Boolean, microphone: Permit, ready: Boolean): CastLabel = when {
    starting -> CastLabel.STARTING
    microphone != Permit.ALLOWED -> CastLabel.ALLOW
    ready -> CastLabel.CAST_TO
    else -> CastLabel.CAST
}

/**
 * Whether Cast can start a cast: the rooms are listed and [chosen] of them are chosen. The
 * extension disables Cast the same way, rather than letting a press fail.
 */
internal fun castReady(picker: PickerState, chosen: Int): Boolean = picker == PickerState.READY && chosen > 0

/**
 * Whether the screen says why a cast ended in the Toast: a cast that played and was then ended
 * (the popup's `CAST_AUTO_STOPPED` Toast). One that never played, or was called off, is said on
 * the CastBar's line, where Cast is the retry.
 */
internal fun endsInToast(problem: CastProblem): Boolean = castLineOf(Permit.ALLOWED, problem) == null

/**
 * The tone of the line about a room of the live cast: danger for a room that did not join or
 * still plays (the popup's row line and "Still playing" Badge), warning for one that went
 * without anyone asking (it stopped, stopped answering, or could not move off UPnP), else info,
 * as the popup's tile note. A cast that moved off UPnP is a warning, as in the popup.
 */
internal fun noteTone(note: CastNote): Tone = when (note) {
    is CastNote.JoinFailed, is CastNote.StillPlaying -> Tone.DANGER
    is CastNote.Left -> when (note.reason) {
        LeftReason.LOST, LeftReason.SPEAKER_STOPPED, LeftReason.MOVE_FAILED -> Tone.WARNING
        else -> Tone.INFO
    }
    CastNote.Moved -> Tone.WARNING
    is CastNote.Removed -> Tone.INFO
}

/** What the main screen shows for a cast's phase ([castView]). */
internal enum class CastView {
    /** No cast: the room picker, Cast at rest, and "Cast to". */
    PICKER,

    /** A cast starts: still the picker and "Cast to", with Cast busy ("Starting…"). */
    STARTING,

    /** A room plays: the live card (Stop, volume, rooms), and "Casting" in the live gradient. */
    LIVE,
}

/**
 * What the main screen shows in [phase]. Nothing moves while a cast starts: "Starting…" is Cast's
 * busy state in the bar, as the popup's Cast takes its `busyLabel` (DESIGN.md F-shift), and the
 * live card and "Casting" arrive together once a room plays, as the extension heads its casts
 * "Casting now" only once there is one. The start may still fail, so the picker stays till then.
 */
internal fun castView(phase: CastPhase): CastView = when (phase) {
    CastPhase.IDLE -> CastView.PICKER
    CastPhase.STARTING -> CastView.STARTING
    CastPhase.PLAYING -> CastView.LIVE
}

/** What the live card shows: kept as it was while it leaves after the cast has ended. */
internal class LiveInputs(val cast: CastState, val levels: CastLevels, val expanded: Boolean, val add: AddRooms?)

/**
 * What the live card shows ([now]) while its add list shuts ([shutting]): the rooms it showed
 * ([was]), playing and joining, and the add list as it was, shut. The list and its bar slide away
 * on what they showed, and the group changes shape after, in a frame of its own, not in the tap's
 * frame. The levels, the rooms fold and the cast's phase and line are always now's.
 */
internal fun liveWhileAddShuts(was: LiveInputs, now: LiveInputs, shutting: Boolean): LiveInputs =
    if (!shutting) {
        now
    } else {
        val cast = now.cast.copy(rooms = was.cast.rooms, joining = was.cast.joining, joinLevels = was.cast.joinLevels)
        LiveInputs(cast, now.levels, now.expanded, was.add?.copy(open = false))
    }

/**
 * Whether the live cast says that it has no sound yet: a room plays it, and nothing has been
 * captured since it began, as the desktop app's cast tile says it. Once anything was heard, a pause
 * is no news.
 */
internal fun showsNoSound(cast: CastState): Boolean = cast.phase == CastPhase.PLAYING && !cast.heard
