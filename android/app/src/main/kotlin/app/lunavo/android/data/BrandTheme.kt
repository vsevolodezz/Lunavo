package app.lunavo.android.data

/** Stable first-run Lunavo identity. Cover-based accents remain opt-in. */
internal const val DEFAULT_THEME_SEED = "#9C4DFF"
internal const val DEFAULT_ACCENT_FROM_COVER = false
internal const val DEFAULT_SCHEME_VARIANT = "content"
internal val BRAND_ARGB = 0xFF9C4DFF.toInt()

internal fun themeSeed(custom: String, fromCover: Boolean, cover: Int?): Int {
    if (fromCover && cover != null) return cover
    val hex = custom.trim().takeIf { it.startsWith("#") }?.substring(1)
    return when (hex?.length) {
        6 -> hex.toIntOrNull(16)?.or(0xFF000000.toInt())
        8 -> hex.toLongOrNull(16)?.toInt()
        else -> null
    } ?: BRAND_ARGB
}
