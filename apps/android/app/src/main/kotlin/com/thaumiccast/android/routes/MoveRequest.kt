package com.thaumiccast.android.routes

import com.thaumiccast.android.cast.CastPhase
import com.thaumiccast.android.cast.CastState

/**
 * A switcher request to play the live cast in one room only, held until the room plays, so the
 * switcher hears how the move went. The sender stops the other rooms in the same change that
 * has the room play, so the first state with the room playing is the move done. A newer request
 * replaces it. Not thread-safe: the provider calls it on the main thread.
 */
internal class MoveRequest {
    /**
     * A held move.
     *
     * @property id the router's request id.
     * @property roomId the room the cast moves to.
     * @property creates the request asked for a new session (answered by creating it) rather
     *   than a transfer of the live one (answered by its update).
     */
    data class Held(val id: Long, val roomId: String, val creates: Boolean)

    /** What a held move came to. */
    sealed interface Outcome {
        /** The room plays: [held] is answered. */
        data class Played(val held: Held) : Outcome

        /** The move did not play, or the cast ended: [held] fails. */
        data class Failed(val held: Held) : Outcome
    }

    private var held: Held? = null

    /** Holds [move] instead of any held before. @return the move it replaced, to fail. */
    fun hold(move: Held): Held? = held.also { held = move }

    /** The cast is now [cast]. @return the held move's outcome, if the cast settles it. */
    fun cast(cast: CastState): Outcome? {
        val move = held ?: return null
        return when {
            !cast.live -> Outcome.Failed(move)
            cast.phase == CastPhase.PLAYING && cast.rooms.any { it.id == move.roomId } -> Outcome.Played(move)
            else -> return null
        }.also { held = null }
    }

    /** The rooms [roomIds] did not join. @return the held move to fail, if it went to one of them. */
    fun failed(roomIds: Collection<String>): Held? = held?.takeIf { it.roomId in roomIds }?.also { held = null }

    /** Gives the held move up, as when it took too long. @return it, to fail. */
    fun drop(): Held? = held.also { held = null }
}
