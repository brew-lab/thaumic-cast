package com.thaumiccast.android.rooms

/**
 * What a cast to the chosen rooms does to them and their Sonos groups, as packages/protocol's
 * `planCast` works it out for a companion that regroups, which the phone's own core always does:
 * it plays exactly the chosen rooms, so one in a group with others leaves it until the cast stops.
 *
 * @property rooms the chosen rooms that are here, by name.
 * @property leaving those that leave a Sonos group they share with a room not chosen, by name.
 * @property restarting the rooms not chosen whose music starts again from the top, by name: their
 *   group plays, and the room that leads it is chosen, so Sonos hands the lead to one of them.
 */
class CastPlan(val rooms: List<Room>, val leaving: List<Room>, val restarting: List<Room>)

/** Plans a cast to the rooms with ids in [chosen]; one that is not in [rooms] is left out. */
fun planCast(chosen: Collection<String>, rooms: List<Room>): CastPlan {
    val picked = rooms.filter { it.id in chosen }.sortedBy(Room::name)
    val left = { room: Room -> rooms.filter { it.coordinatorId == room.coordinatorId && it.id !in chosen } }
    return CastPlan(
        rooms = picked,
        leaving = picked.filter { left(it).isNotEmpty() },
        restarting = picked.filter { it.id == it.coordinatorId && it.playing }.flatMap(left).sortedBy(Room::name),
    )
}

/** What one sentence of the line above Cast and Add says of its rooms (`castBarLines`' keys). */
enum class BarSays {
    /** They stop what they are playing (`hint_replace_source`). */
    STOPS,

    /** They leave their Sonos groups until the cast stops (`cast_leaves_group`). */
    LEAVES,

    /** Their music starts again from the top, though they are not chosen (`cast_music_restarts`). */
    RESTARTS,

    /** The cast plays in them, and does nothing else to any room (`cast_plays_in`). */
    PLAYS_IN,

    /** The same, and they are every room there is (`cast_plays_everywhere`). */
    PLAYS_EVERYWHERE,
}

/** One sentence of the line above Cast and Add, before its words: what it [says] of the rooms [names], by name. */
data class BarLine(val says: BarSays, val names: List<String>)

/**
 * What a cast to the plan's rooms does, for the line above Cast and Add (packages/protocol
 * `castBarLines`): which rooms stop what they play, which leave their Sonos groups, and whose
 * music starts again; or, when it does nothing to any room, where it plays. So while a room is
 * chosen there is always a line, and what it says changes in place (F-shift). None with no room
 * chosen.
 *
 * The phone's core cannot tell another app's cast from other music, so the web's lines about
 * casts have no place here. [rooms] is every room, as given to [planCast].
 */
fun castBarLines(plan: CastPlan, rooms: List<Room>): List<BarLine> {
    if (plan.rooms.isEmpty()) return emptyList()
    // Of a room whose music starts again in the rooms it leaves, "stops" would mean two things.
    val playsOn = plan.restarting.map(Room::coordinatorId).toSet()
    val does = listOf(
        BarSays.STOPS to plan.rooms.filter { it.playing && it.coordinatorId !in playsOn },
        BarSays.LEAVES to plan.leaving,
        BarSays.RESTARTS to plan.restarting,
    ).filter { (_, of) -> of.isNotEmpty() }
    val everywhere = rooms.size >= EVERYWHERE_FROM && plan.rooms.size == rooms.size
    val plays = if (everywhere) BarSays.PLAYS_EVERYWHERE else BarSays.PLAYS_IN
    return does.ifEmpty { listOf(plays to plan.rooms) }.map { (says, of) -> BarLine(says, of.map(Room::name)) }
}
