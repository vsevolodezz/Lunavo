package app.lunavo.android.playback

import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import app.lunavo.android.saynex.SaynexStore
import app.lunavo.android.saynex.SaynexPolicy
import java.io.IOException
import java.util.UUID
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.ResolvingDataSource
import app.lunavo.android.api.ApiException
import app.lunavo.android.api.StreamInfo
import app.lunavo.android.api.YandexApi
import app.lunavo.android.data.Downloads
import app.lunavo.android.data.Settings
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.runBlocking

/**
 * Превращает «lunavo://track/<id>» в настоящую ссылку на файл (или в скачанный файл, если он есть). Вызывается в потоке загрузки плеера
 * при каждом открытии источника (в том числе при перемотке), поэтому ссылка недолго кэшируется.
 */
@OptIn(UnstableApi::class)
internal class TrackUrlResolver(
    private val api: YandexApi,
    private val settings: Settings,
    private val downloads: Downloads,
    private val saynex: SaynexStore,
    private val lifetime: PlaybackLifetime,
) : ResolvingDataSource.Resolver {
    private class Entry(val info: StreamInfo, val at: Long)

    @Volatile private var cache = ConcurrentHashMap<String, Entry>()

    private data class Route(val uri: Uri, val alternate: SaynexPolicy.Entry? = null, val generation: Long = -1, val ownerLocal: Boolean = false)
    // Each queue item gets its own attempt URI. A range reopen must use identical bytes.
    @Volatile private var routes = ConcurrentHashMap<String, Route>()
    @Volatile private var originals = ConcurrentHashMap.newKeySet<String>()

    fun attempt(item: MediaItem, ordinaryOnly: Boolean = false): MediaItem {
        val attempt = UUID.randomUUID().toString()
        val uri = trackUri(item.mediaId).buildUpon().appendQueryParameter("attempt", attempt).build()
        if (ordinaryOnly) originals.add(uri.toString())
        // Metadata mirrors the existing attempt for UI dispatch guards (remote controllers
        // may not receive localConfiguration). Keep the stable logical row ID across retries.
        val extras = Bundle(item.mediaMetadata.extras ?: Bundle()).apply {
            if (getString(UI_OCCURRENCE).isNullOrBlank()) putString(UI_OCCURRENCE, attempt)
            putString(UI_ATTEMPT, attempt)
        }
        return item.buildUpon().setUri(uri).setMediaMetadata(item.mediaMetadata.buildUpon().setExtras(extras).build()).build()
    }

    private fun key(item: MediaItem): String = item.localConfiguration?.uri?.toString() ?: trackUri(item.mediaId).toString()
    // A prepared offline/owner route is not evidence of Yandex catalog playback.
    fun reportable(item: MediaItem) = routes[key(item)]?.let { it.alternate == null && !it.ownerLocal && it.uri.scheme == "https" } == true
    fun alternate(item: MediaItem): SaynexPolicy.Entry? = routes[key(item)]?.alternate
    fun generation(item: MediaItem): Long = routes[key(item)]?.generation ?: -1
    fun local(item: MediaItem): Boolean = routes[key(item)]?.uri?.scheme == "file"
    fun ownerLocal(item: MediaItem): Boolean = routes[key(item)]?.ownerLocal == true
    fun invalid(item: MediaItem): Boolean = alternate(item)?.let { !saynex.entryStillValid(item.mediaId, it, generation(item)) } == true
    fun hasInvalidRoutes(): Boolean = routes.any { (key, route) ->
        route.alternate?.let { !saynex.entryStillValid(trackIdOf(Uri.parse(key)).orEmpty(), it, route.generation) } == true
    }

    override fun resolveDataSpec(dataSpec: DataSpec): DataSpec {
        lifetime.requireActive()
        val id = trackIdOf(dataSpec.uri) ?: return dataSpec
        val key = dataSpec.uri.toString()
        val route = routes.computeIfAbsent(key) {
            downloads.fileOf(id)?.let { file -> return@computeIfAbsent Route(Uri.fromFile(file), ownerLocal = downloads.ownerReplacement(id)) }
            val auth = saynex.permission.value
            if (auth.allows(id) && key !in originals) {
                val entry = saynex.resolve(id)
                lifetime.requireActive()
                if (entry != null && saynex.permission.value == auth)
                    return@computeIfAbsent Route(Uri.parse(entry.audio), entry, auth.generation)
            }
            val cached = cache[id]?.takeIf { System.currentTimeMillis() - it.at < TTL_MS }
            val info = cached?.info ?: runBlocking(lifetime.resolverJob) { fetch(id) }.also {
                lifetime.requireActive()
                cache[id] = Entry(it, System.currentTimeMillis())
            }
            Route(Uri.parse(info.url))
        }
        lifetime.requireActive()
        if (route.alternate != null) {
            // Do not change versions at a seek/range offset. The service must recreate the item.
            if (!saynex.entryStillValid(id, route.alternate, route.generation)) throw IOException("Замена больше недоступна")
            return dataSpec.withUri(route.uri).withRequestHeaders(mapOf(SaynexPolicy.PERMIT_HEADER to "${route.generation}:$id"))
        }
        return dataSpec.withUri(route.uri)
    }

    /** Original link expired: only clear this attempt, and leave the chosen Yandex fallback gate intact. */
    fun forget(item: MediaItem) {
        cache.remove(item.mediaId)
        originals.add(key(item))
        routes.remove(key(item))
    }

    fun discard(item: MediaItem) {
        val key = key(item)
        routes.remove(key)
        originals.remove(key)
    }

    fun retain(items: List<MediaItem>) {
        val valid = items.mapTo(HashSet(), ::key)
        routes.keys.removeIf { it !in valid }
        originals.removeIf { it !in valid }
    }
    fun clear() { routes = ConcurrentHashMap(); originals = ConcurrentHashMap.newKeySet(); cache = ConcurrentHashMap() }

    private suspend fun fetch(id: String): StreamInfo {
        val quality = PlaybackQuality.selection(settings.quality.value)
        return try {
            api.streamInfo(id, quality)
        } catch (e: ApiException) {
            val fallback = PlaybackQuality.fallback(quality, e.unauthorized) ?: throw e
            api.streamInfo(id, fallback) // такого качества нет — откат на AAC/MP3
        }
    }

    private companion object {
        const val TTL_MS = 10 * 60 * 1000L
    }
}
