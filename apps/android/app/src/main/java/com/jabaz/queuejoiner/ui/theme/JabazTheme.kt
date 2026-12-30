package com.jabaz.queuejoiner.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

object JabazColors {
    val Obsidian = Color(0xFF06050A)
    val DeepViolet = Color(0xFF130B26)
    val GlassSurface = Color(0xCC160D2D)
    val GlassElevated = Color(0xE6201340)
    val GlassBorder = Color(0x38C084FC)
    val CyanBorder = Color(0x5522D3EE)

    val NeonPurple = Color(0xFFA855F7)
    val SoftPurple = Color(0xFFC084FC)
    val ElectricCyan = Color(0xFF22D3EE)
    val DeepCyan = Color(0xFF06B6D4)

    val StatusOpen = Color(0xFF10B981)
    val StatusWarn = Color(0xFFF59E0B)
    val StatusDanger = Color(0xFFF43F5E)
    val TextPrimary = Color(0xFFF6F3FF)
    val TextSecondary = Color(0xFFB6ADD1)
    val TextMuted = Color(0xFF8177A0)
}

private val JabazDarkColorScheme = darkColorScheme(
    primary = JabazColors.NeonPurple,
    onPrimary = Color.White,
    secondary = JabazColors.ElectricCyan,
    onSecondary = JabazColors.Obsidian,
    tertiary = JabazColors.SoftPurple,
    background = JabazColors.Obsidian,
    onBackground = JabazColors.TextPrimary,
    surface = JabazColors.DeepViolet,
    onSurface = JabazColors.TextPrimary,
    surfaceVariant = JabazColors.GlassElevated,
    onSurfaceVariant = JabazColors.TextSecondary,
    error = JabazColors.StatusDanger,
    outline = JabazColors.GlassBorder
)

private val JabazTypography = Typography(
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 24.sp,
        letterSpacing = (-0.3).sp
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 19.sp
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontSize = 14.sp,
        lineHeight = 20.sp
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.Monospace,
        fontWeight = FontWeight.SemiBold,
        fontSize = 11.5.sp,
        letterSpacing = 0.6.sp
    )
)

@Composable
fun JabazTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = JabazDarkColorScheme,
        typography = JabazTypography,
        content = content
    )
}
