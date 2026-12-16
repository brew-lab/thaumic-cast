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

    /** Capturing, and waiting for the room to start playing. */
    STARTING,

    /** The room is playing the cast. */
    PLAYING,
}

/** Why the last cast ended early, for the screen to say. */
enum class CastProblem {
    /** Core did not start, or the connection to it went. */
    CAST_FAILED,

    /** Core offered the stream and the room did not play it. */
    PLAYBACK_FAILED,

    /** The room started playing something else (core's `source_changed`). */
    ROOM_SOURCE_CHANGED,

    /** Another cast was started in the room (core's `speaker_taken_over`). */
    ROOM_TAKEN_OVER,

    /** The room stopped playing the cast for another reason, or core ended the stream. */
    ROOM_STOPPED,
}

/**
 * The cast as the screen and the tile see it.
 *
 * @property phase where the cast is.
 * @property room the room it plays in; when [phase] is [CastPhase.IDLE], the room that stopped
 *   playing the last cast if it ended with a [problem] that names one, else null.
 * @property problem why the last cast ended early, until the next one starts; or, while
 *   [CastPhase.PLAYING], why the last move to another room did not play.
 */
data class CastState(
    val phase: CastPhase = CastPhase.IDLE,
    val room: ChosenRoom? = null,
    val problem: CastProblem? = null,
) {
    /** A cast is running, starting or playing. */
    val live: Boolean get() = phase != CastPhase.IDLE

    companion object {
        private val current = MutableStateFlow(CastState())

        /** The cast now, and each change. Only the capture service writes it. */
        val flow: StateFlow<CastState> = current.asStateFlow()

        private val failedMoves = MutableSharedFlow<ChosenRoom>(extraBufferCapacity = 8)

        /**
         * Each room a move did not play in, as it happens: a second failure leaves [flow] as
         * it was, so it would not say so.
         */
        val moveFailures: SharedFlow<ChosenRoom> = failedMoves

        /** A cast to [room] started capturing. */
        internal fun starting(room: ChosenRoom) {
            current.value = CastState(CastPhase.STARTING, room)
        }

        /** The live cast plays in [room]. Ignored once the cast has ended. */
        internal fun playing(room: ChosenRoom) {
            current.update { if (it.live) CastState(CastPhase.PLAYING, room) else it }
        }

        /**
         * The move to [failed] did not play, and the live cast stays in [room], with the
         * problem shown.
         */
        internal fun moveFailed(room: ChosenRoom, failed: ChosenRoom) {
            current.update {
                if (it.live) CastState(CastPhase.PLAYING, room, CastProblem.PLAYBACK_FAILED) else it
            }
            failedMoves.tryEmit(failed)
        }

        /**
         * The cast ended, because of [problem] or (null) because it was stopped. [room], the
         * room that stopped playing it, is kept only with a problem, for the screen to name.
         */
        internal fun ended(problem: CastProblem?, room: ChosenRoom?) {
            current.value = CastState(room = room.takeIf { problem != null }, problem = problem)
        }
    }
}
