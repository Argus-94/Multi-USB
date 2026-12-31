package io.github.windusb

import android.Manifest
import android.os.Build
import android.os.Bundle
import android.content.pm.PackageManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import io.github.windusb.OperationLog
import io.github.windusb.ui.WindUsbApp
import io.github.windusb.ui.WindUsbTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        super.onCreate(savedInstanceState)
        OperationLog.initialize(applicationContext, BuildConfig.VERSION_NAME, Build.VERSION.SDK_INT)
        OperationLog.info("main activity created")
        enableEdgeToEdge()
        // Notifications are optional; ask only after the user confirms a write operation.
        val requestNotifications = if (Build.VERSION.SDK_INT >= 33) {
            registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                OperationLog.info("notification permission result: granted=$granted")
            }
        } else null
        FlashState.init(this)
        if (BuildConfig.DEBUG) showDemo(intent.getStringExtra("demo"))
        setContent {
            WindUsbTheme {
                WindUsbApp(
                    onExit = { finishAndRemoveTask() },
                    onNotificationPermissionNeeded = {
                        if (Build.VERSION.SDK_INT >= 33 &&
                            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                        ) {
                            requestNotifications?.launch(Manifest.permission.POST_NOTIFICATIONS)
                        }
                    },
                )
            }
        }
    }

    /**
     * Debug builds only: show a flash state without touching a drive, for UI work.
     *   adb shell am start -n io.github.windusb/.MainActivity --es demo running|done|failed
     */
    private fun showDemo(which: String?) {
        FlashState.set(
            when (which) {
                "running" -> FlashStatus.Running(
                    "Writing install image: 3420 / 7778 MB", 0.58f, 3,
                    System.currentTimeMillis() - 154_000,
                )
                "busy" -> FlashStatus.Running("Finishing writes, please don't unplug...", -1f, 4)
                "done" -> FlashStatus.Done("SanDisk 3.2Gen1 (123.0 GB)", "Windows11_Client_x64_en-us_26300_9457.iso", 288_000, true)
                "failed" -> FlashStatus.Failed("Drive removed or error while writing install image.")
                else -> return
            },
        )
    }
}
