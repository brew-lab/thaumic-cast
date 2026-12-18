package com.thaumiccast.android.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class AnnouncementsTest {
    @Test
    fun `a message goes to the polite or the urgent announcer`() {
        val a = Announcements()
        a.say("Kitchen left this cast", urgent = false)
        a.say("No speaker can be reached.", urgent = true)
        assertEquals("Kitchen left this cast", a.polite)
        assertEquals("No speaker can be reached.", a.urgent)
    }

    @Test
    fun `taking a message back clears it, so it is said again when it comes back`() {
        val a = Announcements()
        a.say("No reply", urgent = false)
        a.unsay("No reply", urgent = false)
        assertEquals("", a.polite)
    }

    @Test
    fun `a later message stays when an earlier one goes`() {
        val a = Announcements()
        a.say("First", urgent = false)
        a.say("Second", urgent = false)
        a.unsay("First", urgent = false)
        assertEquals("Second", a.polite)
    }

    @Test
    fun `taking back a polite message leaves the urgent one with the same words`() {
        val a = Announcements()
        a.say("Same", urgent = false)
        a.say("Same", urgent = true)
        a.unsay("Same", urgent = false)
        assertEquals("", a.polite)
        assertEquals("Same", a.urgent)
    }
}
