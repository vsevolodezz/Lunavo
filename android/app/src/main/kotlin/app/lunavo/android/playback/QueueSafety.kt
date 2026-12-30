package app.lunavo.android.playback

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
