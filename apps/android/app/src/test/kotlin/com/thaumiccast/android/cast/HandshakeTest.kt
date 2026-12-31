package com.thaumiccast.android.cast

import org.junit.Assert.assertEquals
import org.junit.Test

class HandshakeTest {
    private val pcm = mapOf(
        "codec" to "pcm",
        "sampleRate" to 48_000,
        "channels" to 2,
        "bitsPerSample" to 16,
        "bitrate" to 0,
        "frameSizeSamples" to 960,
    )

    @Test
    fun `the handshake says what the capture is, and asks for low delay only when it is on`() {
        assertEquals(mapOf("encoderConfig" to pcm), plain(handshakePayload(lowDelay = false)))
        assertEquals(mapOf("encoderConfig" to pcm + ("lowDelay" to true)), plain(handshakePayload(lowDelay = true)))
    }
}
