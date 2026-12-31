package io.github.windusb.core

import android.os.LocaleList

/**
 * Progress from the Rust writer. `fraction` < 0 means "busy, no percentage".
 * `stage`: 0 format/prepare, 1 boot files/copy, 2 install/verify, 3 finish, 4 DD write, -1 unknown.
 */
fun interface FlashListener {
    fun onProgress(text: String, fraction: Double, stage: Int)
}

/**
 * The Rust core (android/core, libwindusb.so). It does all the real work:
 * USB mass storage, hybrid MBR/ESP partitioning, FAT32, ISO reading, WIM splitting and translations.
 */
object Core {
    init {
        System.loadLibrary("windusb")
        setLanguage(LocaleList.getDefault().toLanguageTags())
    }

    external fun setLanguage(tags: String)

    /** Translate a UI string (msgids are the desktop app's English strings). */
    external fun tr(msgid: String): String

    /** Translate an already-filled message, e.g. "Writing install image: 12 / 4500 MB". */
    external fun trMsg(text: String): String

    external fun version(): String
    external fun licenseText(): String
    external fun paypalUrl(): String
    external fun pixCode(): String

    /** QR modules row by row (1 = dark); side length is sqrt(size). */
    external fun qrModules(text: String): ByteArray

    /**
     * What the ISO is: "W\t1" Windows 11 (or unknown version), "W\t0" older Windows,
     * "E\t<reason>" not usable. Takes ownership of [fd].
     */
    external fun checkIso(fd: Int): String

    /** "Vendor Product|bytes". Throws IOException if the drive does not answer. */
    external fun probeDrive(usbFd: Int, iface: Int, epIn: Int, epOut: Int): String

    /**
     * Runs the whole job on the calling thread. null on success, else the
     * translated error. Takes ownership of [isoFd]; [usbFd] stays owned by the caller.
     */
    external fun flash(
        usbFd: Int, iface: Int, epIn: Int, epOut: Int,
        driveName: String, isoFd: Int,
        /** Bypass Windows 11 requirements (autounattend.xml). */
        bypass: Boolean,
        listener: FlashListener,
    ): String?

    /** Writes several boot images using the separate Ventoy-compatible layout; native code owns all image and asset fds. */
    external fun multiboot(
        usbFd: Int, iface: Int, epIn: Int, epOut: Int,
        driveName: String, imageFds: IntArray, imageNames: Array<String>,
        bootFd: Int, coreFd: Int, efiFd: Int, listener: FlashListener,
    ): String?

    external fun cancel()
    external fun resetCancel()
}

/** Shorthands used by the UI. */
fun t(msgid: String): String = Core.tr(msgid).replace("_", "")

fun tf(msgid: String, vararg args: String): String {
    var out = Core.tr(msgid)
    for (a in args) out = out.replaceFirst("{}", a)
    return out
}
