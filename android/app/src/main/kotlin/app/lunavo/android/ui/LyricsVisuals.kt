package app.lunavo.android.ui

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

internal data class LyricsVisuals(
    val veil: Float,
    val active: Color,
    val currentWord: Color,
    val upcoming: Color,
    val past: Color,
    val bar: Color,
)

internal fun lyricContrast(a: Color, b: Color): Float {
    val x = a.luminance()
    val y = b.luminance()
    return (max(x, y) + .05f) / (min(x, y) + .05f)
}

/** Account for even a pure white/black cover under the veil. Keep the existing cover tint when possible. */
internal fun lyricsVisuals(colors: ColorScheme, dark: Boolean): LyricsVisuals {
    val worstCover = if (dark) Color.White else Color.Black
    var veil = if (dark) .78f else .72f
    fun worst() = colors.surface.copy(alpha = veil).compositeOver(worstCover)
    val sourceInk = colors.onSurface
    val primary = colors.primary
    val accentDifference = maxOf(abs(primary.red - sourceInk.red), abs(primary.green - sourceInk.green), abs(primary.blue - sourceInk.blue))
    val monochrome = accentDifference < .12f
    // Keep the actual theme hue instead of bleaching a colorful primary into foreground ink.
    // Increase only the lyrics veil and never chase a contrast the original primary cannot achieve.
    val accentFloor = if (monochrome) 0f else min(7.25f, lyricContrast(primary, colors.surface) * .86f)
    while (veil < 1f && (lyricContrast(sourceInk, worst()) < 8.5f || lyricContrast(primary, worst()) < accentFloor))
        veil = min(1f, veil + .02f)
    val bg = worst()
    val active = if (lyricContrast(sourceInk, bg) >= 8.5f) sourceInk else if (dark) Color.White else Color.Black

    // Find the least amount of the high-contrast ink needed to meet the role's contrast floor.
    // Opaque colors are essential: translucent gray can disappear on bright/dark artwork.
    fun legible(from: Color, floor: Float): Color {
        if (lyricContrast(from, bg) >= floor) return from
        var lo = 0f
        var hi = 1f
        repeat(12) {
            val t = (lo + hi) / 2f
            if (lyricContrast(lerp(from, active, t), bg) >= floor) hi = t else lo = t
        }
        // Keep a small margin for conversion from floating-point color to rendered RGB.
        return lerp(from, active, min(1f, hi + .015f))
    }
    // Only the original palette's near-identical primary should become an intermediate shade.
    val currentWord = if (monochrome) legible(colors.surface, 7.25f) else legible(primary, 7.25f)
    return LyricsVisuals(
        veil = veil,
        active = active,
        currentWord = currentWord,
        upcoming = legible(colors.surface, 6f),
        past = legible(colors.surface, 4.65f),
        bar = legible(colors.primary, 3f),
    )
}

@Composable
internal fun rememberLyricsVisuals(): LyricsVisuals {
    val colors = MaterialTheme.colorScheme
    val dark = LocalTheme.current.dark
    return remember(colors, dark) { lyricsVisuals(colors, dark) }
}


internal enum class LyricWordPhase { Upcoming, Current, Completed }

/** Use actual word boundaries; line-only providers already interpolate words during parsing. */
internal fun lyricWordPhase(position: Float, start: Float, end: Float): LyricWordPhase = when {
    position < start -> LyricWordPhase.Upcoming
    position >= end -> LyricWordPhase.Completed
    else -> LyricWordPhase.Current
}
