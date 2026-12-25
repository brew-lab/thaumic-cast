package com.thaumiccast.android.cast

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PhoneMuteTest {
    private class FakeSound(override var muted: Boolean = false, override var owed: Boolean = false) : MediaSound {
        var refuses = false
        val asked = mutableListOf<Boolean>()

        override fun ask(mute: Boolean) {
            asked += mute
            if (mute) assertTrue("the mute is noted before it is asked for", owed)
            if (!refuses) muted = mute
        }
    }

    @Test
    fun `a cast mutes the phone and its end gives the sound back`() {
        val sound = FakeSound()
        val mute = PhoneMute(sound)
        mute.mute()
        assertTrue(sound.muted)
        mute.putBack()
        assertFalse(sound.muted)
        assertFalse(sound.owed)
    }

    @Test
    fun `a phone the user had muted stays muted`() {
        val sound = FakeSound(muted = true)
        val mute = PhoneMute(sound)
        mute.mute()
        mute.putBack()
        assertTrue(sound.muted)
        assertEquals(emptyList<Boolean>(), sound.asked)
    }

    @Test
    fun `a phone turned up during the cast is left as it is`() {
        val sound = FakeSound()
        val mute = PhoneMute(sound)
        mute.mute()
        sound.muted = false
        mute.putBack()
        assertEquals(listOf(true), sound.asked)
        assertFalse(sound.owed)
    }

    @Test
    fun `a mute of the user's own during the cast outlives it`() {
        val sound = FakeSound()
        val mute = PhoneMute(sound)
        mute.mute()
        mute.changed()
        assertTrue("our own mute is still ours", sound.owed)
        sound.muted = false
        mute.changed()
        sound.muted = true
        mute.changed()
        mute.putBack()
        assertTrue(sound.muted)
    }

    @Test
    fun `a mute left by a run that ended early is undone by the next`() {
        val sound = FakeSound(muted = true, owed = true)
        PhoneMute(sound).putBack()
        assertFalse(sound.muted)
        assertFalse(sound.owed)
    }

    @Test
    fun `a refused mute is not owed`() {
        val sound = FakeSound().apply { refuses = true }
        PhoneMute(sound).mute()
        assertFalse(sound.owed)
    }

    @Test
    fun `a refused unmute is tried again`() {
        val sound = FakeSound()
        val mute = PhoneMute(sound)
        mute.mute()
        sound.refuses = true
        mute.putBack()
        assertTrue(sound.owed)
        sound.refuses = false
        mute.putBack()
        assertFalse(sound.muted)
        assertFalse(sound.owed)
    }
}
