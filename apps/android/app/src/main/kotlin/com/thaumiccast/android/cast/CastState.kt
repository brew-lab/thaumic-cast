package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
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

/** Why the last cast ended early, for the screen to say. */
enum class CastProblem {
    /** Core did not start, or the connection to it went. */
    CAST_FAILED,

    /** Core offered the stream and no room played it. */
    PLAYBACK_FAILED,

    /** The last room started playing something else (core's `source_changed`). */
    ROOM_SOURCE_CHANGED,

    /** Another cast was started in the last room (core's `speaker_taken_over`). */
    ROOM_TAKEN_OVER,

    /** The last room stopped playing the cast for another reason, or core ended the stream. */
    ROOM_STOPPED,
}

/**
 * Why a room left a cast that carries on without it: core's `playbackStopped` reason, which
 * the extension words as `speaker_removed_<reason>`.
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

    /** Any other reason: the extension's words for it name the extension, so none are shown. */
    OTHER,
}

/** A line about the live cast's rooms, for the screen to show while the cast goes on. */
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
}

/**
 * The cast as the screen, the tile and the switcher see it.
 *
 * @property phase where the cast is.
 * @property rooms the rooms that play it, in the order they joined; when [phase] is
 *   [CastPhase.IDLE], the room that stopped playing the last cast if it ended with a [problem]
 *   that names one, else empty.
 * @property joining the rooms asked to play it that have not answered yet.
 * @property problem why the last cast ended early, until the next one starts.
 * @property note the latest line about the live cast's rooms, or null.
 */
data class CastState(
    val phase: CastPhase = CastPhase.IDLE,
    val rooms: List<ChosenRoom> = emptyList(),
    val joining: List<ChosenRoom> = emptyList(),
    val problem: CastProblem? = null,
    val note: CastNote? = null,
) {
    /** A cast is running, starting or playing. */
    val live: Boolean get() = phase != CastPhase.IDLE

    /** Whether the room with player UUID [id] plays the live cast or is joining it. */
    fun has(id: String): Boolean = live && (rooms.any { it.id == id } || joining.any { it.id == id })

    companion object {
        private val current = MutableStateFlow(CastState())

        /** The cast now, and each change. Only the capture service writes it. */
        val flow: StateFlow<CastState> = current.asStateFlow()

        private val failedJoins = MutableSharedFlow<List<ChosenRoom>>(extraBufferCapacity = 8)

        /**
         * The rooms of each join that did not play, as it happens: the same failure twice leaves
         * [flow] as it was, so it would not say so.
         */
        val joinFailures: SharedFlow<List<ChosenRoom>> = failedJoins

        /** A cast to [rooms] started capturing; they join once core is ready. */
        internal fun starting(rooms: List<ChosenRoom>) {
            current.value = CastState(CastPhase.STARTING, joining = rooms)
        }

        /**
         * The live cast plays in [rooms] and waits for [joining]; it is playing from the first
         * room that plays. Ignored once the cast has ended.
         */
        internal fun rooms(rooms: List<ChosenRoom>, joining: List<ChosenRoom>) {
            current.update {
                if (!it.live) return@update it
                val playing = rooms.isNotEmpty() || it.phase == CastPhase.PLAYING
                it.copy(phase = if (playing) CastPhase.PLAYING else it.phase, rooms = rooms, joining = joining)
            }
        }

        /** Shows [note] about the live cast's rooms, or none. Ignored once the cast has ended. */
        internal fun note(note: CastNote?) {
            current.update { if (it.live) it.copy(note = note) else it }
            if (note is CastNote.JoinFailed) failedJoins.tryEmit(note.rooms)
        }

        /**
         * The cast ended, because of [problem] or (null) because it was stopped. [room], the
         * room that stopped playing it, is kept only with a problem, for the screen to name.
         */
        internal fun ended(problem: CastProblem?, room: ChosenRoom?) {
            current.value = CastState(rooms = listOfNotNull(room.takeIf { problem != null }), problem = problem)
        }
    }
}
