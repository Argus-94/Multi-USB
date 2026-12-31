package io.github.windusb.usb

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbEndpoint
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import io.github.windusb.core.Core
import io.github.windusb.OperationLog
import java.io.IOException

const val ACTION_USB_PERMISSION = "io.github.windusb.USB_PERMISSION"

/** A USB mass storage (SCSI, bulk-only) interface we can drive from Rust. */
data class UsbDrive(
    val device: UsbDevice,
    val iface: UsbInterface,
    val epIn: UsbEndpoint,
    val epOut: UsbEndpoint,
) {
    val key: String get() = device.deviceName
    val label: String
        get() = listOfNotNull(device.manufacturerName, device.productName)
            .joinToString(" ").trim().ifEmpty { device.deviceName }
}

internal data class UsbReleaseResult(
    val interfaceReleased: Boolean,
    val connectionClosed: Boolean,
    val releaseException: String? = null,
    val closeException: String? = null,
) {
    val confirmed: Boolean get() = interfaceReleased && connectionClosed
}

internal fun closeUsbConnection(
    releaseInterface: () -> Boolean,
    closeConnection: () -> Unit,
): UsbReleaseResult {
    var released = false
    var releaseException: String? = null
    try {
        released = releaseInterface()
    } catch (error: Exception) {
        releaseException = error.javaClass.simpleName
    }

    var closed = false
    var closeException: String? = null
    try {
        closeConnection()
        closed = true
    } catch (error: Exception) {
        closeException = error.javaClass.simpleName
    }
    return UsbReleaseResult(released, closed, releaseException, closeException)
}

/** An open, claimed drive. Close it to release the interface. */
class OpenDrive(private val conn: UsbDeviceConnection, val drive: UsbDrive) : AutoCloseable {
    private var lastCloseResult: UsbReleaseResult? = null
    val fd: Int get() = conn.fileDescriptor

    /** Close once successfully; failed connection closes remain retryable by DriveHold. */
    @Synchronized
    internal fun releaseAndCloseResult(): UsbReleaseResult {
        lastCloseResult?.takeIf { it.connectionClosed }?.let { return it }
        val result = closeUsbConnection(
            releaseInterface = { conn.releaseInterface(drive.iface) },
            closeConnection = { conn.close() },
        )
        if (result.connectionClosed) lastCloseResult = result
        result.releaseException?.let {
            OperationLog.warning("USB interface release threw $it before the connection close attempt")
        }
        result.closeException?.let { OperationLog.error("USB connection close threw $it") }
        return result
    }

    fun closeAndReport(): Boolean = releaseAndCloseResult().confirmed

    override fun close() {
        if (!releaseAndCloseResult().confirmed) {
            OperationLog.warning("USB interface release or connection close was not confirmed")
        }
    }
}

fun UsbManager.findDrives(): List<UsbDrive> = deviceList.values.mapNotNull { dev ->
    (0 until dev.interfaceCount).asSequence().map { dev.getInterface(it) }.firstNotNullOfOrNull { i ->
        if (i.interfaceClass != UsbConstants.USB_CLASS_MASS_STORAGE ||
            i.interfaceSubclass != 6 || i.interfaceProtocol != 0x50
        ) return@firstNotNullOfOrNull null
        val eps = (0 until i.endpointCount).map { i.getEndpoint(it) }
            .filter { it.type == UsbConstants.USB_ENDPOINT_XFER_BULK }
        val inEp = eps.firstOrNull { it.direction == UsbConstants.USB_DIR_IN }
        val outEp = eps.firstOrNull { it.direction == UsbConstants.USB_DIR_OUT }
        if (inEp != null && outEp != null) UsbDrive(dev, i, inEp, outEp) else null
    }
}

fun UsbManager.requestDrivePermission(context: Context, drive: UsbDrive) {
    val intent = Intent(ACTION_USB_PERMISSION).setPackage(context.packageName)
    val pi = PendingIntent.getBroadcast(
        context, 0, intent, PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
    requestPermission(drive.device, pi)
}

/**
 * Opens the device and claims its interface. `force = true` detaches the
 * kernel's own usb-storage driver if it had the stick (Android may have mounted it).
 */
fun UsbManager.openDrive(drive: UsbDrive): OpenDrive {
    val conn = openDevice(drive.device) ?: throw IOException("Cannot open USB device")
    if (!conn.claimInterface(drive.iface, true)) {
        conn.close()
        throw IOException("Cannot claim USB interface")
    }
    return OpenDrive(conn, drive)
}

data class DriveInfo(val name: String, val sizeBytes: Long)

/** Asks the drive itself (SCSI INQUIRY + READ CAPACITY, in Rust) what it is. */
fun UsbManager.probe(drive: UsbDrive): DriveInfo = UsbDriveAccess.withExclusive {
    if (DriveHold.holds(drive.key, drive.device.deviceId)) {
        throw IOException("USB connection is held until the device is detached")
    }
    openDrive(drive).use { d ->
        val r = Core.probeDrive(d.fd, drive.iface.id, drive.epIn.address, drive.epOut.address)
        val (name, size) = r.split('|', limit = 2)
        DriveInfo(name.ifBlank { drive.label }, size.toLong())
    }
}

fun formatSize(bytes: Long): String {
    val gb = bytes / 1e9
    return if (gb >= 1) "%.1f GB".format(gb) else "%.0f MB".format(bytes / 1e6)
}
