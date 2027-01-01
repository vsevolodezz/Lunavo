package app.lunavo.android.playback

import android.net.Uri
import android.os.Bundle
import java.util.UUID
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import app.lunavo.android.api.ArtistRef
import app.lunavo.android.api.Track

// Плеер получает не ссылку на файл, а «lunavo://track/<id>»: настоящая ссылка живёт недолго,
// поэтому её запрашивает TrackUrlResolver прямо перед загрузкой.
private const val SCHEME = "lunavo"
internal const val UI_OCCURRENCE = "lunavoOccurrence"
internal const val UI_ATTEMPT = "lunavoAttempt"

fun trackUri(id: String): Uri = Uri.Builder().scheme(SCHEME).authority("track").appendPath(id).build()

/** Идентификатор трека из «lunavo://track/<id>», для остальных адресов — null. */
fun trackIdOf(uri: Uri): String? = if (uri.scheme == SCHEME) uri.lastPathSegment else null

/** Откуда играет трек: это нужно учёту прослушиваний ([from], [playlistId]) и волне. */
data class PlayContext(val from: String, val playlistId: String = "", val wave: Boolean = false,
    val sessionId: String = "", val batchId: String = "", val seeds: String = "") {
    companion object {
        // Метки источника — как у десктопного клиента: с ними учёт прослушиваний проверен
        const val PRIVATE_ROOM = "lunavo-private-joint-wave"
        val Liked = PlayContext("desktop_win-own_tracks-track-default")
        val Wave = PlayContext("desktop_win-radio-user-onyourwave-default", wave = true)

        val Search = PlayContext("desktop_win-search-track-default")
        val Album = PlayContext("desktop_win-album-track-default")
        val Artist = PlayContext("desktop_win-artist-track-default")

        fun playlist(id: String) = PlayContext("desktop_win-playlist-track-default", playlistId = id)
    }
}

fun MediaItem.playContext(): PlayContext {
    val extras = mediaMetadata.extras
    return PlayContext(
        from = extras?.getString("from") ?: PlayContext.Liked.from,
        playlistId = extras?.getString("playlistId").orEmpty(),
        sessionId = extras?.getString("radioSessionId").orEmpty(), batchId = extras?.getString("batchId").orEmpty(),
        seeds = extras?.getString("seeds").orEmpty(),
        wave = extras?.getBoolean("wave") ?: false,
    )
}

fun Track.toMediaItem(context: PlayContext): MediaItem {
    val occurrence = UUID.randomUUID().toString()
    val extras = Bundle().apply {
        putString(UI_OCCURRENCE, occurrence)
        putString(UI_ATTEMPT, occurrence)
        putString("from", context.from)
        putString("playlistId", context.playlistId)
        putBoolean("wave", context.wave)
        putString("radioSessionId", context.sessionId); putString("batchId", context.batchId); putString("seeds", context.seeds)
        putString("albumId", albumId)
        putString("version", version)
        putString("coverUri", coverUri)
        putLong("durationMs", durationMs)
        putBoolean("explicit", explicit)
        putStringArrayList("artistIds", ArrayList(artistRefs.map { it.id }))
        putStringArrayList("artistNames", ArrayList(artistRefs.map { it.name }))
    }
    val metadata = MediaMetadata.Builder()
        .setTitle(title)
        .setArtist(artists)
        .setAlbumTitle(album)
        .setArtworkUri(cover(400).takeIf { it.isNotEmpty() }?.let(Uri::parse))
        .setExtras(extras)
        .build()
    return MediaItem.Builder().setMediaId(id).setUri(trackUri(id).buildUpon().appendQueryParameter("attempt", occurrence).build()).setMediaMetadata(metadata).build()
}

/** Обратно в трек: интерфейс мог перезапуститься, а очередь осталась в сервисе. */
fun MediaItem.toTrack(): Track {
    val extras = mediaMetadata.extras
    return Track(
        id = mediaId,
        albumId = extras?.getString("albumId").orEmpty(),
        title = mediaMetadata.title?.toString().orEmpty(),
        version = extras?.getString("version").orEmpty(),
        artists = mediaMetadata.artist?.toString().orEmpty(),
        album = mediaMetadata.albumTitle?.toString().orEmpty(),
        coverUri = extras?.getString("coverUri").orEmpty(),
        durationMs = extras?.getLong("durationMs") ?: 0,
        explicit = extras?.getBoolean("explicit") ?: false,
        artistRefs = extras?.getStringArrayList("artistIds").orEmpty()
            .zip(extras?.getStringArrayList("artistNames").orEmpty()) { id, name -> ArtistRef(id, name) },
    )
}


/** UI identity travels through the controller in metadata. Its stable queue occurrence is
 * distinct from a resolver retry's attempt; neither changes the media id or audio routing. */
@OptIn(UnstableApi::class)
internal fun MediaItem.queueIdentity(): String = mediaMetadata.extras?.getString(UI_OCCURRENCE)
    ?.takeIf { it.isNotBlank() } ?: localConfiguration?.uri?.getQueryParameter("attempt").orEmpty().ifEmpty { toTrack().fullId }
@OptIn(UnstableApi::class)
internal fun MediaItem.attemptIdentity(): String = mediaMetadata.extras?.getString(UI_ATTEMPT)
    ?.takeIf { it.isNotBlank() } ?: localConfiguration?.uri?.getQueryParameter("attempt").orEmpty().ifEmpty { queueIdentity() }
