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
    private var waveAuthEpoch = -1L
    private val publicHistory = WaveHistory()
    private var roomHistory = WaveHistory()
    private var privateSeeds: List<String>? = null
    private val history get() = if (privateSeeds != null) roomHistory else publicHistory
    private var roomCheck = 0
    private var heardOccurrence: String? = null
    private var heardPrivacyEpoch = -1L

    /** Only an explicit play action may start a private session, after a fresh detail GET. */
    suspend fun playRoom(id: String) {
        val uid = session.account?.uid ?: return
        val epoch = api.authEpoch
        val check = ++roomCheck
        val seeds = api.room(uid, epoch, id).seeds ?: throw IOException("Доступ к комнате не подтверждён")
        if (check != roomCheck || !api.active(epoch) || session.account?.uid != uid) throw kotlinx.coroutines.CancellationException("Запуск сменился")
        privateSeeds = seeds
        roomHistory = WaveHistory()
        station = ""
        val job = newSession(false) ?: throw IOException("Не удалось открыть комнату")
        val gen = generation
        job.join()
        if (!active(gen, uid)) throw kotlinx.coroutines.CancellationException("Запуск сменился")
        if (_error.value.isNotBlank()) throw IOException("Не удалось открыть комнату")
    }

    private fun leaveRoom() { roomCheck++; privateSeeds = null; roomHistory = WaveHistory() }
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
        leaveRoom()
        station = ""
        newSession(replace = false)
    }

    /** Волна по треку или исполнителю: только их сид, настройки «Моей волны» не участвуют. */
    fun playStation(seed: String) {
        leaveRoom()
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
            leaveRoom()
            station = "" // смена настроек возвращает к «Моей волне»
            newSession(replace = true)
        }
    }

    fun reset(active: Boolean) {
        if (_selection.value.isEmpty()) return
        _selection.value = emptyMap()
        settings.waveSeeds.value = ""
        if (active) {
            leaveRoom()
            station = ""
            newSession(replace = true)
        }
    }

    private fun waveContext(seeds: List<String>) = if (privateSeeds != null) PlayContext.Wave.copy(from = PlayContext.PRIVATE_ROOM)
        else PlayContext.Wave.copy(sessionId = sessionId, batchId = batchId, seeds = seeds.joinToString(","))

    private fun seeds(): List<String> {
        privateSeeds?.let { return it }
        if (station.isNotEmpty()) return listOf(station)
        val selection = _selection.value
        return listOf(selection["context"] ?: WAVE_SEED) + selection.filterKeys { it != "context" }.values
    }

    /** A late radio response must not refill or start playback in a newly opened task. */
    internal fun cancelPendingPlayback(clearHistory: Boolean = true) {
        leaveRoom()
        generation++
        job?.cancel(); job = null
        feedJob?.cancel(); feedJob = null
        fetching = false
        _loading.value = false
        sessionId = ""
        batchId = ""
        waveAuthEpoch = -1L
        advanceAtTail = null
        if (clearHistory) publicHistory.clear()
    }

    private fun queuedTracks(): List<Track> {
        val engine = tracker()?.player ?: return emptyList()
        val current = engine.currentMediaItem ?: return emptyList()
        // Never send another room's queue (or the personal queue) in a private request.
        if (privateSeeds != null) return emptyList()
        if (current.playContext().from == PlayContext.PRIVATE_ROOM) return emptyList()
        return if (current.playContext().wave) {
            List(engine.mediaItemCount, engine::getMediaItemAt).filter { it.playContext().from != PlayContext.PRIVATE_ROOM }.map { it.toTrack() }
        } else listOf(current.toTrack())
    }

    private fun active(gen: Int, uid: String): Boolean =
        gen == generation && session.account?.uid == uid && api.active(waveAuthEpoch)

    /** Do not trust the server to exclude duplicates. Retry stale or duplicate-only
     * replies with the same seeds and the live queue, without clearing that queue. */
    private suspend fun uniqueBatch(gen: Int, uid: String, requestSeeds: List<String>, initialSession: String): RotorBatch? =
        history.fetchUnique(initialSession, { active(gen, uid) }, ::queuedTracks) { sid, queue ->
            if (sid.isEmpty()) api.rotorSessionNew(requestSeeds, queue, privateRoom = privateSeeds != null || settings.noReport.value) else api.rotorSessionTracks(sid, queue)
        }

    private fun newSession(replace: Boolean): Job? {
        val uid = session.account?.uid ?: return null
        val gen = ++generation
        waveAuthEpoch = api.authEpoch
        val requestSeeds = seeds()
        job?.cancel()
        feedJob?.cancel(); feedJob = null
        advanceAtTail = null
        fetching = false
        val launch = scope.launch {
            _loading.value = true
            _error.value = ""
            try {
                if (privateSeeds == null && !settings.noReport.value) {
                    val previous = try { kotlinx.coroutines.withTimeoutOrNull(3000L) { api.cloudRecent(uid, api.authEpoch) } }
                        catch (cancel: kotlinx.coroutines.CancellationException) { throw cancel }
                        catch (_: Exception) { null }
                    if (!active(gen, uid)) return@launch
                    if (previous != null) publicHistory.mergeCloud(previous)
                }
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
                    engine.addMediaItems(batch.tracks.map { it.toMediaItem(waveContext(requestSeeds)) })
                    feed()
                } else {
                    if (!player.play(batch.tracks, 0, waveContext(requestSeeds))) {
                        _error.value = "Плеер ещё подключается. Попробуйте открыть волну снова."
                    }
                }
            } catch (e: IOException) {
                if (active(gen, uid)) _error.value = "Не удалось запустить волну. Проверьте подключение к интернету."
            } finally {
                if (gen == generation) _loading.value = false
            }
        }
        job = launch
        return launch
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
        if ((item.playContext().from == PlayContext.PRIVATE_ROOM) != (privateSeeds != null)) return
        if (!api.active(waveAuthEpoch)) return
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
                now.addMediaItems(batch.tracks.map { it.toMediaItem(waveContext(requestSeeds)) })
                _error.value = ""
                if (atTail && (ended || requested != null) && now.currentMediaItemIndex == oldIndex) {
                    now.seekTo(oldIndex + 1, 0L)
                    if (requested?.second == true) now.play()
                }
            } catch (e: IOException) {
                Log.w(TAG, "волна: следующая партия не загрузилась: ${e.message}")
            } finally {
                if (gen == generation) {
                    fetching = false
                    advanceAtTail = null
                }
            }
        }
    }

    // --- обратная связь -------------------------------------------------------------

    override fun trackStarted(item: MediaItem) {
        if (!item.playContext().wave) return
        heardOccurrence = null
        heardPrivacyEpoch = if (settings.noReport.value) -1L else settings.noReport.revision
        feed()
    }

    override fun trackHeard(item: MediaItem, playedSeconds: Double, positionSeconds: Double) {
        val ctx = item.playContext()
        if (!ctx.wave || ctx.from == PlayContext.PRIVATE_ROOM || ctx.sessionId != sessionId || heardOccurrence == item.queueIdentity() ||
            settings.noReport.value || settings.noReport.revision != heardPrivacyEpoch || !api.active(waveAuthEpoch)) return
        heardOccurrence = item.queueIdentity()
        feedback("trackStarted", item.toTrack().fullId, ctx = ctx)
    }

    override fun sourceUnavailable(item: MediaItem) {
        if (heardOccurrence == item.queueIdentity()) {
            heardOccurrence = null
            heardPrivacyEpoch = -1L
        }
    }

    override fun trackEnded(item: MediaItem, playedSeconds: Double, endSeconds: Double, natural: Boolean) {
        if (!item.playContext().wave) return
        if (heardOccurrence == item.queueIdentity() && heardPrivacyEpoch == settings.noReport.revision && playedSeconds > 0 && item.playContext().from != PlayContext.PRIVATE_ROOM && item.playContext().sessionId == sessionId) feedback(if (natural) "trackFinished" else "skip", item.toTrack().fullId, playedSeconds, ctx = item.playContext())
        if (natural && tracker()?.player?.playbackState == Player.STATE_ENDED) feed()
    }

    /** Лайк/дизлайк во время волны — подсказка рекомендациям (коллекцию меняет Library). */
    fun liked(kind: String, track: Track) {
        val tracker = tracker() ?: return
        val current = tracker.player.currentMediaItem ?: return
        if (!current.playContext().wave) return
        if (current.playContext().from == PlayContext.PRIVATE_ROOM || current.playContext().sessionId != sessionId) return
        val played = tracker.playedSeconds.takeIf { kind == "dislike" && current.mediaId == track.id }
        // Feedback belongs to this exact currently playing occurrence, not an arbitrary row liked in another screen.
        if (current.mediaId == track.id) feedback(kind, track.fullId, played, ctx = current.playContext())
    }

    private fun feedback(type: String, trackId: String? = null, played: Double? = null, from: String? = null, ctx: PlayContext? = null) {
        val uid = session.account?.uid ?: return
        val epoch = api.authEpoch
        val session = ctx?.sessionId ?: sessionId
        if (session.isEmpty() || privateSeeds != null || ctx?.from == PlayContext.PRIVATE_ROOM ||
            !api.active(waveAuthEpoch) || epoch != waveAuthEpoch) return
        if (settings.noReport.value) {
            Log.w(TAG, "волна: $type ${trackId.orEmpty()} (не отправлено: noReport)")
            return
        }
        val batch = ctx?.batchId ?: batchId
        val privacyEpoch = settings.noReport.revision
        if (batch.isEmpty()) return
        scope.launch {
            try {
                if (this@Wave.session.account?.uid != uid || !api.active(epoch) || settings.noReport.value || settings.noReport.revision != privacyEpoch) return@launch
                api.rotorFeedback(session, type, batch, trackId, played, from, uid, epoch)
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
