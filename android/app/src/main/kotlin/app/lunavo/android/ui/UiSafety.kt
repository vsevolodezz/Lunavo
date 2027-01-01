package app.lunavo.android.ui

/** Full route paths distinguish the same detail reached via different tabs/parents. */
internal fun routeKey(tab: Int, path: String): String = "$tab:$path"

internal fun activeRouteKeys(paths: List<String>): Set<String> = buildSet {
    paths.forEachIndexed { tab, path ->
        add(routeKey(tab, ""))
        var prefix = ""
        for (page in path.split('\n').filter { it.isNotEmpty() }) {
            prefix = if (prefix.isEmpty()) page else "$prefix\n$page"
            add(routeKey(tab, prefix))
        }
    }
}

/** Ignore degenerate seek dimensions instead of producing NaN or jumping to an endpoint. */
internal fun seekFraction(x: Float, width: Float, inset: Float): Float? {
    val span = width - 2f * inset
    if (!span.isFinite() || span <= 0f || !x.isFinite()) return null
    return ((x - inset) / span).coerceIn(0f, 1f)
}


internal fun fittingColumns(width: Float, preferred: Int, minCell: Float, gap: Float = 0f): Int =
    ((width + gap) / (minCell + gap)).toInt().coerceIn(1, preferred.coerceAtLeast(1))

/** Keep 48dp action targets at the right edge, even in a narrow split-window. */
internal data class TrackRowLayout(
    val cover: Float, val numberWidth: Float, val durationWidth: Float,
    val stacked: Boolean, val titleWidth: Float,
) {
    val trailingWidth get() = if (stacked) maxOf(durationWidth, 96f) else durationWidth + 96f
}

internal fun trackRowLayout(width: Float, fontScale: Float, numbered: Boolean): TrackRowLayout {
    val inner = (width - 10f).coerceAtLeast(0f)
    val scale = fontScale.coerceIn(1f, 2f)
    val duration = 48f * scale
    val fullNumber = if (numbered) 24f + 4f else 0f
    val stacked = inner < 52f + 8f + fullNumber + 4f + duration + 96f + 90f * scale
    val trailing = if (stacked) maxOf(duration, 96f) else duration + 96f
    val remaining = (inner - trailing - 4f).coerceAtLeast(0f)
    // Number becomes a title prefix at extreme widths instead of consuming a column.
    val number = if (numbered && remaining >= 24f + 4f + 32f + 8f + 64f) 24f else 0f
    val withNumber = remaining - if (number > 0) number + 4f else 0f
    val cover = (withNumber - 8f - 64f).coerceIn(0f, 52f).let { if (it >= 24f) it else 0f }
    val title = (withNumber - if (cover > 0) cover + 8f else 0f).coerceAtLeast(0f)
    return TrackRowLayout(cover, number, duration, stacked, title)
}


/** Decorative branding must not compete with long headings and accessible text sizes. */
internal data class DetailTitleLayout(val showMark: Boolean, val lines: Int, val fontSp: Int)
internal fun detailTitleLayout(width: Float, fontScale: Float): DetailTitleLayout {
    val compact = width < 360f || fontScale > 1.25f
    return DetailTitleLayout(showMark = !compact, lines = if (compact) 3 else 2, fontSp = if (compact) 22 else 28)
}

internal data class ProductDialogSize(val width: Float, val maxHeight: Float, val padding: Float)
internal fun productDialogSize(width: Float, height: Float) = ProductDialogSize(
    (width - 24f).coerceIn(1f,460f), (height - 24f).coerceAtLeast(1f),
    if (width < 320f || height < 260f) 12f else 20f,
)

/** Count identical editions from the old end: new plays prepend, never renumbering old rows. */
internal fun historyRowKeys(ids: List<String>): List<String> {
    val count = HashMap<String, Int>()
    return ids.asReversed().map { id ->
        val occurrence = (count[id] ?: 0) + 1
        count[id] = occurrence
        "history:$id:$occurrence"
    }.asReversed()
}
