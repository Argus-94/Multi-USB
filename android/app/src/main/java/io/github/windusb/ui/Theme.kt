package io.github.windusb.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val Light = lightColorScheme(
    primary = Color(0xFF825B00), onPrimary = Color.White,
    primaryContainer = Color(0xFFFFDFA0), onPrimaryContainer = Color(0xFF2A1800),
    secondary = Color(0xFF705B3A), onSecondary = Color.White,
    secondaryContainer = Color(0xFFF8E0B5), onSecondaryContainer = Color(0xFF281A04),
    background = Color(0xFFFFFBF4), onBackground = Color(0xFF1F1B13),
    surface = Color(0xFFFFFBF4), onSurface = Color(0xFF1F1B13),
    surfaceVariant = Color(0xFFEFE2C9), onSurfaceVariant = Color(0xFF4E4639),
    outline = Color(0xFF7E7668),
)
private val Dark = darkColorScheme(
    primary = Color(0xFFF2C46D), onPrimary = Color(0xFF402D00),
    primaryContainer = Color(0xFF614500), onPrimaryContainer = Color(0xFFFFDFA0),
    secondary = Color(0xFFDBC28F), onSecondary = Color(0xFF3B2F16),
    secondaryContainer = Color(0xFF524522), onSecondaryContainer = Color(0xFFF8E0B5),
    background = Color(0xFF17130D), onBackground = Color(0xFFEAE1D2),
    surface = Color(0xFF17130D), onSurface = Color(0xFFEAE1D2),
    surfaceVariant = Color(0xFF4E4639), onSurfaceVariant = Color(0xFFD2C5B1),
    outline = Color(0xFF998E7C),
)

/** Fixed branded colors keep the app recognizable while preserving readable contrast. */
@Composable
fun WindUsbTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val scheme = if (dark) Dark else Light
    MaterialTheme(colorScheme = scheme, content = content)
}
