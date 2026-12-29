package com.thaumiccast.android.cast

import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateSetOf
import org.json.JSONObject

// The level a cast starts each room at (DESIGN.md P-start): the rule core follows, for what a row
// shows before Cast, the levels set by hand, and how they travel to the cast.

/**
 * The level a room starts at, as core works it out (packages/protocol `plannedStartLevel`): the
 * one [set] by hand, for this cast only and whatever the limit; else its level [now], no louder
 * than the [limit]. Null when it cannot be known until Cast.
 */
fun plannedStartLevel(now: Int?, limit: Int?, set: Int?): Int? = set ?: now?.let { minOf(it, limit ?: it) }

/**
 * The start levels set by hand before Cast or Add, by room id, and which rooms' sliders are open
 * (DESIGN.md P-start; the extension's `useStartLevels`). No speaker is told before the cast
 * starts, and only for the rooms it goes to ([levelsFor]).
 *
 * It is state that a row reads for its own room, so a drag of one room's slider composes that
 * row alone.
 *
 * @param levels the levels to begin with, and [open] the rooms whose sliders are open (previews).
 */
@Stable
class StartLevels(levels: Map<String, Int> = emptyMap(), open: Collection<String> = emptyList()) {
    private val set = mutableStateMapOf<String, Int>().apply { putAll(levels) }
    private val opened = mutableStateSetOf<String>().apply { addAll(open) }

    /** The level set by hand for the room [id], or null. */
    operator fun get(id: String): Int? = set[id]

    /** Sets the room [id]'s start level by hand, for the next cast or add only. */
    operator fun set(id: String, level: Int) {
        set[id] = level
    }

    /** Whether the room [id]'s slider is open. */
    fun isOpen(id: String): Boolean = id in opened

    /** Opens the room [id]'s slider, or shuts it. */
    fun toggle(id: String) {
        if (!opened.remove(id)) opened.add(id)
    }

    /** The levels set by hand for the rooms [ids], the ones a cast or an add goes to, and no others. */
    fun levelsFor(ids: Collection<String>): Map<String, Int> = set.filterKeys { it in ids }

    /** Forgets every level, and shuts every slider. */
    fun clear() {
        set.clear()
        opened.clear()
    }

    companion object {
        /**
         * The levels for the next cast: the screen sets them, and a cast to its choice takes them,
         * from Cast or from the tile. This is their one copy, and it is never saved, so what
         * forgets them ([CastState], once a cast that played is over, and the screen, as it is
         * closed) forgets them for good, and a room cannot start loud on an old one.
         */
        val next = StartLevels()
    }
}

/** Start [levels] by player UUID as text, for an Intent ([decodeLevels]). */
internal fun encodeLevels(levels: Map<String, Int>): String = JSONObject(levels).toString()

/** The levels kept as [text] ([encodeLevels]); none when it is missing or unreadable, nor any off the scale. */
internal fun decodeLevels(text: String?): Map<String, Int> {
    val o = runCatching { JSONObject(text.orEmpty()) }.getOrNull() ?: return emptyMap()
    return o.keys().asSequence().associateWith { o.optInt(it, -1) }.filterValues { it in 0..CastVolume.MAX }
}
