package app.lunavo.android.playback

import androidx.media3.common.Player

/** UI rows are snapshots; compare the live identity before acting and never remove the live current item. */
internal fun queueActionMatches(index: Int, count: Int, current: Int, expected: String, actual: String?, removing: Boolean): Boolean =
    index in 0 until count && expected.isNotEmpty() && expected == actual && (!removing || index != current)


internal fun seekActionMatches(expectedIndex: Int, actualIndex: Int, expectedAttempt: String, actualAttempt: String?): Boolean =
    expectedIndex >= 0 && expectedIndex == actualIndex && expectedAttempt.isNotBlank() && expectedAttempt == actualAttempt


/** A delayed swipe can advance only the occurrence and neighbour picked before the animation. */
internal fun swipeActionMatches(from: String, to: String, liveFrom: String?, liveTo: String?): Boolean =
    from.isNotBlank() && to.isNotBlank() && from != to && from == liveFrom && to == liveTo

/** Count occurrences by position. Identical songs at two indices must remain distinct. */
internal inline fun playableRow(index: Int, count: Int, available: (Int) -> Boolean): Int? =
    if (index !in 0 until count || !available(index)) null else (0 until index).count(available)


/** Infinite radio never wraps its finite prefetch queue. Explicit repeat-one remains available. */
internal fun safeRepeatMode(mode: Int, wave: Boolean): Int =
    if (wave && mode == Player.REPEAT_MODE_ALL) Player.REPEAT_MODE_OFF else mode

internal fun nextRepeatMode(mode: Int, wave: Boolean): Int = when (mode) {
    Player.REPEAT_MODE_OFF -> if (wave) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_ALL
    Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
    else -> Player.REPEAT_MODE_OFF
}
