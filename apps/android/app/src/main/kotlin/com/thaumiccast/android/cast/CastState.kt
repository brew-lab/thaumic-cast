package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
import com.thaumiccast.android.rooms.Room
import com.thaumiccast.android.rooms.named
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** Where a cast is. */
enum class CastPhase {
    /** No cast. */
    IDLE,

    /** Capturing, and waiting for the first room to start playing. */
    STARTING,

    /** At least one room is playing the cast. */
    PLAYING,
}

/** Why the last cast ended early, or never started, for the screen to say. */
enum class CastProblem {
    /** Core did not start, or the connection to it went. */
    CAST_FAILED,

    /** Core offered the stream and no room played it. */
    PLAYBACK_FAILED,

    /** No room played it, and one did not answer (core's `not_answering`): off, or still starting up. */
    ROOM_NOT_ANSWERING,

    /** The last room started playing something else (core's `source_changed`). */
    ROOM_SOURCE_CHANGED,

    /** Another cast was started in the last room (core's `speaker_taken_over`). */
    ROOM_TAKEN_OVER,

    /** The last room stopped answering (core's `speaker_lost`). */
    ROOM_LOST,

    /** Sonos UPnP was switched off and the last room could not move off it (core's `move_failed`). */
    ROOM_MOVE_FAILED,

    /** This phone lost its Wi-Fi, and the cast's leading room could not be started again (core's `network_lost`). */
    NETWORK_LOST,

    /** The last room stopped playing the cast for another reason, or core ended the stream. */
    ROOM_STOPPED,

    /**
     * The capture consent was cancelled, so no cast started: from the tile too, so the screen
     * says so when next open.
     */
    CALLED_OFF,
}

/**
 * Why a room left a cast that carries on without it: core's `playbackStopped` reason, which the
 * screen says under "Kitchen left this cast", as the popup's tile note does with Details open.
 */
enum class LeftReason {
    /** It started playing something else (`source_changed`). */
    SOURCE_CHANGED,

    /** It said it had stopped (`speaker_stopped`). */
    SPEAKER_STOPPED,

    /** Another cast was started on it (`speaker_taken_over`). */
    TAKEN_OVER,

    /** It did not take up the next stretch of the cast (`continuation_failed`). */
    CONTINUATION_FAILED,

    /** It stopped answering, and another room took the cast on (`speaker_lost`). */
    LOST,

    /** Sonos UPnP was switched off, and it could not move off it (`move_failed`). */
    MOVE_FAILED,

    /**
     * Any other reason (`playback_stopped` among them): the extension's words for it name the
     * extension, so the screen says only that the room left.
     */
    OTHER,
}

/** A line about the live cast or its rooms, for the screen to show while the cast goes on. */
sealed interface CastNote {
    /** [rooms] were asked to play the cast and did not. */
    data class JoinFailed(val rooms: List<ChosenRoom>) : CastNote

    /** [room] stopped playing the cast, for [reason]; the cast carries on without it. */
    data class Left(val room: ChosenRoom, val reason: LeftReason) : CastNote

    /**
     * [room] was removed from the cast on this phone, at [level] (its own level then, or null
     * when not known): Undo adds it back at that level.
     */
    data class Removed(val room: ChosenRoom, val level: Int?) : CastNote

    /** Core could not stop [room], which was taken out of the cast: it still plays it. */
    data class StillPlaying(val room: ChosenRoom) : CastNote

    /**
     * Sonos UPnP was switched off, so core started the cast again over the speakers' own
     * connection, with a short skip (its `castMoved`).
     */
    data object Moved : CastNote
}

/**
 * This line once [playing] play the cast: a room it says did not join, or left, may play after
 * all, as when it is added again. @return what still holds of it, or null.
 */
internal fun CastNote.given(playing: List<ChosenRoom>): CastNote? {
    fun plays(room: ChosenRoom) = playing.any { it.id == room.id }
    return when (this) {
        is CastNote.JoinFailed -> rooms.filterNot(::plays).takeIf { it.isNotEmpty() }?.let(CastNote::JoinFailed)
        is CastNote.Left -> takeUnless { plays(room) }
        else -> this
    }
}

/**
 * The cast as the screen, the tile and the switcher see it.
 *
 * @property phase where the cast is.
 * @property rooms the rooms that play it, in the order they joined; when [phase] is
 *   [CastPhase.IDLE], the rooms that stopped playing the last cast, or did not answer it, if it
 *   ended with a [problem] that names them, else empty.
 * @property joining the rooms asked to play it that have not answered yet.
 * @property joinLevels the level each joining room was asked to start at, by player UUID, when
 *   one was given (set by hand, or Undo); a room not in it starts at its own level, no louder
 *   than the limit.
 * @property problem why the last cast ended early, until the next one starts or it is dismissed.
 * @property heard whether any sound has been captured since the cast began, as the desktop app's
 *   casts have it: until then the screen says there is none.
 * @property note the latest line about the live cast's rooms, or null.
 * @property lowDelay whether the live cast has low delay, which it keeps for as long as it runs.
 * @property headStartMs the head start the live cast started with, or null until it has one. A
 *   change of the setting waits for the next cast (DESIGN.md §11 call 103); the phone's mute and
 *   the start limit are followed while a cast plays.
 */
data class CastState(
    val phase: CastPhase = CastPhase.IDLE,
    val rooms: List<ChosenRoom> = emptyList(),
    val joining: List<ChosenRoom> = emptyList(),
    val joinLevels: Map<String, Int> = emptyMap(),
    val problem: CastProblem? = null,
    val heard: Boolean = false,
    val note: CastNote? = null,
    val lowDelay: Boolean = false,
    val headStartMs: Int? = null,
) {
    /** A cast is running, starting or playing. */
    val live: Boolean get() = phase != CastPhase.IDLE

    /** The rooms it is shown by, as the screen has them: those playing, else those it is joining. */
    val shown: List<ChosenRoom> get() = rooms.ifEmpty { joining }

    /** Whether the room with player UUID [id] plays the live cast or is joining it. */
    fun has(id: String): Boolean = live && (rooms.any { it.id == id } || joining.any { it.id == id })

    companion object {
        private val current = MutableStateFlow(CastState())

        /**
         * The cast now, and each change. Only the capture service writes it, but for the screen
         * clearing a line about a room ([dismissRemoved], [dismissNote]) or why the last cast ended
         * ([dismissEnded]).
         */
        val flow: StateFlow<CastState> = current.asStateFlow()

        private val failedJoins = MutableSharedFlow<List<ChosenRoom>>(extraBufferCapacity = 8)

        /**
         * The rooms of each join that did not play, as it happens: the same failure twice leaves
         * [flow] as it was, so it would not say so.
         */
        val joinFailures: SharedFlow<List<ChosenRoom>> = failedJoins

        /**
         * A cast to [rooms] started capturing, with [lowDelay] or without; they join once core is
         * ready, each at its level in [joinLevels] if it has one.
         */
        internal fun starting(rooms: List<ChosenRoom>, joinLevels: Map<String, Int> = emptyMap(), lowDelay: Boolean = false) {
            current.value = CastState(CastPhase.STARTING, joining = rooms, joinLevels = joinLevels, lowDelay = lowDelay)
        }

        /**
         * The live cast plays in [rooms] and waits for [joining], each at its level in
         * [joinLevels] if it has one; it is playing from the first room that plays. A line that
         * says otherwise of a room that plays goes ([given]). Ignored once the cast has ended.
         */
        internal fun rooms(
            rooms: List<ChosenRoom>,
            joining: List<ChosenRoom>,
            joinLevels: Map<String, Int> = emptyMap(),
        ) {
            current.update {
                if (!it.live) return@update it
                val playing = rooms.isNotEmpty() || it.phase == CastPhase.PLAYING
                it.copy(
                    phase = if (playing) CastPhase.PLAYING else it.phase,
                    rooms = rooms,
                    joining = joining,
                    joinLevels = joinLevels,
                    note = it.note?.given(rooms),
                )
            }
        }

        /**
         * The live cast's rooms take their names from [found] ([named]), so a room renamed in
         * Sonos is named anew everywhere the cast shows.
         */
        internal fun renamed(found: List<Room>) {
            current.update { if (it.live) it.copy(rooms = named(it.rooms, found), joining = named(it.joining, found)) else it }
        }

        /** The live cast started with a head start of [ms]. Ignored once it has ended. */
        internal fun headStart(ms: Int) {
            current.update { if (it.live) it.copy(headStartMs = ms) else it }
        }

        /** The live cast has captured its first sound. Ignored once the cast has ended. */
        internal fun heard() {
            current.update { if (it.live) it.copy(heard = true) else it }
        }

        /** Shows [note] about the live cast or its rooms, or none. Ignored once the cast has ended. */
        internal fun note(note: CastNote?) {
            current.update { if (it.live) it.copy(note = note) else it }
            if (note is CastNote.JoinFailed) failedJoins.tryEmit(note.rooms)
        }

        /**
         * Clears the line that a room was removed, with its Undo, as the next action or its
         * Dismiss does (DESIGN.md M-toast); any other line stays.
         */
        fun dismissRemoved() {
            current.update { if (it.note is CastNote.Removed) it.copy(note = null) else it }
        }

        /**
         * Clears [note], as its X does (the popup's tile note and row lines have one). A line that
         * has taken its place since stays, so a late X never clears a newer one.
         */
        fun dismissNote(note: CastNote) {
            current.update { if (it.note == note) it.copy(note = null) else it }
        }

        /**
         * Clears why the last cast ended, and the rooms it names, as the X of its line or Toast
         * does (M-toast, C-castbar); a live cast is left as it is.
         */
        fun dismissEnded() {
            current.update { if (!it.live && it.problem != null) CastState() else it }
        }

        /**
         * The capture consent was cancelled, so no cast started: said in place of why the last
         * one ended, which is older news. Ignored while a cast is live.
         */
        internal fun calledOff() {
            current.update { if (it.live) it else CastState(problem = CastProblem.CALLED_OFF) }
        }

        /**
         * The screen's Stop: the cast has ended, if it is still live, so an end the service has
         * just published with a problem keeps its problem for the screen to say.
         */
        fun stopped() {
            if (current.value.live) over(CastState())
        }

        /**
         * The cast ended, because of [problem] or (null) because it was stopped. [rooms], the
         * rooms that stopped playing it, are kept only with a problem, for the screen to name.
         */
        internal fun ended(problem: CastProblem?, rooms: List<ChosenRoom>) {
            over(CastState(rooms = if (problem != null) rooms else emptyList(), problem = problem))
        }

        /**
         * The cast is over, and leaves [state]. A start level set by hand is for one cast (P-start),
         * so one that played has used them up; one that never played leaves them for Cast again. Not
         * as it begins to play: the picker shows them still as it leaves.
         */
        private fun over(state: CastState) {
            if (current.value.phase == CastPhase.PLAYING) StartLevels.next.clear()
            current.value = state
        }
    }
}
