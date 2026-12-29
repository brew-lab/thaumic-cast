package com.thaumiccast.android.rooms

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import com.thaumiccast.android.motion.MotionTrace
import java.util.UUID
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONArray
import org.json.JSONObject

// The rooms the last cast ended with ("Last cast") and the sets the user saved, by room id, as
// packages/protocol's room-sets.ts and the extension's lib/room-sets.ts offer and keep them (DESIGN.md
// C-picker, P-picker). They live on this phone only: the speakers are on this network, and the
// app's data is never backed up.

/**
 * A room as a set keeps it: its [id] (the player UUID), and its [name] when it was stored, so a
 * set whose room no longer answers can still say which room is missing.
 */
data class RoomRef(val id: String, val name: String)

/** A set the user saved: its [id], its [name] and its [rooms], in order. */
data class SavedSet(val id: String, val name: String, val rooms: List<RoomRef>)

/**
 * Everything kept: the rooms the last cast ended with, in order, with the address each had (so
 * the screen can hand them to the tile before core has found the rooms again), and the saved
 * sets, oldest first.
 */
data class RoomSets(val lastCast: List<ChosenRoom> = emptyList(), val saved: List<SavedSet> = emptyList())

/** A set taken out of the list, with its place, so Undo can put it back where it was. */
data class RemovedSet(val set: SavedSet, val index: Int)

/** A set's rooms, split into those [present] now, in the set's order, and those [missing]. */
data class SetRooms(val present: List<Room>, val missing: List<RoomRef>)

/** What a set row is: Last cast (`history`), a saved set (`bookmark`) or Everywhere (`home`). */
enum class SetKind { LAST, SAVED, EVERYWHERE }

/**
 * One set as the picker shows it, before its words are translated: its [id] (`last`,
 * `everywhere` or a saved set's), its [kind], a saved set's [name], the rooms it holds that are
 * [present] and [missing], and whether the choice reads as it ([pressed]; one set at most).
 */
data class SetView(
    val id: String,
    val kind: SetKind,
    val name: String?,
    val present: List<Room>,
    val missing: List<RoomRef>,
    val pressed: Boolean,
)

/** The id of the Last cast set. */
const val LAST_CAST_ID = "last"

/** The id of the Everywhere set. */
const val EVERYWHERE_ID = "everywhere"

/** Everywhere is offered from this many rooms. */
const val EVERYWHERE_FROM = 3

/** [room] as a set keeps it. */
fun refOf(room: Room): RoomRef = RoomRef(room.id, room.name)

/** A set's [name] trimmed, or null when nothing is left: "A set needs a name." */
fun checkSetName(name: String): String? = name.trim().takeIf { it.isNotEmpty() }

/**
 * Splits a set's rooms, [refs], into those present in [rooms] now and those missing.
 */
fun setRooms(refs: List<RoomRef>, rooms: List<Room>): SetRooms {
    val byId = rooms.associateBy { it.id }
    val (here, gone) = refs.partition { it.id in byId }
    return SetRooms(here.map { byId.getValue(it.id) }, gone)
}

/** Whether [choice] (room ids) is exactly the present rooms of the set [refs], in any order. */
fun choiceIsSet(choice: Collection<String>, refs: List<RoomRef>, rooms: List<Room>): Boolean {
    val present = setRooms(refs, rooms).present
    return present.isNotEmpty() && present.size == choice.toSet().size && present.all { it.id in choice }
}

/**
 * The sets the picker offers: Last cast, then the saved sets, then Everywhere from three rooms.
 * A set none of whose rooms is here is left out, and so is Last cast when a saved set or
 * Everywhere holds exactly its rooms: the same rooms twice under two names read as two choices.
 *
 * One set at most reads pressed, although a choice can be exactly several: the most specific
 * name wins, Everywhere when every room is chosen, else the first saved set of exactly those
 * rooms, else Last cast. [choice] is the chosen rooms that are here.
 */
fun setViews(sets: RoomSets, rooms: List<Room>, choice: Collection<String>): List<SetView> {
    val out = mutableListOf<SetView>()
    fun add(id: String, kind: SetKind, refs: List<RoomRef>, name: String? = null) {
        val (present, missing) = setRooms(refs, rooms)
        if (present.isEmpty()) return
        out += SetView(id, kind, name, present, missing, choiceIsSet(choice, refs, rooms))
    }
    add(LAST_CAST_ID, SetKind.LAST, sets.lastCast.map { RoomRef(it.id, it.name) })
    for (saved in sets.saved) add(saved.id, SetKind.SAVED, saved.rooms, saved.name)
    if (rooms.size >= EVERYWHERE_FROM) add(EVERYWHERE_ID, SetKind.EVERYWHERE, rooms.map(::refOf))
    val idsOf = { view: SetView -> (view.present.map { it.id } + view.missing.map { it.id }).toSet() }
    out.firstOrNull { it.kind == SetKind.LAST }?.let { last ->
        if (out.any { it !== last && idsOf(it) == idsOf(last) }) out.remove(last)
    }
    val winner = out.filter { it.pressed }.minByOrNull { it.kind.rank }
    return out.map { if (it.pressed && it !== winner) it.copy(pressed = false) else it }
}

/** Which kind wins when a choice is exactly several sets: the lower the more specific. */
private val SetKind.rank: Int
    get() = when (this) {
        SetKind.EVERYWHERE -> 0
        SetKind.SAVED -> 1
        SetKind.LAST -> 2
    }

/**
 * Whether "Save these rooms as a set" is offered: two or more rooms chosen ([choice], those
 * here) that equal no set already offered ([views]).
 */
fun canSaveSet(choice: Collection<String>, views: List<SetView>): Boolean = choice.size >= 2 && views.none { it.pressed }

/**
 * The rooms chosen when the screen opens (P-picker): Last cast's rooms; with none, the first room
 * that is alone in its Sonos group and playing nothing, so a first cast moves no group; else the
 * first room playing nothing, then the first room; else nothing.
 *
 * The popup also leaves out a room another cast holds. The phone's core cannot tell another
 * app's cast from other music, and while the phone's own cast runs the screen shows that cast's
 * rooms, so nothing is left out here. And unlike the popup, which opens on a companion that has
 * long since found every room, the phone's core finds them one by one as the screen opens, so
 * Last cast's rooms not found yet stay chosen (they show once found) rather than counting as gone.
 */
fun choiceOnOpen(sets: RoomSets, rooms: List<Room>): List<String> {
    if (sets.lastCast.isNotEmpty()) return sets.lastCast.map { it.id }
    val idle = rooms.filter { !it.playing }
    val first = idle.firstOrNull { it.groupedWith.isEmpty() } ?: idle.firstOrNull() ?: rooms.firstOrNull()
    return listOfNotNull(first?.id)
}

/**
 * What the screen's choice [chosen] becomes once [rooms] are found and have settled (P-picker):
 * null, leaving it, while a chosen room is found or no room is; else [choiceOnOpen]'s pick with
 * no Last cast. So a Last cast whose rooms are gone for good (replaced, or on another network)
 * does not open the screen on nothing chosen, launch after launch.
 */
fun choiceOnceFound(chosen: Collection<String>, rooms: List<Room>): List<String>? =
    if (rooms.isEmpty() || rooms.any { it.id in chosen }) null else choiceOnOpen(RoomSets(), rooms)

/** [sets] with [lastCast] as Last cast; an empty cast records nothing. */
fun withLastCast(sets: RoomSets, lastCast: List<ChosenRoom>): RoomSets =
    if (lastCast.isEmpty()) sets else sets.copy(lastCast = lastCast)

/** [sets] with [set] saved after the others. */
fun withSaved(sets: RoomSets, set: SavedSet): RoomSets = sets.copy(saved = sets.saved + set)

/** [sets] with the set [id] named [name] (already checked), in its place. */
fun renamed(sets: RoomSets, id: String, name: String): RoomSets =
    sets.copy(saved = sets.saved.map { if (it.id == id) it.copy(name = name) else it })

/** [sets] without the set [id], and that set with its place; no set when it was already gone. */
fun removed(sets: RoomSets, id: String): Pair<RemovedSet?, RoomSets> {
    val index = sets.saved.indexOfFirst { it.id == id }
    if (index < 0) return null to sets
    return RemovedSet(sets.saved[index], index) to sets.copy(saved = sets.saved.filterIndexed { i, _ -> i != index })
}

/** [sets] with [removed] back at its place (Undo); a set whose id is already back is left alone. */
fun restored(sets: RoomSets, removed: RemovedSet): RoomSets {
    if (sets.saved.any { it.id == removed.set.id }) return sets
    val saved = sets.saved.toMutableList()
    saved.add(removed.index.coerceAtMost(saved.size), removed.set)
    return sets.copy(saved = saved)
}

/** The stored shape's version. */
private const val VERSION = 1

/** [sets] as kept: `{version, lastCast: [{id, name, ip}], saved: [{id, name, rooms: [{id, name}]}]}`. */
internal fun encodeSets(sets: RoomSets): String = JSONObject()
    .put("version", VERSION)
    .put("lastCast", JSONArray(sets.lastCast.map { JSONObject().put("id", it.id).put("name", it.name).put("ip", it.ip) }))
    .put(
        "saved",
        JSONArray(
            sets.saved.map { set ->
                JSONObject().put("id", set.id).put("name", set.name)
                    .put("rooms", JSONArray(set.rooms.map { JSONObject().put("id", it.id).put("name", it.name) }))
            },
        ),
    )
    .toString()

/**
 * The sets kept as [text] ([encodeSets]), or null when nothing usable is kept. Damaged rooms and
 * sets are dropped one by one, so one bad entry never loses the rest.
 */
internal fun decodeSets(text: String?): RoomSets? {
    val o = runCatching { JSONObject(text ?: return null) }.getOrNull() ?: return null
    if (o.optInt("version") != VERSION) return null
    val lastCast = o.objects("lastCast").mapNotNull { r ->
        val id = r.text("id")?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        ChosenRoom(id, r.text("name") ?: return@mapNotNull null, r.text("ip").orEmpty())
    }
    val saved = o.objects("saved").mapNotNull { s ->
        val id = s.text("id")?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        val name = s.text("name")?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null
        val rooms = s.objects("rooms").mapNotNull { r ->
            RoomRef(r.text("id")?.takeIf { it.isNotEmpty() } ?: return@mapNotNull null, r.text("name") ?: return@mapNotNull null)
        }
        SavedSet(id, name, rooms)
    }
    return RoomSets(lastCast.distinctBy { it.id }, saved)
}

/** The objects in the array at [key]; anything else in it is skipped. */
internal fun JSONObject.objects(key: String): List<JSONObject> {
    val array = optJSONArray(key) ?: return emptyList()
    return (0 until array.length()).mapNotNull(array::optJSONObject)
}

/** The string at [key], or null when it is missing or not a string. */
private fun JSONObject.text(key: String): String? = opt(key) as? String

/**
 * Keeps the [RoomSets] across launches, on this phone only, and offers them as a flow the main
 * screen and Settings both show, so a set saved on one shows on the other. Thread-safe.
 */
object RoomSetStore {
    private const val FILE = "room_sets"
    private const val SETS = "sets"

    private var current: MutableStateFlow<RoomSets>? = null

    /**
     * The sets now, and each change. The first time nothing is kept, the rooms the tile casts
     * to ([RoomChoice]), which an older version kept as the last cast's, become Last cast. Sets
     * kept but unreadable read as none, and stay kept until a change writes over them.
     */
    fun flow(context: Context): StateFlow<RoomSets> = state(context)

    /**
     * Records [rooms] as Last cast: the rooms a cast that played has, kept as it changes, so
     * Last cast ends as the rooms the cast ended with. An empty list records nothing.
     */
    fun recordLastCast(context: Context, rooms: List<ChosenRoom>) {
        update(context) { withLastCast(it, rooms) }
    }

    /** Saves [rooms] as a set named [name]; null when the name is empty ("A set needs a name."). */
    fun save(context: Context, name: String, rooms: List<RoomRef>): SavedSet? {
        val checked = checkSetName(name) ?: return null
        val set = SavedSet(UUID.randomUUID().toString(), checked, rooms)
        update(context) { withSaved(it, set) }
        return set
    }

    /** Renames the set [id] to [name]; false when the name is empty, and nothing changes. */
    fun rename(context: Context, id: String, name: String): Boolean {
        val checked = checkSetName(name) ?: return false
        update(context) { renamed(it, id, checked) }
        return true
    }

    /** Removes the set [id] at once (Undo puts it back); null when it was already gone. */
    fun remove(context: Context, id: String): RemovedSet? {
        var out: RemovedSet? = null
        update(context) { sets -> removed(sets, id).let { (r, next) -> out = r; next } }
        return out
    }

    /** Puts [removed] back at its place (Undo). */
    fun restore(context: Context, removed: RemovedSet) {
        update(context) { restored(it, removed) }
    }

    @Synchronized
    private fun update(context: Context, change: (RoomSets) -> RoomSets) {
        val state = state(context)
        val next = change(state.value)
        if (next == state.value) return
        state.value = next
        prefs(context).edit { putString(SETS, encodeSets(next)) }
    }

    @Synchronized
    private fun state(context: Context): MutableStateFlow<RoomSets> = current ?: MotionTrace.section("RoomSetStore.load") {
        val prefs = prefs(context)
        // Unreadable sets (a later version's, after a downgrade) are not written over here.
        val sets = if (prefs.contains(SETS)) {
            decodeSets(prefs.getString(SETS, null)) ?: RoomSets()
        } else {
            RoomSets(lastCast = RoomChoice.get(context)).also { prefs.edit { putString(SETS, encodeSets(it)) } }
        }
        MutableStateFlow(sets).also { current = it }
    }

    private fun prefs(context: Context): SharedPreferences = context.getSharedPreferences(FILE, Context.MODE_PRIVATE)
}
