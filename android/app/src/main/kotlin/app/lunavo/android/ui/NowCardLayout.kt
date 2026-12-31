package app.lunavo.android.ui

import kotlin.math.max
import kotlin.math.min

/** One measured playback panel: padding and internal row spacing are part of its height. */
internal data class FooterSpacing(val vertical: Float, val gap: Float) {
    val total get() = 2f * vertical + gap
}

internal fun footerSpacing(room: Float, seek: Float, transport: Float): FooterSpacing {
    val extra = (room - seek - transport).coerceIn(0f, 20f)
    val vertical = min(8f, extra / 2f)
    return FooterSpacing(vertical, min(4f, extra - 2f * vertical))
}

internal fun footerHorizontalInset(width: Float, extraAction: Boolean = false): Float =
    ((width - if (extraAction) 192f else 144f) / 2f).coerceIn(0f, 12f)

internal fun transportButtonSize(width: Float, height: Float, extraAction: Boolean = false): Float =
    min(height.coerceIn(48f, 64f), (width - if (extraAction) 144f else 96f).coerceAtLeast(48f))

/** Geometry uses measured safe-area body dimensions (header already excluded). */
internal enum class CardVolume { Separate, Inline, Popup }
internal data class NowCardLayout(
    val horizontal: Boolean,
    val width: Float,
    val leftWidth: Float,
    val rightWidth: Float,
    val cover: Float,
    val infoHeight: Float,
    val compactInfo: Boolean,
    val seekHeight: Float,
    val compactSeek: Boolean,
    val transportHeight: Float,
    val volume: CardVolume,
    val gap: Float,
    val footer: FooterSpacing,
    val actionsOnLeft: Boolean = false,
    val actionsOnInfo: Boolean = false,
) {
    val actionWidth get() = if (actionsOnInfo) 48f else if (!horizontal) width else if (actionsOnLeft) leftWidth else rightWidth
    val actionSlots get() = (actionWidth / 48f).toInt().coerceAtLeast(1)
    val volumeHeight get() = if (volume == CardVolume.Separate) 48f else 0f
    val footerHeight get() = seekHeight + transportHeight + footer.total
    val leftUsed get() = infoHeight + cover + (if (cover > 0) gap else 0f) + (if (actionsOnLeft && !actionsOnInfo) 48f + gap else 0f)
    val rightUsed get() = footerHeight + (if (!actionsOnLeft) 48f + gap else 0f) +
        (if (volume == CardVolume.Separate) volumeHeight + gap else 0f)
    val heightUsed get() = if (horizontal) max(leftUsed, rightUsed) else
        infoHeight + gap + (if (cover > 0) cover + gap else 0f) +
            (if (actionsOnInfo) 0f else 48f + gap) + footerHeight +
            (if (volume == CardVolume.Separate) volumeHeight + gap else 0f)
}

internal const val INLINE_VOLUME_MIN_WIDTH = 340f
internal const val FOOTER_COMFORT_SPACE = 20f

/** Never impose a minimum artwork size over measured constraints. Extra space goes to artwork,
 * not touch targets; compact layouts move less common controls into a menu rather than clip them. */
internal fun nowCardLayout(width: Float, height: Float, fontScale: Float = 1f): NowCardLayout {
    val w = width.coerceAtLeast(1f)
    val h = height.coerceAtLeast(0f)
    val fs = fontScale.coerceAtLeast(1f)
    // Reserve the possible badge row even on ordinary tracks: changing the recording must not move art or seek.
    val normalInfo = 76f * fs
    val shortInfo = max(48f, 28f * fs + 8f)
    val horizontal = (w >= 420f && (h < 380f || w > h * 1.35f)) || (w >= 300f && h < 220f) || (w >= 224f && h < shortInfo + 96f)
    var info = normalInfo
    var compactInfo = false
    var seekCompact = h < 360f || horizontal && h < 260f
    var seek = if (seekCompact) 48f else 48f + max(20f, 20f * fs)
    var controls = if (h >= 440f && !horizontal) 64f else 56f
    var volume = CardVolume.Separate
    var gap = if (h >= 500f) 8f else 4f
    if (!horizontal) {
        val content = min(w, 520f)
        if (content < 240f) volume = CardVolume.Popup
        var actionsOnInfo = false
        fun outsideFooter(): Float = info + gap + (if (actionsOnInfo) 0f else 48f + gap) +
            (if (volume == CardVolume.Separate) 48f + gap else 0f)
        fun reserved(): Float = outsideFooter() + seek + controls + FOOTER_COMFORT_SPACE
        if (reserved() + 56f + gap > h) {
            seekCompact = true; seek = 48f; controls = 56f; gap = 2f
            if (reserved() + 56f + gap > h) volume = CardVolume.Popup
        }
        if (reserved() + 24f + gap > h) {
            controls = 48f; gap = 0f; volume = CardVolume.Popup
        }
        if (reserved() > h) { info = shortInfo; compactInfo = true }
        if (reserved() > h) actionsOnInfo = true
        val room = (h - outsideFooter()).coerceAtLeast(0f)
        val footer = footerSpacing(room, seek, controls)
        val cover = minOf(440f, (content - 8f).coerceAtLeast(0f), (room - seek - controls - footer.total - gap).coerceAtLeast(0f))
        return NowCardLayout(false, content, content, content, cover, info, compactInfo, seek, seekCompact, controls, volume, gap, footer, actionsOnInfo = actionsOnInfo)
    }

    val between = if (w >= 500f) 12f else 8f
    var right = min(460f, max(240f, w * .55f)).coerceAtMost((w - between - 72f).coerceAtLeast(1f))
    var actionsLeft = h < 160f || right < 192f
    fun outsideFooter(): Float = (if (actionsLeft) 0f else 48f + gap) + (if (volume == CardVolume.Separate) 48f + gap else 0f)
    fun rightReserved(): Float = outsideFooter() + seek + controls + FOOTER_COMFORT_SPACE
    if (right < 240f || rightReserved() > h) {
        seekCompact = true; seek = 48f; gap = 2f
        if (w - between - 72f >= INLINE_VOLUME_MIN_WIDTH && h >= 140f) {
            right = max(right, INLINE_VOLUME_MIN_WIDTH); volume = CardVolume.Inline
        } else volume = CardVolume.Popup
    }
    if (rightReserved() > h) {
        controls = 48f; gap = 0f; actionsLeft = true
        if (rightReserved() > h) volume = CardVolume.Popup
    }
    val left = (w - right - between).coerceAtLeast(1f)
    if (h - info - (if (actionsLeft) 48f + gap else 0f) < 24f) { info = shortInfo; compactInfo = true }
    val actionsOnInfo = actionsLeft && info + 48f + gap > h
    val reserved = info + (if (actionsLeft && !actionsOnInfo) 48f + gap else 0f) + gap
    val cover = minOf(440f, left, (h - reserved).coerceAtLeast(0f))
    val footer = footerSpacing(h - outsideFooter(), seek, controls)
    return NowCardLayout(true, w, left, right, cover, info, compactInfo, seek, seekCompact, controls, volume, gap, footer, actionsLeft, actionsOnInfo)
}


internal fun lunavoDockHeight(fontScale: Float): Float = (40f * fontScale + 20f).coerceIn(72f, 108f)
internal fun homeFeedbackInset(fontScale: Float, playing: Boolean, expanded: Boolean, keyboard: Boolean): Float = when {
    expanded -> 148f
    keyboard -> 8f
    playing -> lunavoDockHeight(fontScale) + 68f
    else -> 60f
}
internal fun queueScrollStart(index: Int, count: Int, heading: Boolean): Int =
    if (count <= 0 || index <= 0) 0 else (index - 1).coerceIn(0, count - 1) + if (heading) 1 else 0

/** A full transport needs two 48dp mode buttons in addition to the three playback targets. */
internal fun expandedTransport(width: Float, hasExtra: Boolean = false): Boolean =
    width >= (if (hasExtra) 312f else 264f)

/** No active row during a long intro. Anticipate a sung row only while playing, never on a paused seek. */
internal inline fun focusLyricIndex(count: Int, seconds: Float, playing: Boolean, startAt: (Int) -> Float): Int {
    val now = seconds + if (playing) .25f else 0f
    var lo = 0
    var hi = count
    while (lo < hi) {
        val mid = (lo + hi) ushr 1
        if (startAt(mid) <= now) lo = mid + 1 else hi = mid
    }
    return lo - 1
}
