package app.lunavo.android.data

import androidx.media3.common.MediaItem
import app.lunavo.android.api.YandexApi
import app.lunavo.android.api.catalogId
import app.lunavo.android.playback.*
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.serialization.json.*

/** Only this device's audible, authenticated catalog episode is reported. No offline outbox. */
class PlayReporter(
    private val scope: CoroutineScope, private val api: YandexApi,
    private val session: Session, private val settings: Settings,
    private val catalogRoute: (MediaItem) -> Boolean, private val onAccepted: () -> Unit,
) : PlaybackEvents {
    private data class Episode(val item: MediaItem, val uid: String, val epoch: Long, val privacyEpoch: Long, val duration: Double) {
        val id = UUID.randomUUID().toString()
        val cadence = ListenCadence(duration)
        var at: String? = null
        var position = 0.0
        var heardBase = 0.0
    }
    private var episode: Episode? = null
    private var previous: Job? = null
    private var pendingWrites = 0
    private fun current(e: Episode) = !settings.noReport.value && settings.noReport.revision == e.privacyEpoch && session.account?.uid == e.uid && api.active(e.epoch)

    override fun trackStarted(item: MediaItem) {
        episode = null
        val uid = session.account?.uid ?: return
        val track = item.toTrack()
        val duration = track.durationMs / 1000.0
        if (!settings.noReport.value && catalogId(uid) && catalogId(track.id) && duration > 0 && duration < 86400 &&
            item.playContext().from != PlayContext.PRIVATE_ROOM) episode = Episode(item, uid, api.authEpoch, settings.noReport.revision, duration)
    }

    override fun trackHeard(item: MediaItem, playedSeconds: Double, positionSeconds: Double) {
        val e = episode?.takeIf { it.item == item } ?: return
        if (!current(e)) { episode = null; return }
        // The player can publish an item before the resolver has selected its source.
        // Never credit time spent on an unknown/alternate route.
        if (!catalogRoute(item)) { if (e.at != null) episode = null; return }
        if (!positionSeconds.isFinite() || positionSeconds !in 0.0..e.duration) return
        if (e.at == null) {
            e.heardBase = playedSeconds
            e.at = Instant.now().toString()
            e.position = positionSeconds
            send(e, 0.0, positionSeconds, null)
            if (episode !== e) return
        }
        e.cadence.checkpoint((playedSeconds - e.heardBase).coerceAtLeast(0.0), false)?.let { send(e, it, positionSeconds, "in_progress") }
    }

    override fun sourceUnavailable(item: MediaItem) {
        if (episode?.let { it.item == item && it.at != null } == true) episode = null
    }

    override fun trackPaused(item: MediaItem, playedSeconds: Double, positionSeconds: Double) {
        val e = episode ?: return
        if (e.item != item || e.at == null || !current(e) || positionSeconds !in 0.0..e.duration) return
        e.cadence.checkpoint(playedSeconds - e.heardBase, false, pause = true)?.let {
            send(e, it, positionSeconds, "in_progress")
        }
    }

    override fun trackEnded(item: MediaItem, playedSeconds: Double, endSeconds: Double, natural: Boolean) {
        val e = episode ?: return
        episode = null
        if (e.item != item || e.at == null || !current(e) || !endSeconds.isFinite() || endSeconds < 0) return
        e.cadence.checkpoint((playedSeconds - e.heardBase).coerceAtLeast(0.0), true)?.let { send(e, it, endSeconds.coerceAtMost(e.duration), if (natural) "finish" else "skip") }
    }

    private fun send(e: Episode, played: Double, end: Double, reason: String?) {
        // No unbounded queue on a failing network or when rapidly skipping tracks.
        if (pendingWrites >= 8) { if (reason == null) episode = null; return }
        val track = e.item.toTrack()
        val context = e.item.playContext()
        val playlist = context.playlistId.takeIf { it.split(':').let { p -> p.size == 2 && p.all(::catalogId) } }
        val radio = context.wave && context.sessionId.isNotBlank() && context.batchId.isNotBlank() && context.seeds.isNotBlank()
        val event = buildJsonObject {
            put("from", "lunavo-android"); put("playId", e.id); put("trackId", track.id)
            if (catalogId(track.albumId)) put("albumId", track.albumId)
            put("timestamp", Instant.now().toString()); put("startTimestamp", e.at!!)
            put("totalPlayedSeconds", played); put("startPositionSeconds", e.position)
            put("endPositionSeconds", end); put("trackLengthSeconds", e.duration); put("fromCache", false)
            when {
                radio -> { put("context", "radio"); put("contextItem", context.seeds); put("radioSessionId", context.sessionId); put("batchId", context.batchId) }
                playlist != null -> { put("context", "playlist"); put("playlistId", playlist); put("contextItem", playlist) }
                else -> put("context", "various")
            }
            if (reason != null) put("changeReason", reason)
        }
        val prior = previous
        pendingWrites++
        previous = scope.launch {
            try {
                prior?.join()
                if (!current(e)) return@launch
                api.reportPlay(e.uid, e.epoch, event)
                if (played > 0 && current(e)) onAccepted()
            } catch (cancel: CancellationException) { throw cancel }
            catch (_: Exception) { /* ambiguous writes must not be replayed */ }
            finally { pendingWrites-- }
        }
    }
}
