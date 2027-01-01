package app.lunavo.android.playback

import android.os.Handler
import android.os.SystemClock
import androidx.media3.common.MediaItem
import androidx.media3.common.Player

/** Кому интересны начало и конец каждого трека: учёт прослушиваний и волна. */
interface PlaybackEvents {
    fun trackStarted(item: MediaItem)

    /** Only while actually playing, with monotonic audible time independent of seeks. */
    fun trackHeard(item: MediaItem, playedSeconds: Double, positionSeconds: Double) {}
    fun trackPaused(item: MediaItem, playedSeconds: Double, positionSeconds: Double) {}
    fun sourceUnavailable(item: MediaItem) {}

    /**
     * [playedSeconds] — сколько трек реально звучал, [endSeconds] — где остановились,
     * [natural] — доигран до конца (а не пропущен).
     */
    fun trackEnded(item: MediaItem, playedSeconds: Double, endSeconds: Double, natural: Boolean)
}

/** Следит за плеером в сервисе и сообщает о начале и конце каждого трека. */
class PlaybackTracker(val player: Player, private val events: List<PlaybackEvents>,
    private val catalogRoute: (MediaItem) -> Boolean = { true }) : Player.Listener {
    private var current: MediaItem? = null
    private var playedMs = 0L
    private var playingSince = 0L   // 0 — сейчас не звучит
    private var endMs = -1L         // позиция, на которой трек покинули
    private var observedPositionMs = -1L
    private var naturalNext = false // следующую смену трека считать доигрыванием

    /** Сколько секунд звучал текущий трек. */
    val playedSeconds: Double
        get() = (playedMs + if (playingSince > 0) SystemClock.elapsedRealtime() - playingSince else 0) / 1000.0

    private val handler = Handler(player.applicationLooper)
    private val tick = object : Runnable {
        override fun run() {
            if (player.isPlaying) { observe(); handler.postDelayed(this, 1000L) }
        }
    }

    private fun observe() {
        val item = current ?: return
        if (player.currentMediaItem == item) observedPositionMs = player.currentPosition
        if (player.isPlaying && player.currentMediaItem == item) {
            if (catalogRoute(item)) events.forEach { it.trackHeard(item, playedSeconds, player.currentPosition / 1000.0) }
            else events.forEach { it.sourceUnavailable(item) }
        }
    }

    init {
        player.addListener(this)
        player.currentMediaItem?.let(::begin)
        if (player.isPlaying) handler.post(tick)
    }

    /** Плавный переход сам переключает трек чуть раньше конца — это доигрывание, а не пропуск. */
    fun expectNaturalEnd() {
        naturalNext = true
        endMs = player.currentPosition
    }

    /** Сервис закрывается: досчитать последний трек. */
    fun release() {
        handler.removeCallbacks(tick)
        player.removeListener(this)
        endMs = player.currentPosition
        finish(natural = false)
    }

    // Приходит раньше onMediaItemTransition — здесь узнаём, где закончился прежний трек
    override fun onPositionDiscontinuity(old: Player.PositionInfo, new: Player.PositionInfo, reason: Int) {
        if (old.mediaItem == current && (reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION || old.mediaItem != new.mediaItem)) {
            endMs = old.positionMs
        } else if (old.mediaItem == current && new.mediaItem == current) {
            // Seeking within an occurrence changes position, not heard time.
            observedPositionMs = new.positionMs
        }
    }

    override fun onMediaItemTransition(item: MediaItem?, reason: Int) {
        val auto = reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO || reason == Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT
        finish(natural = auto || naturalNext)
        naturalNext = false
        item?.let(::begin)
    }

    override fun onIsPlayingChanged(isPlaying: Boolean) {
        val now = SystemClock.elapsedRealtime()
        handler.removeCallbacks(tick)
        if (isPlaying) {
            if (playingSince == 0L) playingSince = now
            observe()
            handler.postDelayed(tick, 1000L)
        } else if (playingSince > 0) {
            playedMs += now - playingSince
            playingSince = 0
            val item = current
            if (item != null && !player.playWhenReady && item == player.currentMediaItem && catalogRoute(item))
                events.forEach { it.trackPaused(item, playedSeconds, player.currentPosition / 1000.0) }
        }
    }

    override fun onPlaybackStateChanged(state: Int) {
        if (state == Player.STATE_ENDED) {
            endMs = player.currentPosition
            finish(natural = true)
        } else if (state == Player.STATE_READY && current == null) {
            player.currentMediaItem?.let(::begin) // очередь доиграла, и её запустили снова
        }
    }

    private fun begin(item: MediaItem) {
        current = item
        playedMs = 0
        playingSince = if (player.isPlaying) SystemClock.elapsedRealtime() else 0
        endMs = -1
        observedPositionMs = player.currentPosition
        events.forEach { it.trackStarted(item) }
        observe()
    }

    private fun finish(natural: Boolean) {
        val item = current ?: return
        val played = playedSeconds
        current = null
        playedMs = 0
        playingSince = 0L
        val end = (if (endMs >= 0L) endMs else observedPositionMs) / 1000.0
        events.forEach { it.trackEnded(item, played, end, natural) }
    }
}
