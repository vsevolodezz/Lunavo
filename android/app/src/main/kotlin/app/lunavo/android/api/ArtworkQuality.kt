package app.lunavo.android.api

private val sizedYandexCover = Regex(
    "^https://(?:avatars\\.yandex\\.net|avatars\\.mds\\.yandex\\.net)/.+/(?:%%|[0-9]{1,5}x[0-9]{1,5}|orig)$",
    RegexOption.IGNORE_CASE,
)

private fun normalizedCoverUrl(uri: String): String = uri.trim().let {
    when {
        it.isEmpty() -> ""
        it.startsWith("https://", true) -> it
        it.startsWith("http://", true) -> "https://${it.substring(7)}"
        it.startsWith("//") -> "https:$it"
        "://" in it || it.startsWith('/') || ':' in it.substringBefore('/') -> ""
        else -> "https://$it"
    }
}

private fun coverPath(url: String): String = url.substringBefore('?').substringBefore('#')

/** Resize only explicit templates or the known CDN size suffix; leave other URLs intact. */
internal fun coverUrl(uri: String, side: Int): String {
    val url = normalizedCoverUrl(uri)
    val path = coverPath(url)
    val size = "${side}x$side"
    val resized = when {
        sizedYandexCover.matches(path) -> path.substringBeforeLast('/') + "/$size"
        "%%" in path -> path.replace("%%", size)
        else -> path
    }
    return resized + url.substring(path.length)
}

/** Full-screen art gets at least 1000px, with higher buckets for high-density screens. */
internal fun fullArtworkSide(displayPx: Int): Int = when {
    displayPx > 1200 -> 1500
    displayPx > 1000 -> 1200
    else -> 1000
}

/** Larger and original variants are opportunistic; the CDN may only support sizes up to 1000. */
internal fun fullArtworkUrls(uri: String, side: Int): List<String> {
    val exact = normalizedCoverUrl(uri)
    val path = coverPath(exact)
    return buildList {
        add(coverUrl(uri, side))
        if (sizedYandexCover.matches(path)) add(path.substringBeforeLast('/') + "/orig" + exact.substring(path.length))
        for (size in listOf(1500, 1200, 1000, 800, 600, 400, 200)) add(coverUrl(uri, size))
        if ("%%" !in path) add(exact)
    }.filter { it.isNotEmpty() }.distinct()
}

/** Decoded full-screen images cannot share the mini-player's smaller memory entry. */
internal fun fullArtworkMemoryKey(url: String, side: Int) = "lunavo-full-cover-v3:$side:$url"
