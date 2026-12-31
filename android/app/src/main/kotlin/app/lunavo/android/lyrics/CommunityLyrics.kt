package app.lunavo.android.lyrics

import java.io.IOException
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import okhttp3.HttpUrl.Companion.toHttpUrl

internal const val COMMUNITY_MAX_BYTES = 256 * 1024
// Maintainer confirmed Lunavo is a personal, noncommercial project. Disable if that eligibility changes.
// Unison's collection license does not grant rights to the lyrics themselves.
internal const val UNISON_ELIGIBLE = true
private const val UNISON_CACHE_TTL_MS = 24 * 3600_000L

@Serializable
data class UnisonCredit(val videoId: String, val keyId: String, val name: String) {
    internal fun valid() = listOf(videoId, keyId).all { safeId.matches(it) } &&
        name.isNotBlank() && name.length <= 160 && name.none { it.isISOControl() }
    val songUrl get() = "https://unison.betterlyrics.org/song/$videoId"
    val curatorUrl get() = "https://unison.betterlyrics.org/curator/$keyId"
}

private val safeId = Regex("[a-zA-Z0-9_-]{1,128}")
internal fun Lyrics.canReadCache(ageMs: Long, recording: String, force: Boolean = false,
                               eligible: Boolean = UNISON_ELIGIBLE): Boolean = when (source) {
    "Kugou" -> credit == null && cacheRecording == recording
    "Unison" -> eligible && credit?.valid() == true && cacheRecording == recording &&
        !force && ageMs in 0 until UNISON_CACHE_TTL_MS
    else -> credit == null
}

internal fun geniusSearchUrl(title: String, artist: String): String? =
    if (title.isBlank() || artist.isBlank()) null else "https://genius.com/search".toHttpUrl().newBuilder()
        .addQueryParameter("q", "${artist.trim()} ${title.trim()}").build().toString()

internal fun communityUrl(provider: String, title: String, artist: String, album: String, seconds: Float): String {
    require(provider == "Kugou" || provider == "Unison")
    val kugou = provider == "Kugou"
    val base = if (kugou) "https://api.betterlyrics.org/kugou/getLyrics" else "https://unison.betterlyrics.org/lyrics"
    return base.toHttpUrl().newBuilder().apply {
        addQueryParameter(if (kugou) "s" else "song", title.trim())
        addQueryParameter(if (kugou) "a" else "artist", artist.trim())
        if (album.isNotBlank()) addQueryParameter(if (kugou) "al" else "album", album.trim())
        if (seconds.isFinite() && seconds > 0) addQueryParameter(if (kugou) "d" else "duration", seconds.roundToInt().toString())
    }.build().toString()
}

private fun JsonObject.string(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty()
private fun agrees(a: String, b: String) = a.trim().equals(b.trim(), ignoreCase = true)
private val lrcIdentity = Regex("""^\[(ti|ar|al):(.+?)]$""", RegexOption.IGNORE_CASE)

private fun communityLrc(
    body: String, source: String, title: String, artist: String, album: String, duration: Float, credit: UnisonCredit? = null,
): Lyrics? {
    if (body.isBlank() || body.length > COMMUNITY_MAX_BYTES || body.lineSequence().any { it.length > 4096 }) return null
    val tags = mapOf("ti" to title, "ar" to artist, "al" to album)
    // Kugou does not echo the lookup metadata. Request the exact recording and reject contradictory LRC headers/times.
    for (line in body.lineSequence()) {
        val tag = lrcIdentity.matchEntire(line.trim()) ?: continue
        val expected = tags[tag.groupValues[1].lowercase()].orEmpty()
        if (expected.isNotBlank() && !agrees(tag.groupValues[2], expected)) return null
    }
    val pairs = linesFromLrc(body)
    if (pairs.size > 2000 || pairs.any { !it.first.isFinite() || it.first < 0 || (duration > 0 && it.first > duration + 2f) } ||
        isPlaceholder(pairs.map { it.second })) return null
    return buildFromTimedLines(pairs, duration).takeIf { it.isNotEmpty() }?.let { Lyrics(source, "line", it, credit = credit) }
}

internal fun parseKugou(json: JsonElement, title: String, artist: String, album: String, duration: Float): Lyrics? {
    val data = json as? JsonObject ?: throw IOException("Invalid Kugou response")
    if (data.string("provider") != "kugou" || (data["lyrics"] as? JsonPrimitive)?.isString != true) throw IOException("Invalid Kugou response")
    return communityLrc(data.string("lyrics"), "Kugou", title, artist, album, duration)
}

internal fun parseUnison(json: JsonElement, title: String, artist: String, album: String, duration: Float): Lyrics? {
    val response = json as? JsonObject ?: throw IOException("Invalid Unison response")
    val success = response["success"] as? JsonPrimitive
    if (success?.isString != false || success.booleanOrNull != true) throw IOException("Unsuccessful Unison response")
    val data = response["data"] as? JsonObject ?: throw IOException("Missing Unison data")
    if (!agrees(data.string("song"), title) || !agrees(data.string("artist"), artist) ||
        (album.isNotBlank() && !agrees(data.string("album"), album))) return null
    val returnedDuration = (data["duration"] as? JsonPrimitive)?.content?.toFloatOrNull()
    if (data.containsKey("duration") && (returnedDuration == null || !returnedDuration.isFinite() ||
            (duration > 0 && abs(returnedDuration - duration) > 2f))) return null
    val submitter = data["submitter"] as? JsonObject ?: return null
    val credit = UnisonCredit(data.string("videoId"), submitter.string("keyId"), submitter.string("displayName").trim())
    if (!credit.valid()) return null
    val text = data.string("lyrics").trim()
    if (text.isEmpty() || text.length > COMMUNITY_MAX_BYTES || text.lineSequence().any { it.length > 4096 }) return null
    return when (data.string("format")) {
        "lrc" -> communityLrc(text, "Unison", title, artist, album, duration, credit)
        "plain" -> if (text.startsWith("<") || isPlaceholder(text.lines())) null else Lyrics("Unison", "plain", plainText = text, credit = credit)
        else -> null // No TTML/QRC parser in the Android renderer.
    }
}
