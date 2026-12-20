package com.thaumiccast.android.motion

import org.junit.Assert.assertEquals
import org.junit.Test

class MainMessageTest {
    @Test
    fun `a frame names Choreographer's handler and callback without hashes`() {
        val line = ">>>>> Dispatching to Handler (android.view.Choreographer\$FrameHandler) {8a7b6c5} " +
            "android.view.Choreographer\$FrameDisplayEventReceiver@1a2b3c: 0"
        assertEquals(
            "handler=android.view.Choreographer\$FrameHandler " +
                "callback=android.view.Choreographer\$FrameDisplayEventReceiver what=0",
            mainMessage(line),
        )
    }

    @Test
    fun `a message with no callback keeps its what`() {
        val line = ">>>>> Dispatching to Handler (android.app.ActivityThread\$H) {c0ffee} null: 159"
        assertEquals("handler=android.app.ActivityThread\$H callback=null what=159", mainMessage(line))
    }

    @Test
    fun `a callback with spaces becomes one word`() {
        val line = ">>>>> Dispatching to Handler (android.os.Handler) {1} " +
            "DispatchedContinuation[Dispatchers.Main, Continuation at a.b.c(SourceFile:12)@ab12]: 0"
        assertEquals(
            "handler=android.os.Handler " +
                "callback=DispatchedContinuation[Dispatchers.Main,_Continuation_at_a.b.c(SourceFile:12)] what=0",
            mainMessage(line),
        )
    }

    @Test
    fun `a line of another shape is kept whole`() {
        assertEquals("raw=something_else", mainMessage("something else"))
    }
}
