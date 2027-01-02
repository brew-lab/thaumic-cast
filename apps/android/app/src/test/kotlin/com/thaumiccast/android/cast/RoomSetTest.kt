package com.thaumiccast.android.cast

import com.thaumiccast.android.rooms.ChosenRoom
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RoomSetTest {
    private val kitchen = ChosenRoom("K", "Kitchen", "10.0.0.2")
    private val study = ChosenRoom("S", "Study", "10.0.0.3")
    private val office = ChosenRoom("O", "Office", "10.0.0.4")
    private val den = ChosenRoom("D", "Den", "10.0.0.5")

    /** A set whose first call ([callId]) asked for [rooms]. */
    private fun asked(vararg rooms: ChosenRoom, callId: String = "1") = RoomSet().apply {
        add(rooms.toList())
        call(callId, takeWaiting().first)
    }

    /** Answers call [callId] with [ok] playing. */
    private fun RoomSet.answer(callId: String, vararg ok: ChosenRoom) =
        answered(callId) { ip -> ok.any { it.ip == ip } }

    /** Asks for whatever waits, as call [callId]. */
    private fun RoomSet.send(callId: String) = call(callId, takeWaiting().first)

    @Test
    fun `the first call asks for every chosen room, in order, with their start levels`() {
        val set = RoomSet()
        set.add(listOf(kitchen, study), mapOf("S" to 40))
        assertEquals(listOf(kitchen, study), set.joining)
        assertEquals(listOf(kitchen, study) to mapOf("S" to 40), set.takeWaiting())
        assertEquals(emptyList<ChosenRoom>() to emptyMap<String, Int>(), set.takeWaiting())
    }

    @Test
    fun `each room of a call plays or fails on its own`() {
        val set = asked(kitchen, study)
        assertEquals(listOf(kitchen, study), set.joining)
        val answer = set.answer("1", study)
        assertEquals(RoomSet.Answer(joined = listOf(study), failed = listOf(kitchen), stops = emptyList(), over = false), answer)
        assertEquals(listOf(study), set.playing)
        assertTrue(set.joining.isEmpty())
    }

    @Test
    fun `the cast is over only when no room plays and none is joining`() {
        assertTrue(asked(kitchen, study).answer("1")!!.over)
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        assertFalse(set.answer("2")!!.over)
    }

    @Test
    fun `an answer to no call, or a call answered already, is ignored`() {
        val set = asked(kitchen)
        assertNull(set.answer("9", kitchen))
        assertNull(set.answered(null) { true })
        set.answer("1", kitchen)
        assertNull(set.answer("1", kitchen))
    }

    @Test
    fun `adding a room that plays or is joining asks for nothing`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        set.add(listOf(kitchen, study))
        assertTrue(set.takeWaiting().first.isEmpty())
        // A room whose join failed can be asked for again.
        set.answer("2")
        set.add(listOf(study, office))
        assertEquals(listOf(study, office), set.takeWaiting().first)
    }

    @Test
    fun `a later call adds its rooms to those that play`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study, office))
        set.send("2")
        assertEquals(listOf(study, office), set.joining)
        val answer = set.answer("2", office)!!
        assertEquals(listOf(office), answer.joined)
        assertEquals(listOf(study), answer.failed)
        assertEquals(listOf(kitchen, office), set.playing)
    }

    @Test
    fun `removing a playing room stops it, but never the last`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        assertEquals(listOf(study.ip), set.remove(study))
        assertEquals(listOf(kitchen), set.playing)
        assertNull(set.remove(kitchen))
        assertEquals(listOf(kitchen), set.playing)
    }

    @Test
    fun `a room removed while joining is stopped once it plays`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        assertEquals(emptyList<String>(), set.remove(study))
        assertTrue(set.joining.isEmpty())
        val answer = set.answer("2", study)!!
        assertEquals(listOf(study.ip), answer.stops)
        assertTrue(answer.joined.isEmpty())
        assertTrue(answer.failed.isEmpty())
        assertEquals(listOf(kitchen), set.playing)
    }

    @Test
    fun `a room removed before it was asked for is never asked for`() {
        val set = RoomSet()
        set.add(listOf(kitchen, study))
        assertEquals(emptyList<String>(), set.remove(study))
        assertEquals(listOf(kitchen), set.takeWaiting().first)
        assertNull(set.remove(office))
    }

    @Test
    fun `adding back a room being removed while it joins keeps it`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        set.remove(study)
        set.add(listOf(study))
        assertTrue(set.takeWaiting().first.isEmpty())
        assertEquals(listOf(study), set.answer("2", study)!!.joined)
    }

    @Test
    fun `only this room joins, then every other room stops`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        assertTrue(set.only(office).isEmpty())
        assertEquals(listOf(kitchen, study), set.playing)
        set.send("2")
        val answer = set.answer("2", office)!!
        // The room leading the cast stops last, so core never hands it the lead in between.
        assertEquals(listOf(study.ip, kitchen.ip), answer.stops)
        assertEquals(listOf(office), set.playing)
    }

    @Test
    fun `only this room stops the leading room last, wherever it is`() {
        val set = asked(kitchen, study, office)
        set.answer("1", kitchen, study, office)
        assertEquals(listOf(study.ip, kitchen.ip), set.only(office))
        assertEquals(listOf(office), set.choice)
    }

    @Test
    fun `a room added after a move was asked for stays once it lands`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.add(listOf(office))
        set.send("3")
        assertEquals(listOf(kitchen.ip), set.answer("2", study)!!.stops)
        assertEquals(listOf(office), set.answer("3", office)!!.joined)
        assertEquals(listOf(study, office), set.playing)
        assertEquals(listOf(study, office), set.choice)
    }

    @Test
    fun `the choice follows adds, removals and failed joins`() {
        val set = asked(kitchen, study)
        assertEquals(listOf(kitchen, study), set.choice)
        set.answer("1", kitchen)
        assertEquals(listOf(kitchen), set.choice)
        set.add(listOf(office))
        set.send("2")
        set.answer("2", office)
        set.remove(kitchen)
        assertEquals(listOf(office), set.choice)
    }

    @Test
    fun `a room that stops by itself stays in the choice`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a room that did not join and plays after all is chosen again`() {
        // Refused as the cast starts, then when asked for again.
        val set = asked(kitchen, study)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        set.answer("2")
        assertEquals(listOf(kitchen), set.choice)
        assertTrue(set.joined(study))
        assertEquals(listOf(kitchen, study), set.playing)
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a room that did not join and was then removed is not chosen when it plays after all`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen)
        // It is not in the cast, so nothing is to stop.
        assertNull(set.remove(study))
        set.joined(study)
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `the room of a move that failed is chosen beside the others when it plays after all`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.answer("2")
        set.joined(study)
        assertEquals(listOf(kitchen, study), set.playing)
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a move also leaves a room that had not joined when it was asked for`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen)
        set.only(office)
        set.send("2")
        // It plays after all before the move lands: the user has asked to leave it.
        set.joined(study)
        assertEquals(listOf(office), set.choice)
        assertEquals(listOf(study.ip, kitchen.ip), set.answer("2", office)!!.stops)
        assertEquals(listOf(office), set.choice)
    }

    @Test
    fun `a room that did not join is not chosen when it plays after a move has left it`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen)
        set.only(office)
        set.send("2")
        set.answer("2", office)
        set.joined(study)
        assertEquals(listOf(office), set.choice)
    }

    @Test
    fun `a move that failed chooses a room that joined late while it was pending`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen)
        set.only(office)
        set.send("2")
        set.joined(study)
        set.answer("2")
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a move that failed keeps a room that had not joined when it was asked for`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen)
        set.only(office)
        set.send("2")
        set.answer("2")
        set.joined(study)
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a move whose room did not join leaves the choice to the rooms that play`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(office)
        assertEquals(listOf(office), set.choice)
        set.send("2")
        set.answer("2")
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a room added after a move that failed joins the rooms that play in the choice`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.answer("2")
        set.add(listOf(office))
        assertEquals(listOf(kitchen, office), set.choice)
    }

    @Test
    fun `a move that failed keeps a room that had stopped by itself in the choice`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        set.only(office)
        set.send("2")
        assertEquals(listOf(office), set.choice)
        set.answer("2")
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a move that failed keeps a room that stopped by itself while it was pending in the choice`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.only(office)
        set.send("2")
        set.left(study.ip)
        set.answer("2")
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a move that failed puts the rooms from before it ahead of one added since`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(kitchen.ip)
        set.only(office)
        set.send("2")
        set.add(listOf(den))
        set.send("3")
        assertEquals(listOf(office, den), set.choice)
        set.answer("3", den)
        set.answer("2")
        assertEquals(listOf(kitchen, study, den), set.choice)
    }

    @Test
    fun `a move that failed after replacing another chooses the rooms from before both`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        set.only(office)
        set.send("2")
        set.only(den)
        set.send("3")
        assertEquals(listOf(den), set.choice)
        set.answer("3")
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a replaced move to a room that had stopped by itself leaves it in the choice when the next fails`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        set.only(study)
        set.send("2")
        set.only(den)
        set.send("3")
        set.answer("3")
        assertEquals(listOf(kitchen, study), set.choice)
    }

    @Test
    fun `a move to a room that had stopped by itself, which does not join, leaves it out of the choice`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        set.only(study)
        set.send("2")
        set.answer("2")
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a move that lands leaves the room of one it replaced, though its stop failed`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.only(office)
        set.send("3")
        set.answer("2", study)
        set.stopFailed(study.ip, sessionGone = false)
        assertEquals(listOf(office), set.choice)
        assertEquals(listOf(study.ip, kitchen.ip), set.answer("3", office)!!.stops)
        assertEquals(listOf(office), set.choice)
    }

    @Test
    fun `a replaced move to a room that did not join leaves it out of the choice when the next fails`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        set.only(study)
        set.only(office)
        set.send("3")
        set.answer("2")
        set.answer("3")
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a room added in the Sonos app during a move stays once it lands, though it had played before`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        set.only(office)
        set.send("2")
        set.joined(study)
        assertEquals(listOf(kitchen.ip), set.answer("2", office)!!.stops)
        assertEquals(listOf(study, office), set.playing)
        assertEquals(listOf(office), set.choice)
    }

    @Test
    fun `removing the room of a pending move chooses the rooms from before it again`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.left(study.ip)
        set.only(office)
        set.send("2")
        set.remove(office)
        set.add(listOf(den))
        assertEquals(listOf(kitchen, study, den), set.choice)
    }

    @Test
    fun `a move that failed does not choose a room added in the Sonos app`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.joined(office)
        set.only(study)
        set.send("2")
        set.answer("2")
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a joining room keeps its start level until it answers`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study), mapOf("S" to 12))
        set.send("2")
        assertEquals(mapOf("S" to 12), set.now().joinLevels)
        set.answer("2", study)
        assertTrue(set.now().joinLevels.isEmpty())
    }

    @Test
    fun `a room whose stop failed plays again`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        set.remove(study)
        assertEquals(listOf(kitchen), set.choice)
        assertEquals(study, set.stopFailed(study.ip, sessionGone = false))
        assertEquals(listOf(kitchen, study), set.playing)
        assertEquals(listOf(kitchen, study), set.choice)
        // Only once: the stop is no longer pending.
        assertNull(set.stopFailed(study.ip, sessionGone = false))
    }

    @Test
    fun `a move back to a room whose stop failed stops the others`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.answer("2", study)
        set.only(kitchen)
        set.send("3")
        // It never stopped, so it plays before its call is answered.
        set.stopFailed(kitchen.ip, sessionGone = false)
        assertEquals(listOf(study, kitchen), set.playing)
        val answer = set.answer("3", kitchen)!!
        assertEquals(listOf(kitchen), answer.joined)
        assertEquals(listOf(study.ip), answer.stops)
        assertEquals(listOf(kitchen), set.playing)
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a room added in the Sonos app and then moved to is chosen when its stop fails`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.joined(office)
        assertEquals(listOf(kitchen.ip), set.only(office))
        set.only(den)
        set.send("2")
        set.answer("2", den)
        set.stopFailed(office.ip, sessionGone = false)
        assertEquals(listOf(den, office), set.playing)
        assertEquals(listOf(den, office), set.choice)
    }

    @Test
    fun `a stop core confirmed, or one for a room it had no session for, does not come back`() {
        val set = asked(kitchen, study, office)
        set.answer("1", kitchen, study, office)
        set.remove(study)
        assertNull(set.left(study.ip))
        assertNull(set.stopFailed(study.ip, sessionGone = false))
        set.remove(office)
        assertNull(set.stopFailed(office.ip, sessionGone = true))
        assertEquals(listOf(kitchen), set.playing)
        // A room this set never stopped is not taken.
        assertNull(set.stopFailed("10.0.0.99", sessionGone = false))
    }

    @Test
    fun `only a room that already plays stops the others at once`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        assertEquals(listOf(kitchen.ip), set.only(study))
        assertEquals(listOf(study), set.playing)
    }

    @Test
    fun `only a room that does not play keeps the others`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        val answer = set.answer("2")!!
        assertEquals(listOf(study), answer.failed)
        assertTrue(answer.stops.isEmpty())
        assertEquals(listOf(kitchen), set.playing)
    }

    @Test
    fun `a move a newer one replaced stops its room once it plays`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.only(office)
        set.send("3")
        assertEquals(listOf(office), set.joining)
        // The replaced move's room joins after all: nothing else would stop it.
        assertEquals(listOf(study.ip), set.answer("2", study)!!.stops)
        assertEquals(listOf(kitchen), set.playing)
        assertEquals(listOf(kitchen.ip), set.answer("3", office)!!.stops)
        assertEquals(listOf(office), set.playing)
    }

    @Test
    fun `a move a newer one replaced is still stopped when the newer one fails`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.only(office)
        set.send("3")
        set.answer("3")
        assertEquals(listOf(study.ip), set.answer("2", study)!!.stops)
        assertEquals(listOf(kitchen), set.playing)
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a move back to a room being stopped keeps it`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.only(study)
        set.send("2")
        set.only(office)
        set.only(study)
        set.send("3")
        val answer = set.answer("2", study)!!
        assertEquals(listOf(kitchen.ip), answer.stops)
        assertEquals(listOf(study), set.playing)
    }

    @Test
    fun `only this room drops the other rooms still joining`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        set.add(listOf(study))
        set.send("2")
        set.only(office)
        set.send("3")
        set.answer("3", office)
        assertEquals(listOf(office), set.playing)
        assertEquals(listOf(study.ip), set.answer("2", study)!!.stops)
        assertEquals(listOf(office), set.playing)
    }

    @Test
    fun `a room core says stopped leaves the set`() {
        val set = asked(kitchen, study)
        set.answer("1", kitchen, study)
        assertEquals(study, set.left(study.ip))
        assertNull(set.left(study.ip))
        assertEquals(listOf(kitchen), set.playing)
    }

    @Test
    fun `a room added on the Sonos side plays, is not chosen, and can be removed`() {
        val set = asked(kitchen)
        set.answer("1", kitchen)
        assertTrue(set.joined(office))
        assertFalse(set.joined(office))
        assertEquals(listOf(kitchen, office), set.playing)
        assertEquals(listOf(kitchen), set.choice)
        assertEquals(listOf(office.ip), set.remove(office))
        assertFalse(set.joined(office)) // Being stopped.
        assertEquals(listOf(kitchen), set.playing)
        assertEquals(office, set.stopFailed(office.ip, sessionGone = false))
        assertEquals(listOf(kitchen), set.choice)
    }

    @Test
    fun `a room asked for joins with its answer, not before`() {
        val set = asked(kitchen, study)
        assertTrue(set.knows(study.ip))
        assertFalse(set.knows(office.ip))
        assertFalse(set.joined(study))
        assertEquals(listOf(kitchen, study), set.joining)
        assertEquals(listOf(study), set.answer("1", study)!!.joined)
    }
}
