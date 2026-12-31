package io.github.windusb.usb

/** Identity captured at confirmation and checked again immediately before opening a drive. */
internal data class UsbDriveIdentity(val deviceName: String, val deviceId: Int) {
    fun matches(currentDeviceName: String, currentDeviceId: Int): Boolean =
        deviceName == currentDeviceName && deviceId == currentDeviceId
}
