package app.lunavo.android.ui

import kotlin.math.min
import kotlin.math.sqrt

internal data class WaveLayout(val width: Float, val height: Float, val satelliteW: Float, val satelliteH: Float,
                               val offset: Float, val core: Float, val orbit: Boolean)

/** Safe-space version of the iOS diagonal orbit. Narrow windows and large text use a regular grid. */
internal fun waveLayout(width: Float, fontScale: Float = 1f): WaveLayout {
    val w = width.coerceIn(1f, 420f)
    val h = min(w, 340f)
    val sw = if (w < 340f) 86f else 104f
    val sh = if (w < 340f) 64f else 72f
    val d = min((w - sw) / 2f - 8f, (h - sh) / 2f - 8f).coerceAtLeast(0f)
    val r = d * sqrt(2f)
    val core = minOf(.64f * w, 2f * (r - .67f * sw - 8f), 2f * (d - sh / 2f - 4f)).coerceAtLeast(0f)
    val orbit = core >= 72f && fontScale <= 1.15f
    return WaveLayout(w, h, sw, sh, d, core, orbit)
}
