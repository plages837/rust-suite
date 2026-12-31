package com.rustremote.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object RrColors {
    val Bg = Color(0xFF0B1019)
    val Card = Color(0xFF141C2B)
    val CardAlt = Color(0xFF1C263A)
    val Primary = Color(0xFF5470FF)
    val Accent = Color(0xFF7AA2FF)
    val Green = Color(0xFF22C55E)
    val Amber = Color(0xFFF59E0B)
    val Red = Color(0xFFEF4444)
    val TextPrimary = Color(0xFFF1F5FB)
    val TextMuted = Color(0xFF94A3B8)
    val Border = Color(0x1AFFFFFF)
}

private val DarkScheme = darkColorScheme(
    primary = RrColors.Primary,
    onPrimary = Color.White,
    secondary = RrColors.Accent,
    background = RrColors.Bg,
    onBackground = RrColors.TextPrimary,
    surface = RrColors.Card,
    onSurface = RrColors.TextPrimary,
    surfaceVariant = RrColors.CardAlt,
    onSurfaceVariant = RrColors.TextMuted,
    error = RrColors.Red,
)

@Composable
fun RustRemoteTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkScheme,
        content = content,
    )
}
