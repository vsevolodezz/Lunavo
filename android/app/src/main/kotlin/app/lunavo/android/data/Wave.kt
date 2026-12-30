package app.lunavo.android.data

import android.util.Log
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import app.lunavo.android.api.FALLBACK_WAVE_GROUPS
import app.lunavo.android.api.RotorBatch
import app.lunavo.android.api.Track
import app.lunavo.android.api.WAVE_SEED
import app.lunavo.android.api.WaveGroup
import app.lunavo.android.api.YandexApi
import app.lunavo.android.playback.PlayContext
import app.lunavo.android.playback.PlaybackEvents
import app.lunavo.android.playback.PlaybackTracker
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.playContext
import app.lunavo.android.playback.queueIdentity
import app.lunavo.android.playback.toMediaItem
import app.lunavo.android.playback.toTrack
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/**
 * «Моя волна»: сессия rotor, настройки (занятие, характер, настроение, язык), обратная связь.
 *
 * Сессия создаётся по сидам: `user:onyourwave` (или сид занятия) + сиды настроек. Треки приходят
 * партиями; следующая запрашивается, когда впереди остаётся мало. Смена настроек во время игры
 * пересоздаёт сессию и заменяет всё после текущего трека.
 */
class Wave(
    private val scope: CoroutineScope,
    private val api: YandexApi,
    private val session: Session,
    private val settings: Settings,
    private val player: PlayerConnection,
    /** Плеер в сервисе; null, пока сервис не запущен. */
    private val tracker: () -> PlaybackTracker?,
) : PlaybackEvents {
    private val _groups = MutableStateFlow(FALLBACK_WAVE_GROUPS)
    val groups = _groups.asStateFlow()

    /** Ключ группы → выбранный сид. */
    private val _selection = MutableStateFlow(restoreSelection(FALLBACK_WAVE_GROUPS))
    val selection = _selection.asStateFlow()

    private val _loading = MutableStateFlow(false)
    val loading = _loading.asStateFlow()

    private val _error = MutableStateFlow("")
    val error = _error.asStateFlow()

    /** Волна от трека или исполнителя: сид 'track:ID' / 'artist:ID' вместо настроек «Моей волны». */
    private var station = ""

    private var sessionId = ""
    private var batchId = ""
    private val history = WaveHistory()
    private var accountUid = session.account?.uid
    private var advanceAtTail: Pair<String, Boolean>? = null
    private var fetching = false
    private var generation = 0                 // смена сессии отменяет ответы старой
    private var job: Job? = null
    private var feedJob: Job? = null

    init {
        scope.launch {
            session.state.map { (it as? AuthState.SignedIn)?.account?.uid }.distinctUntilChanged().collectLatest { uid ->
                if (accountUid != uid) {
                    accountUid = uid
                    cancelPendingPlayback()
                }
                if (uid != null) loadSettings()
            }
        }
    }

    // --- управление -----------------------------------------------------------------

    /** Запустить волну с нынешними настройками. */
    fun start() {
        station = ""
        newSession(replace = false)
    }

    /** Волна по треку или исполнителю: только их сид, настройки «Моей волны» не участвуют. */
    fun playStation(seed: String) {
        station = seed
        newSession(replace = false)
    }

    /** Выбрать вариант настройки; повторный выбор того же — снять («любое»). [active] — волна сейчас играет. */
    fun select(key: String, seed: String, active: Boolean) {
        val selection = _selection.value.toMutableMap()
        if (selection[key] == seed) selection.remove(key) else selection[key] = seed
        _selection.value = selection
        settings.waveSeeds.value = selection.values.joinToString(",")
        if (active) {
            station = "" // смена настроек возвращает к «Моей волне»
            newSession(replace = true)
        }
    }

    fun reset(active: Boolean) {
        if (_selection.value.isEmpty()) return
        _selection.value = emptyMap()
        settings.waveSeeds.value = ""
        if (active) {
            station = ""
            newSession(replace = true)
        }
    }

    private fun seeds(): List<String> {
        if (station.isNotEmpty()) return listOf(station)
        val selection = _selection.value
        return listOf(selection["context"] ?: WAVE_SEED) + selection.filterKeys { it != "context" }.values
    }

    /** A late radio response must not refill or start playback in a newly opened task. */
    internal fun cancelPendingPlayback(clearHistory: Boolean = true) {
        generation++
        job?.cancel(); job = null
        feedJob?.cancel(); feedJob = null
        fetching = false
        _loading.value = false
        sessionId = ""
        batchId = ""
        advanceAtTail = null
        if (clearHistory) history.clear()
    }

    private fun queuedTracks(): List<Track> {
        val engine = tracker()?.player ?: return emptyList()
        val current = engine.currentMediaItem ?: return emptyList()
        return if (current.playContext().wave) {
            List(engine.mediaItemCount, engine::getMediaItemAt).map { it.toTrack() }
        } else listOf(current.toTrack())
    }

    private fun active(gen: Int, uid: String): Boolean =
        gen == generation && session.account?.uid == uid

    /** Do not trust the server to exclude duplicates. Retry stale or duplicate-only
     * replies with the same seeds and the live queue, without clearing that queue. */
    private suspend fun uniqueBatch(gen: Int, uid: String, requestSeeds: List<String>, initialSession: String): RotorBatch? =
        history.fetchUnique(initialSession, { active(gen, uid) }, ::queuedTracks) { sid, queue ->
            if (sid.isEmpty()) api.rotorSessionNew(requestSeeds, queue) else api.rotorSessionTracks(sid, queue)
        }

    private fun newSession(replace: Boolean) {
        val uid = session.account?.uid ?: return
        val gen = ++generation
        val requestSeeds = seeds()
        job?.cancel()
        feedJob?.cancel(); feedJob = null
        advanceAtTail = null
        fetching = false
        job = scope.launch {
            _loading.value = true
            _error.value = ""
            try {
                val batch = uniqueBatch(gen, uid, requestSeeds, "")
                if (!active(gen, uid)) return@launch
                if (batch == null) {
                    _error.value = "Волна не прислала новых треков — попробуйте другие настройки"
                    return@launch
                }
                val engine = tracker()?.player
                sessionId = batch.sessionId
                batchId = batch.batchId
                history.remember(batch.tracks)
                feedback("radioStarted", from = PlayContext.Wave.from)
                _loading.value = false
                if (replace && engine != null && engine.currentMediaItem?.playContext()?.wave == true) {
                    engine.removeMediaItems(engine.currentMediaItemIndex + 1, engine.mediaItemCount)
                    engine.addMediaItems(batch.tracks.map { it.toMediaItem(PlayContext.Wave) })
                    feed()
                } else {
                    player.play(batch.tracks, 0, PlayContext.Wave)
                }
            } catch (e: IOException) {
                if (active(gen, uid)) _error.value = "Не удалось запустить волну: ${e.message}"
            } finally {
                if (active(gen, uid)) _loading.value = false
            }
        }
    }

    /** At the end, request fresh recommendations rather than restart an exhausted queue. */
    internal fun requestAfterTail(play: Boolean) {
        val engine = tracker()?.player ?: return
        val item = engine.currentMediaItem ?: return
        if (!item.playContext().wave || engine.hasNextMediaItem()) return
        val identity = item.queueIdentity()
        advanceAtTail = identity to (play || advanceAtTail == (identity to true))
        feed()
    }

    /** Впереди мало треков — дозапросить партию и добавить в конец очереди. */
    private fun feed() {
        val engine = tracker()?.player ?: return
        val item = engine.currentMediaItem ?: return
        val uid = session.account?.uid ?: return
        if (!item.playContext().wave || fetching || _loading.value || sessionId.isEmpty()) return
        if (engine.mediaItemCount - engine.currentMediaItemIndex - 1 >= MIN_AHEAD) return
        fetching = true
        val gen = generation
        val requestSeeds = seeds()
        feedJob = scope.launch {
            try {
                val batch = uniqueBatch(gen, uid, requestSeeds, sessionId)
                if (!active(gen, uid)) return@launch
                val now = tracker()?.player ?: return@launch
                val current = now.currentMediaItem ?: return@launch
                if (!current.playContext().wave) return@launch
                if (batch == null) {
                    if (!now.hasNextMediaItem()) _error.value = "Волна пока не прислала новых треков"
                    return@launch
                }
                val renewed = batch.sessionId != sessionId
                sessionId = batch.sessionId
                if (batch.batchId.isNotEmpty() || renewed) batchId = batch.batchId
                history.remember(batch.tracks)
                if (renewed) feedback("radioStarted", from = PlayContext.Wave.from)
                val oldIndex = now.currentMediaItemIndex
                val atTail = oldIndex == now.mediaItemCount - 1
                val ended = now.playbackState == Player.STATE_ENDED && now.playWhenReady
                val requested = advanceAtTail?.takeIf { it.first == current.queueIdentity() }
                advanceAtTail = null
                now.addMediaItems(batch.tracks.map { it.toMediaItem(PlayContext.Wave) })
                _error.value = ""
                if (atTail && (ended || requested != null) && now.currentMediaItemIndex == oldIndex) {
                    now.seekTo(oldIndex + 1, 0L)
                    if (requested?.second == true) now.play()
                }
            } catch (e: IOException) {
                Log.w(TAG, "волна: следующая партия не загрузилась: ${e.message}")
            } finally {
                if (active(gen, uid)) {
                    fetching = false
                    advanceAtTail = null
                }
            }
        }
    }

    // --- обратная связь -------------------------------------------------------------

    override fun trackStarted(item: MediaItem) {
        if (!item.playContext().wave) return
        feedback("trackStarted", item.toTrack().fullId)
        feed()
    }

    override fun trackEnded(item: MediaItem, playedSeconds: Double, endSeconds: Double, natural: Boolean) {
        if (!item.playContext().wave) return
        feedback(if (natural) "trackFinished" else "skip", item.toTrack().fullId, playedSeconds)
        if (natural && tracker()?.player?.playbackState == Player.STATE_ENDED) feed()
    }

    /** Лайк/дизлайк во время волны — подсказка рекомендациям (коллекцию меняет Library). */
    fun liked(kind: String, track: Track) {
        val tracker = tracker() ?: return
        val current = tracker.player.currentMediaItem ?: return
        if (!current.playContext().wave) return
        val played = tracker.playedSeconds.takeIf { kind == "dislike" && current.mediaId == track.id }
        feedback(kind, track.fullId, played)
    }

    private fun feedback(type: String, trackId: String? = null, played: Double? = null, from: String? = null) {
        val session = sessionId
        if (session.isEmpty()) return
        if (settings.noReport.value) {
            Log.w(TAG, "волна: $type ${trackId.orEmpty()} (не отправлено: noReport)")
            return
        }
        val batch = batchId
        scope.launch {
            try {
                api.rotorFeedback(session, type, batch, trackId, played, from)
            } catch (e: IOException) {
                Log.w(TAG, "волна: обратная связь не отправилась: ${e.message}")
            }
        }
    }

    // --- служебное ------------------------------------------------------------------

    private suspend fun loadSettings() {
        try {
            val groups = api.waveSettings()
            _groups.value = groups
            _selection.value = restoreSelection(groups)
        } catch (e: IOException) {
            Log.w(TAG, "волна: настройки не загрузились: ${e.message}")
        }
    }

    private fun restoreSelection(groups: List<WaveGroup>): Map<String, String> {
        val seeds = settings.waveSeeds.value.split(',').filter { it.isNotEmpty() }
        return buildMap {
            for (seed in seeds) groups.firstOrNull { group -> group.items.any { it.seed == seed } }?.let { put(it.key, seed) }
        }
    }

    private companion object {
        const val TAG = "Lunavo"
        const val MIN_AHEAD = 3
    }
}
