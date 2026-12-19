package com.thaumiccast.android.cast

import java.util.concurrent.Executor
import org.junit.Assert.assertEquals
import org.junit.Test

class CastStepsTest {
    /** A thread's queue, run by hand, that notes each task's name as it runs. */
    private class Queue(private val log: MutableList<String>, private val name: String) : Executor {
        private val tasks = ArrayDeque<Runnable>()

        override fun execute(task: Runnable) {
            tasks.addLast(task)
        }

        fun runAll() {
            while (tasks.isNotEmpty()) tasks.removeFirst().run()
        }

        fun note(what: String) {
            log += "$name: $what"
        }
    }

    private val log = mutableListOf<String>()
    private val main = Queue(log, "main")
    private val control = Queue(log, "control")
    private val steps = CastSteps(main, control)

    private fun start(name: String) = steps.start { control.note("$name work"); { main.note("$name started") } }

    private fun stop(name: String) =
        steps.stop({ control.note("$name teardown") }) { latest -> main.note("$name finish, latest=$latest") }

    @Test
    fun `a stop returns before its teardown, which runs on the control thread, then finishes on main`() {
        stop("stop")
        assertEquals(emptyList<String>(), log)
        control.runAll()
        main.runAll()
        assertEquals(listOf("control: stop teardown", "main: stop finish, latest=true"), log)
    }

    @Test
    fun `a start's work runs on the control thread, then what it returns runs on main`() {
        start("start")
        assertEquals(emptyList<String>(), log)
        control.runAll()
        main.runAll()
        assertEquals(listOf("control: start work", "main: start started"), log)
    }

    @Test
    fun `a start after a stop waits for its teardown, and the stop does not end the new cast's service`() {
        stop("stop")
        start("start")
        control.runAll()
        main.runAll()
        assertEquals(
            listOf(
                "control: stop teardown",
                "control: start work",
                "main: stop finish, latest=false",
                "main: start started",
            ),
            log,
        )
    }

    @Test
    fun `a stop while a start sets up tears down after its work and drops what the start would do next`() {
        start("start")
        stop("stop")
        control.runAll()
        main.runAll()
        assertEquals(
            listOf("control: start work", "control: stop teardown", "main: stop finish, latest=true"),
            log,
        )
    }

    @Test
    fun `a start's work that comes back on main after a stop is dropped`() {
        start("start")
        control.runAll()
        stop("stop")
        main.runAll()
        control.runAll()
        main.runAll()
        assertEquals(
            listOf("control: start work", "control: stop teardown", "main: stop finish, latest=true"),
            log,
        )
    }

    @Test
    fun `of two stops, only the later ends the service, and both release`() {
        stop("first")
        stop("second")
        control.runAll()
        main.runAll()
        assertEquals(
            listOf(
                "control: first teardown",
                "control: second teardown",
                "main: first finish, latest=false",
                "main: second finish, latest=true",
            ),
            log,
        )
    }

    @Test
    fun `the start's work is told its generation, which a stop moves on`() {
        var told = 0
        steps.start { gen -> told = gen; {} }
        control.runAll()
        assertEquals(steps.generation, told)
        stop("stop")
        assertEquals(told + 1, steps.generation)
    }
}
