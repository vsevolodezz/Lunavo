package app.lunavo.android.lyrics

import android.content.Context
import android.util.Log
import app.lunavo.android.api.Track
import app.lunavo.android.api.YandexApi
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient

/** Same track ID can have different recording, duration and text link. Never reuse original lyrics for a replacement. */
data class LyricsQuery(val trackId: String, val mode: LyricsMode, val durationMs: Long,
                       val attempt: String = "", val directUrl: String? = null)
sealed interface LyricsState {
    data object Idle : LyricsState
    data class Loading(val query: LyricsQuery) : LyricsState
    data class Found(val query: LyricsQuery, val lyrics: Lyrics) : LyricsState
    data class Missing(val query: LyricsQuery) : LyricsState
}

/** Automatic search only while the lyrics screen is requested. Cache ordinary results separately. */
class LyricsStore(
    private val scope: CoroutineScope,
    private val api: YandexApi,
    http: OkHttpClient,
    context: Context,
) {
    private val _state = MutableStateFlow<LyricsState>(LyricsState.Idle)
    val state = _state.asStateFlow()
    private val dir = File(context.cacheDir, "lyrics").apply { mkdirs() }
    private val prefs = context.getSharedPreferences("lyrics", Context.MODE_PRIVATE)
    private val json = Json { ignoreUnknownKeys = true }
    private val sources = LyricsSources(
        http.newBuilder().callTimeout(8, TimeUnit.SECONDS).build(),
        loadMxmToken = { if (prefs.contains("mxmExpires")) prefs.getString("mxmToken", null) to prefs.getLong("mxmExpires", 0) else null },
        saveMxmToken = { token, expires -> prefs.edit().putString("mxmToken", token).putLong("mxmExpires", expires).apply() },
    )
    private var job: Job? = null
    private var current: LyricsQuery? = null
    private var cancellation: LyricsCancellation? = null

    fun cancel(query: LyricsQuery? = null) {
        if (query != null && current != query) return
        cancellation?.cancel(); cancellation = null
        job?.cancel(); job = null; current = null; _state.value = LyricsState.Idle
    }

    fun request(track: Track, query: LyricsQuery, force: Boolean = false, direct: () -> String? = { null }) {
        if (track.id != query.trackId || current == query && !force) return
        cancel()
        val stop = LyricsCancellation()
        cancellation = stop; current = query
        _state.value = LyricsState.Loading(query)
        job = scope.launch {
            delay(DEBOUNCE_MS)
            val result = withContext(Dispatchers.IO) { fetch(track, query, stop, direct) }
            // A late provider response never publishes into another track, recording or screen.
            if (current != query || cancellation !== stop) return@launch
            _state.value = result.lyrics?.let { LyricsState.Found(query, it) } ?: LyricsState.Missing(query)
            Log.i(TAG, "текст ${track.id}: ${result.lyrics?.source ?: "—"}")
        }
    }

    private fun fetch(track: Track, query: LyricsQuery, stop: LyricsCancellation, direct: () -> String?): LyricsResult {
        stop.check()
        // Never persist owner-library text or reuse an ordinary disk cache for a replacement.
        val file = if (query.mode == LyricsMode.Normal) File(dir, sha1("$CACHE_VERSION|${track.id}") + ".json") else null
        if (file != null) try {
            val cached = json.decodeFromString(Lyrics.serializer(), file.readText())
            if (cached.hasText()) return LyricsResult(cached, emptyList())
            if (System.currentTimeMillis() - file.lastModified() < NOT_FOUND_TTL_MS) return LyricsResult(null, emptyList())
        } catch (_: Exception) { /* absent or damaged cache */ }
        val title = if (track.version.isEmpty()) track.title else "${track.title} (${track.version})"
        val found = sources.fetch(title, track.artists, track.album, query.durationMs / 1000f,
            mode = query.mode, direct = direct, cancellation = stop) {
            // This callback is reachable only from the normal provider route.
            if (query.mode == LyricsMode.Normal) runBlocking { api.lyricsLrc(track.id) } else null
        }
        stop.check()
        val lyrics = found.lyrics?.let { result ->
            if (result.lines.isEmpty()) result else Lyrics(result.source, result.kind, addGaps(result.lines), result.plainText)
        }
        if (file != null && (lyrics != null || found.details.isEmpty())) {
            runCatching {
                val part = File(dir, file.name + ".part")
                part.writeText(json.encodeToString(Lyrics.serializer(), lyrics ?: Lyrics())); part.renameTo(file)
            }
        }
        return LyricsResult(lyrics, found.details)
    }
    private fun sha1(text: String): String =
        MessageDigest.getInstance("SHA-1").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }
    private companion object {
        const val TAG = "Lunavo"
        const val CACHE_VERSION = 3
        const val NOT_FOUND_TTL_MS = 6 * 3600_000L
        const val DEBOUNCE_MS = 350L
    }
}
