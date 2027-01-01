package app.lunavo.android.playback

import app.lunavo.android.data.PlayReporter
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Handler
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import android.net.Uri
import app.lunavo.android.saynex.SaynexStore
import app.lunavo.android.saynex.SaynexPolicy
import app.lunavo.android.data.AuthState
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.collect
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import app.lunavo.android.App
import app.lunavo.android.MainActivity
import java.nio.ByteBuffer
import java.io.IOException

/**
 * Воспроизведение живёт в сервисе: музыка играет при погашенном экране и свёрнутом окне, а система
 * получает уведомление с кнопками, обложку на экране блокировки и управление с гарнитуры.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private val lifetime = PlaybackLifetime()
    private var session: MediaSession? = null
    private lateinit var resolver: TrackUrlResolver
    private var crossfader: Crossfader? = null
    private var permissionJob: Job? = null
    private var catalogJob: Job? = null
    private var accountJob: Job? = null

    override fun onCreate() {
        super.onCreate()
        val app = application as App
        resolver = TrackUrlResolver(app.api, app.settings, app.downloads, app.saynex, lifetime)
        // DefaultDataSource поверх OkHttp: сеть — через общий клиент, скачанные треки — как файлы
        val routed = SaynexDataSourceFactory(
            DefaultDataSource.Factory(this, OkHttpDataSource.Factory(app.http)),
            OkHttpDataSource.Factory(app.saynex.mediaHttp), app.saynex,
        )
        val dataSource = ResolvingDataSource.Factory(routed, resolver)
        val mediaSources = DefaultMediaSourceFactory(dataSource)
        val audio = AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build()
        val player = ExoPlayer.Builder(this, MeteredRenderers(this, app.levels, app.settings))
            .setMediaSourceFactory(mediaSources)
            .setAudioAttributes(audio, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true) // выдернули наушники — пауза
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        player.addListener(Recovery(player))
        player.addListener(object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                if (!lifetime.active) return
                if (events.contains(Player.EVENT_TIMELINE_CHANGED)) resolver.retain(List(player.mediaItemCount, player::getMediaItemAt))
                val item = player.currentMediaItem
                val repeat = safeRepeatMode(player.repeatMode, item?.playContext()?.wave == true)
                if (repeat != player.repeatMode) player.repeatMode = repeat
                val p = app.saynex.permission.value
                app.saynex.publishSource(item?.let { current ->
                    val alternate = resolver.alternate(current)?.takeIf { app.saynex.entryStillValid(current.mediaId, it, resolver.generation(current)) }
                    SaynexStore.Source(
                        current.mediaId, current.localConfiguration?.uri?.toString().orEmpty(),
                        player.playbackState == Player.STATE_READY, alternate, p.generation, resolver.local(current), resolver.ownerLocal(current),
                    )
                })
            }
        })
        val reporter = PlayReporter(app.scope, app.api, app.session, app.settings, resolver::reportable) { app.historyRevision.value++ }
        app.tracker = PlaybackTracker(player, listOf(reporter, app.wave), resolver::reportable)
        crossfader = Crossfader(this, player, mediaSources, audio, app.settings) { app.tracker }
        permissionJob = app.scope.launch {
            var generation = app.saynex.permission.value.generation
            app.saynex.permission.collect { p ->
                if (p.generation != generation) {
                    generation = p.generation
                    recreateQueue(player, currentInvalid = player.currentMediaItem?.let(resolver::alternate) != null)
                }
            }
        }
        catalogJob = app.scope.launch {
            app.saynex.catalog.collect {
                // No restart on unchanged metadata. Invalid preloads and current replacements must
                // reopen their periods, never continue at an offset belonging to different bytes.
                if (resolver.hasInvalidRoutes()) recreateQueue(player, player.currentMediaItem?.let(resolver::invalid) == true)
            }
        }
        // A session boundary must also stop the regular player and its crossfade tail,
        // not only revoke the alternate source. The next account starts with an empty queue.
        accountJob = app.scope.launch {
            val owner = PlaybackOwner(app.session.account?.uid)
            app.session.state.collect { auth ->
                if (owner.update((auth as? AuthState.SignedIn)?.account?.uid,auth is AuthState.SignedOut)) {
                    crossfader?.cancel()
                    player.pause()
                    player.stop()
                    player.clearMediaItems()
                    resolver.clear()
                    app.wave.cancelPendingPlayback()
                    app.saynex.setEnabled(false)
                }
            }
        }

        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaSession.Builder(this, player).setCallback(Callback()).setSessionActivity(open).build()
    }

    private fun recreateQueue(player: ExoPlayer, currentInvalid: Boolean) {
        if (!lifetime.active) return
        val current = player.currentMediaItem ?: return
        val currentIsOrdinary = resolver.alternate(current) == null
        val index = player.currentMediaItemIndex
        val position = if (currentInvalid) 0L else player.currentPosition.coerceAtLeast(0)
        val prepared = player.playbackState != Player.STATE_IDLE
        val play = player.playWhenReady
        val items = List(player.mediaItemCount, player::getMediaItemAt)
        crossfader?.cancel()
        player.stop(); resolver.clear()
        if (index in items.indices) {
            player.setMediaItems(items.mapIndexed { i, item ->
                resolver.attempt(item, ordinaryOnly = i == index && (currentInvalid || currentIsOrdinary))
            }, index, position)
            if (prepared || play) player.prepare()
            player.playWhenReady = play
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? =
        session.takeIf { lifetime.active }

    /** Смахивание задачи из недавних — явное закрытие, не обычное сворачивание. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        val app = application as App
        app.player.resetAfterTaskRemoved()
        closePlayback()
        // Release external controllers before stopping; the service is exported for system controls.
        stopForeground(STOP_FOREGROUND_REMOVE)
        pauseAllPlayersAndStopSelf()
    }

    override fun onDestroy() {
        closePlayback()
        super.onDestroy()
    }

    private fun closePlayback() {
        if (!lifetime.close()) return
        val app = application as App
        permissionJob?.cancel()
        catalogJob?.cancel()
        accountJob?.cancel()
        val mediaSession = session
        val player = mediaSession?.player
        player?.pause()
        app.saynex.cancelPlaybackRequests()
        // The crossfade tail is a second player; cancel its handler and release it too.
        crossfader?.release()
        crossfader = null
        app.tracker?.release()
        app.tracker = null
        app.wave.cancelPendingPlayback()
        app.saynex.publishSource(null)
        session = null
        mediaSession?.let {
            if (it in sessions) removeSession(it)
            it.release()
        }
        player?.stop()
        player?.release()
        if (::resolver.isInitialized) resolver.clear()
    }

    private inner class Callback : MediaSession.Callback {
        /** Адрес источника по пути от интерфейса к сервису теряется — восстанавливаем по идентификатору. */
        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> =
            Futures.immediateFuture(if (lifetime.active) mediaItems.mapTo(ArrayList()) { resolver.attempt(it) } else ArrayList())
    }

    /** Трек не открылся: сначала ещё раз с новой ссылкой, затем — следующий (но не бесконечно). */
    private inner class Recovery(private val player: ExoPlayer) : Player.Listener {
        private var retried: String? = null
        private var failures = 0

        override fun onPlayerError(error: PlaybackException) {
            if (!lifetime.active) return
            val item = player.currentMediaItem ?: return
            val id = item.mediaId
            if (resolver.alternate(item) != null) {
                // A failed alternate is retried once as the authenticated original, from the start.
                crossfader?.cancel()
                (application as App).saynex.publishSource(null)
                val index = player.currentMediaItemIndex
                val play = player.playWhenReady
                val ordinary = resolver.attempt(item, ordinaryOnly = true)
                resolver.discard(item)
                player.replaceMediaItem(index, ordinary)
                player.seekTo(index, 0)
                player.prepare()
                player.playWhenReady = play
                retried = null
                return
            }
            resolver.forget(item)
            if (retried != id) {
                retried = id
                player.prepare()
            } else if (player.hasNextMediaItem() && ++failures <= MAX_SKIPS) {
                player.seekToNextMediaItem()
                player.prepare()
            }
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isPlaying) failures = 0
        }
    }

    private companion object {
        const val MAX_SKIPS = 3
    }
}

/** The alternate is never opened with the shared Yandex HTTP client. */
@OptIn(UnstableApi::class)
private class SaynexDataSourceFactory(
    private val ordinary: DataSource.Factory, private val alternate: DataSource.Factory, private val saynex: SaynexStore,
) : DataSource.Factory {
    override fun createDataSource(): DataSource = object : DataSource {
        private var delegate: DataSource? = null
        private var alternatePermit: Pair<String, String?>? = null
        private val listeners = mutableListOf<TransferListener>()
        override fun addTransferListener(transferListener: TransferListener) {
            listeners += transferListener
            delegate?.addTransferListener(transferListener)
        }
        override fun open(dataSpec: DataSpec): Long {
            val url = dataSpec.uri.toString()
            val isAlternate = url.startsWith(SaynexPolicy.ROOT)
            val permit = dataSpec.httpRequestHeaders[SaynexPolicy.PERMIT_HEADER]
            if (isAlternate && !saynex.mediaAllowed(url, permit)) throw IOException("Замена больше недоступна")
            alternatePermit = if (isAlternate) url to permit else null
            val factory = if (isAlternate) alternate else ordinary
            val source = factory.createDataSource()
            delegate = source
            listeners.forEach(source::addTransferListener)
            return source.open(dataSpec)
        }
        override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
            fun checkPermit() { alternatePermit?.let { (url, permit) ->
                if (!saynex.mediaAllowed(url, permit)) throw IOException("Замена больше недоступна")
            } }
            checkPermit()
            val count = checkNotNull(delegate).read(buffer, offset, length)
            checkPermit()
            return count
        }
        override fun getUri(): Uri? = delegate?.uri
        override fun getResponseHeaders(): Map<String, List<String>> = delegate?.responseHeaders.orEmpty()
        override fun close() { try { delegate?.close() } finally { delegate = null; alternatePermit = null } }
    }
}

/** Обычный набор декодеров, но звук по пути к динамику ещё и измеряется — см. [LevelMeter]. */
@OptIn(UnstableApi::class)
private class MeteredRenderers(context: Context, private val meter: LevelMeter, settings: app.lunavo.android.data.Settings) : LunavoAudioRenderers(context, settings) {
    override fun buildAudioRenderers(
        context: Context,
        extensionRendererMode: Int,
        mediaCodecSelector: MediaCodecSelector,
        enableDecoderFallback: Boolean,
        audioSink: AudioSink,
        eventHandler: Handler,
        eventListener: AudioRendererEventListener,
        out: ArrayList<Renderer>,
    ) {
        out.add(
            object : MediaCodecAudioRenderer(context, codecAdapterFactory, mediaCodecSelector, enableDecoderFallback, eventHandler, eventListener, audioSink) {
                private var seenUs = Long.MIN_VALUE

                override fun processOutputBuffer(
                    positionUs: Long,
                    elapsedRealtimeUs: Long,
                    codec: MediaCodecAdapter?,
                    buffer: ByteBuffer?,
                    bufferIndex: Int,
                    bufferFlags: Int,
                    sampleCount: Int,
                    bufferPresentationTimeUs: Long,
                    isDecodeOnlyBuffer: Boolean,
                    isLastBuffer: Boolean,
                    format: Format,
                ): Boolean {
                    // один и тот же буфер приходит повторно, пока его не примет звуковой выход
                    if (buffer != null && !isDecodeOnlyBuffer && bufferPresentationTimeUs != seenUs) {
                        seenUs = bufferPresentationTimeUs
                        meter.push(buffer, format.sampleRate, format.channelCount, (bufferPresentationTimeUs - positionUs) / 1000)
                    }
                    return super.processOutputBuffer(
                        positionUs, elapsedRealtimeUs, codec, buffer, bufferIndex, bufferFlags, sampleCount,
                        bufferPresentationTimeUs, isDecodeOnlyBuffer, isLastBuffer, format,
                    )
                }
            },
        )
    }
}
