package io.github.windusb.usb

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UsbDriveIdentityTest {
    @Test
    fun matchesOnlyTheConfirmedDeviceAtTheConfirmedPath() {
        val selected = UsbDriveIdentity("/dev/bus/usb/001/002", 17)

        assertTrue(selected.matches("/dev/bus/usb/001/002", 17))
        assertFalse(selected.matches("/dev/bus/usb/001/002", 18))
        assertFalse(selected.matches("/dev/bus/usb/001/003", 17))
    }
}
