package io.github.windusb.usb

import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UsbDriveAccessTest {
    @Test
    fun releaseFalseStillClosesConnectionAndIsNotReportedAsConfirmed() {
        val calls = mutableListOf<String>()

        val result = closeUsbConnection(
            releaseInterface = { calls += "release"; false },
            closeConnection = { calls += "close" },
        )

        assertEquals(listOf("release", "close"), calls)
        assertFalse(result.interfaceReleased)
        assertTrue(result.connectionClosed)
        assertFalse(result.confirmed)
    }

    @Test
    fun releaseExceptionStillAttemptsConnectionClose() {
        var closed = false

        val result = closeUsbConnection(
            releaseInterface = { throw IllegalStateException("private details") },
            closeConnection = { closed = true },
        )

        assertEquals("IllegalStateException", result.releaseException)
        assertFalse(result.interfaceReleased)
        assertTrue(closed)
        assertTrue(result.connectionClosed)
        assertFalse(result.confirmed)
    }

    @Test
    fun closeFailureIsNotReportedAsConfirmed() {
        val result = closeUsbConnection(
            releaseInterface = { true },
            closeConnection = { throw IllegalStateException("close failed") },
        )

        assertTrue(result.interfaceReleased)
        assertFalse(result.connectionClosed)
        assertEquals("IllegalStateException", result.closeException)
        assertFalse(result.confirmed)
    }

    @Test
    fun probeAndFlashCannotClaimUsbConcurrently() {
        val pool = Executors.newFixedThreadPool(2)
        val ready = CountDownLatch(2)
        val start = CountDownLatch(1)
        val active = AtomicInteger()
        val maximumActive = AtomicInteger()
        try {
            val tasks = (0..1).map {
                pool.submit {
                    ready.countDown()
                    check(start.await(2, TimeUnit.SECONDS))
                    UsbDriveAccess.withExclusive {
                        val current = active.incrementAndGet()
                        maximumActive.updateAndGet { old -> maxOf(old, current) }
                        try {
                            Thread.sleep(30)
                        } finally {
                            active.decrementAndGet()
                        }
                    }
                }
            }
            assertTrue(ready.await(2, TimeUnit.SECONDS))
            start.countDown()
            tasks.forEach { it.get(2, TimeUnit.SECONDS) }
            assertEquals(1, maximumActive.get())
        } finally {
            pool.shutdownNow()
        }
    }
}
