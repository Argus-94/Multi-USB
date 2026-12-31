package io.github.windusb.usb

import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * USB interface claims are exclusive within the app. A drive probe and a flash
 * must never concurrently detach or claim Android's usb-storage interface.
 */
object UsbDriveAccess {
    private val lock = ReentrantLock(true)

    fun <T> withExclusive(action: () -> T): T = lock.withLock(action)
}
