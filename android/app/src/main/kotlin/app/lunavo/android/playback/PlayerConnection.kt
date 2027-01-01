package app.lunavo.android.playback

import android.content.ComponentName
import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import app.lunavo.android.api.Track
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow

data class PlayerState(
    val track: Track? = null,
    /** Показывать «паузу»: плеер играет или вот-вот заиграет (буферизация не мигает кнопкой). */
    val playing: Boolean = false,
    val buffering: Boolean = false,
    val durationMs: Long = 0,
    val hasNext: Boolean = false,
    val hasPrevious: Boolean = false,
    val shuffle: Boolean = false,
    val repeat: Int = Player.REPEAT_MODE_OFF,
    /** Играет «Моя волна». */
    val wave: Boolean = false,
    /** Место текущего трека в очереди. */
    val index: Int = 0,
    /** Места следующего и предыдущего треков в очереди с учётом перемешивания и повтора; -1 — такого нет. */
    val nextIndex: Int = -1,
    val previousIndex: Int = -1,
    val error: String = "",
    val queueIdentity: String = "",
    val attemptIdentity: String = "",
    val privateWave: Boolean = false,
)

data class QueueEntry(val track: Track, val identity: String)

internal data class SwipeTarget(val track: Track, val forward: Boolean, val from: String, val to: String)

/** Связь интерфейса с плеером в [PlaybackService]: состояние — потоком, команды — методами. */
@OptIn(UnstableApi::class)
class PlayerConnection(
    private val context: Context,
    private val onNonWavePlay: () -> Unit = {},
    private val onWaveTail: (Boolean) -> Unit = {},
) {
    private val _state = MutableStateFlow(PlayerState())
    val state = _state.asStateFlow()

    private var future: ListenableFuture<MediaController>? = null
    private var controller: MediaController? = null
    private var visible = false
    private val main = Handler(Looper.getMainLooper())
    private var retries = 0
    private val retry = Runnable { if (visible) connect() }

    private fun lostConnection() {
        future = null
        controller = null
        _state.value = PlayerState(error = "Нет связи с плеером")
        _queue.value = emptyList()
        if (visible && retries < 4) main.postDelayed(retry, 250L shl retries++)
    }

    /** Очередь в порядке плейлиста (при перемешивании играет вразбивку, но список тот же). */
    private val _queue = MutableStateFlow<List<QueueEntry>>(emptyList())
    val queue = _queue.asStateFlow()

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (player !== controller) return
            publish(player)
            if (events.contains(Player.EVENT_TIMELINE_CHANGED)) publishQueue(player)
        }
    }

    /** Позиция меняется непрерывно, поэтому её не публикуют, а спрашивают. */
    val positionMs: Long get() = controller?.currentPosition ?: 0

    fun connect() {
        visible = true
        if (future != null) return
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val pending = MediaController.Builder(context, token).setListener(object : MediaController.Listener {
            override fun onDisconnected(controller: MediaController) {
                if (controller === this@PlayerConnection.controller) lostConnection()
            }
        }).buildAsync()
        future = pending
        pending.addListener({
            if (future !== pending) return@addListener
            runCatching { pending.get() }.onSuccess {
                controller = it
                retries = 0
                it.addListener(listener)
                publish(it)
                publishQueue(it)
            }.onFailure { lostConnection() }
        }, context.mainExecutor)
    }

    fun disconnect() {
        visible = false
        retries = 0
        main.removeCallbacks(retry)
        controller?.removeListener(listener)
        controller = null
        future?.let(MediaController::releaseFuture)
        future = null
    }

    /** A removed task must not reopen showing the old, released session's mini player. */
    internal fun resetAfterTaskRemoved() {
        disconnect()
        _state.value = PlayerState()
        _queue.value = emptyList()
    }

    /** Играть список с трека [index]; недоступные треки в очередь не попадают. */
    fun play(tracks: List<Track>, index: Int, context: PlayContext, shuffle: Boolean = false): Boolean {
        val player = controller ?: run { if (visible) connect(); return false }
        val from = playableRow(index, tracks.size) { tracks[it].available } ?: return false
        val playable = tracks.filter { it.available }
        if (!context.wave) onNonWavePlay()
        player.repeatMode = safeRepeatMode(player.repeatMode, context.wave)
        player.shuffleModeEnabled = shuffle
        player.setMediaItems(playable.map { it.toMediaItem(context) }, from, 0L)
        player.prepare()
        player.play()
        return true
    }

    /** Перейти к треку очереди под номером [index]. */
    fun playAt(index: Int, expected: String) {
        val player = controller ?: return
        val live = if (index in 0 until player.mediaItemCount) player.getMediaItemAt(index).queueIdentity() else null
        if (!queueActionMatches(index, player.mediaItemCount, player.currentMediaItemIndex, expected, live, false)) return
        player.seekTo(index, 0L)
        player.play()
    }

    fun removeAt(index: Int, expected: String) {
        val player = controller ?: return
        val live = if (index in 0 until player.mediaItemCount) player.getMediaItemAt(index).queueIdentity() else null
        if (queueActionMatches(index, player.mediaItemCount, player.currentMediaItemIndex, expected, live, true)) player.removeMediaItem(index)
    }

    fun togglePlay() {
        val player = controller ?: return
        if (player.currentMediaItem?.playContext()?.wave == true &&
            player.playbackState == Player.STATE_ENDED && !player.hasNextMediaItem() &&
            player.repeatMode != Player.REPEAT_MODE_ONE) onWaveTail(true)
        else Util.handlePlayPauseButtonAction(player)
    }

    fun next() {
        val player = controller ?: return
        if (player.currentMediaItem?.playContext()?.wave == true && !player.hasNextMediaItem()) onWaveTail(false)
        else player.seekToNextMediaItem()
    }

    /** В начале трека — к предыдущему, иначе — в начало текущего. */
    fun previous() = controller?.seekToPrevious()

    internal fun currentOccurrence(): String? = controller?.currentMediaItem?.queueIdentity()

    /** Capture the live neighbouring occurrence, provided playback is still where the drag began. */
    internal fun planSwipe(forward: Boolean, gestureFrom: String): SwipeTarget? {
        val player = controller ?: return null
        val from = player.currentMediaItem?.queueIdentity() ?: return null
        val index = if (forward) player.nextMediaItemIndex else player.previousMediaItemIndex
        val neighbour = if (index in 0 until player.mediaItemCount) player.getMediaItemAt(index) else return null
        val to = neighbour.queueIdentity()
        if (!swipeActionMatches(gestureFrom, to, from, to)) return null
        return SwipeTarget(neighbour.toTrack(), forward, from, to)
    }

    /** Do not skip an extra track if playback/queue changed during the mini-player spring. */
    internal fun commitSwipe(target: SwipeTarget): Boolean {
        val player = controller ?: return false
        val current = player.currentMediaItem?.queueIdentity()
        val index = if (target.forward) player.nextMediaItemIndex else player.previousMediaItemIndex
        val neighbour = if (index in 0 until player.mediaItemCount) player.getMediaItemAt(index).queueIdentity() else null
        if (!swipeActionMatches(target.from, target.to, current, neighbour)) return false
        if (target.forward) player.seekToNextMediaItem() else player.seekToPreviousMediaItem()
        return true
    }

    fun seekTo(positionMs: Long, expectedAttempt: String, expectedIndex: Int): Boolean {
        val player = controller ?: return false
        if (!seekActionMatches(expectedIndex, player.currentMediaItemIndex, expectedAttempt, player.currentMediaItem?.attemptIdentity())) return false
        player.seekTo(positionMs.coerceAtLeast(0L))
        return true
    }

    fun toggleShuffle() {
        controller?.let { it.shuffleModeEnabled = !it.shuffleModeEnabled }
    }

    /** В волне повтор только выбранного трека; в обычных списках можно повторить очередь. */
    fun cycleRepeat() {
        controller?.let {
            it.repeatMode = nextRepeatMode(it.repeatMode, it.currentMediaItem?.playContext()?.wave == true)
        }
    }

    private fun publishQueue(player: Player) {
        _queue.value = List(player.mediaItemCount) { index ->
            val item = player.getMediaItemAt(index)
            QueueEntry(item.toTrack(), item.queueIdentity())
        }
    }

    private fun publish(player: Player) {
        val item = player.currentMediaItem
        val track = item?.toTrack()
        _state.value = PlayerState(
            track = track,
            queueIdentity = item?.queueIdentity().orEmpty(),
            attemptIdentity = item?.attemptIdentity().orEmpty(),
            playing = !Util.shouldShowPlayButton(player),
            buffering = player.playbackState == Player.STATE_BUFFERING,
            durationMs = player.duration.takeIf { it != C.TIME_UNSET && it > 0 } ?: track?.durationMs ?: 0,
            hasNext = player.hasNextMediaItem() || item?.playContext()?.wave == true,
            hasPrevious = player.hasPreviousMediaItem(),
            shuffle = player.shuffleModeEnabled,
            repeat = player.repeatMode,
            wave = item?.playContext()?.wave ?: false,
            privateWave = item?.playContext()?.from == PlayContext.PRIVATE_ROOM,
            index = player.currentMediaItemIndex,
            nextIndex = player.nextMediaItemIndex,
            previousIndex = player.previousMediaItemIndex,
            error = player.playerError?.let { it.cause?.message ?: it.message }.orEmpty(),
        )
    }
}
