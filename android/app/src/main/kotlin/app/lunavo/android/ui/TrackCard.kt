package app.lunavo.android.ui

import android.media.AudioManager
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseOutQuad
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButton
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.unit.sp
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.Player
import app.lunavo.android.App
import app.lunavo.android.api.Track
import app.lunavo.android.api.fullArtworkMemoryKey
import app.lunavo.android.api.fullArtworkSide
import app.lunavo.android.api.fullArtworkUrls
import app.lunavo.android.data.OfflineControl
import app.lunavo.android.data.offlineControl
import app.lunavo.android.data.offlinePlan
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.PlayerState
import coil3.Image as CoilImage
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.size.Precision
import coil3.size.Scale
import coil3.toBitmap
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.collectLatest

/** Entire Now Playing body within the measured system-safe area. No vertical scrolling. */
@Composable
internal fun TrackCard(track: Track, state: PlayerState, app: App, open: Boolean, onOpenPage: (String) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        val fontScale = LocalDensity.current.fontScale
        val source by app.saynex.source.collectAsStateWithLifecycle()
        val permission by app.saynex.permission.collectAsStateWithLifecycle()
        val replaced = source?.let { it.trackId == track.id && it.generation == permission.generation &&
            (it.ownerReplacement || permission.enabled && it.entry != null) } == true
        val layout = remember(maxWidth, maxHeight, fontScale) { nowCardLayout(maxWidth.value, maxHeight.value, fontScale) }
        val simpleActions = !layout.actionsOnInfo && layout.cover >= 48f && layout.volume == CardVolume.Separate &&
            expandedTransport(layout.rightWidth - 2f * footerHorizontalInset(layout.rightWidth))
        val volume = rememberMediaVolume()
        var showVolume by remember { mutableStateOf(false) }
        val artwork: @Composable () -> Unit = {
            if (layout.cover > 0f) RoundedCover(track, state, app, open, layout.cover.dp)
        }
        val info: @Composable () -> Unit = { TrackCardInfo(track, state.error, layout.infoHeight.dp, layout.compactInfo, replaced, onOpenPage) }
        val actions: @Composable () -> Unit = {
            if (simpleActions) FeedbackRow(track, app) else CardActions(track, state, app, layout.actionSlots, layout.volume == CardVolume.Popup,
                showTrackMenu = layout.cover < 48f, modifier = if (layout.actionsOnInfo) Modifier.width(48.dp) else Modifier.fillMaxWidth()) { showVolume = true }
        }
        val footer: @Composable () -> Unit = {
            PlaybackFooter(state, app.player, layout.seekHeight.dp, layout.compactSeek, layout.transportHeight.dp,
                layout.footer, layout.rightWidth, volume = if (layout.volume == CardVolume.Inline) volume else null, modes = simpleActions)
        }
        if (layout.horizontal) {
            val wide = layout.width >= 680f && !layout.actionsOnInfo && !layout.actionsOnLeft &&
                maxHeight.value >= layout.rightUsed + layout.infoHeight + layout.gap
            Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.width(layout.leftWidth.dp).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(layout.gap.dp, Alignment.CenterVertically)) {
                    artwork()
                    if (!wide) {
                        if (layout.actionsOnInfo) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.weight(1f)) { info() }; actions()
                        } else { info(); if (layout.actionsOnLeft) actions() }
                    }
                }
                Spacer(Modifier.width((layout.width - layout.leftWidth - layout.rightWidth).coerceAtLeast(0f).dp))
                Column(Modifier.width(layout.rightWidth.dp).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(layout.gap.dp, Alignment.CenterVertically)) {
                    if (wide) info()
                    footer()
                    if (!layout.actionsOnLeft) actions()
                    if (layout.volume == CardVolume.Separate) MediaVolumeSlider(volume, Modifier.fillMaxWidth(), compact = false)
                }
            }
        } else {
            val stageWidth = if (layout.cover >= 312f) layout.cover else layout.width
            Column(Modifier.width(stageWidth.dp).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(layout.gap.dp, Alignment.CenterVertically)) {
                artwork()
                if (layout.actionsOnInfo) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { info() }; actions()
                } else info()
                footer()
                if (!layout.actionsOnInfo) actions()
                if (layout.volume == CardVolume.Separate) MediaVolumeSlider(volume, Modifier.fillMaxWidth(), compact = false)
            }
        }
        if (showVolume) AlertDialog(onDismissRequest = { showVolume = false }, title = { Text("Громкость") },
            text = { MediaVolumeSlider(volume, Modifier.fillMaxWidth(), compact = false) },
            confirmButton = { TextButton(onClick = { showVolume = false }) { Text("Готово") } })
    }
}

/** A clockwise point on the fixed rounded-square perimeter, measured in actual drawing pixels. */
internal fun coverPerimeterPoint(side: Float, radius: Float, phase: Float): Pair<Float, Float> {
    if (side <= 0f) return 0f to 0f
    val r = radius.coerceIn(min(0.5f, side / 2f), side / 2f)
    val straight = side - 2f * r
    val arc = (PI.toFloat() / 2f) * r
    var travel = ((phase % 1f + 1f) % 1f) * 4f * (straight + arc)
    for (edge in 0..3) {
        if (travel <= straight) return when (edge) {
            0 -> (r + travel) to 0f
            1 -> side to (r + travel)
            2 -> (side - r - travel) to side
            else -> 0f to (side - r - travel)
        }
        travel -= straight
        if (travel <= arc || edge == 3) {
            val a = -PI.toFloat() / 2f + edge * PI.toFloat() / 2f + travel.coerceIn(0f, arc) / r
            val cx = if (edge < 2) side - r else r
            val cy = if (edge == 0 || edge == 3) r else side - r
            return (cx + r * cos(a)) to (cy + r * sin(a))
        }
        travel -= arc
    }
    return r to 0f
}

/** Artwork is stationary. Only a short luminous perimeter segment moves; beat pulse is measured, not fabricated. */
@Composable
private fun RoundedCover(track: Track, state: PlayerState, app: App, open: Boolean, side: Dp) {
    val colors = MaterialTheme.colorScheme
    val theme = LocalTheme.current
    val menu = LocalTrackMenu.current
    val spin by app.settings.coverSpin.flow.collectAsStateWithLifecycle()
    val pulse by app.settings.coverPulse.flow.collectAsStateWithLifecycle()
    val moving = spin && state.playing && open
    val motionTime = rememberTime(moving)
    val beat = remember { Animatable(0f) }
    val listening = pulse && open && state.playing
    LaunchedEffect(listening) {
        if (!listening) return@LaunchedEffect beat.snapTo(0f)
        var average = 0f
        app.levels.wanted = true
        try {
            app.levels.level.collectLatest { level ->
                average += (level - average) * .06f
                beat.animateTo(((level - average) * 4f).coerceIn(0f, 1f), tween(110, easing = EaseOutQuad))
            }
        } finally { app.levels.wanted = false }
    }
    val inset = minOf(5.dp, side / 5)
    val corner = ((side - inset * 2) * .065f).coerceIn(0.dp, 26.dp)
    val imageSide = side - inset * 2
    val decodeSide = fullArtworkSide(with(LocalDensity.current) { imageSide.roundToPx() })
    val frame = remember { Path() }
    Box(Modifier.size(side).onGloballyPositioned { theme.bigCover = it }
        .then(if (side >= 48.dp) Modifier.combinedClickable(onClickLabel = "Меню трека", onClick = { menu(track) }, onDoubleClick = { menu(track) }, onLongClick = { menu(track) }) else Modifier),
        contentAlignment = Alignment.Center) {
        Box(Modifier.fillMaxSize().padding(inset).clip(RoundedCornerShape(corner)).background(colors.surfaceContainerHighest), contentAlignment = Alignment.Center) {
            FullTrackArtwork(track, decodeSide, minOf(72.dp, imageSide * .45f))
        }
        Canvas(Modifier.fillMaxSize()) {
            val outer = size.minDimension
            if (outer < 2f) return@Canvas
            val stroke = min(outer / 8f, (1.dp.toPx() + beat.value * .4.dp.toPx())).coerceAtLeast(1f)
            val pad = stroke / 2f
            val sidePx = (outer - 2f * pad).coerceAtLeast(1f)
            val radius = min(sidePx * .065f, 26.dp.toPx())
            drawRoundRect(colors.onSurface.copy(alpha = .20f + .10f * beat.value), Offset(pad,pad), Size(sidePx,sidePx),
                CornerRadius(radius, radius), style = Stroke(stroke))
            if (moving) {
                val phase = motionTime() * .035f
                frame.reset()
                for (i in 0..72) {
                    val (x,y) = coverPerimeterPoint(sidePx, radius, phase + .15f * i / 72f)
                    if (i == 0) frame.moveTo(x + pad, y + pad) else frame.lineTo(x + pad, y + pad)
                }
                drawPath(frame, colors.primary, style = Stroke(stroke * 1.65f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
    }
}

// The full card always fills its frame, even when the only available source is a thumbnail.
internal val fullArtworkContentScale = ContentScale.Crop

@Composable
private fun FullTrackArtwork(track: Track, decodeSide: Int, placeholderSize: Dp) = key(track.fullId, track.coverUri) {
    val context = LocalContext.current
    val loader = SingletonImageLoader.get(context)
    val urls = remember(track.coverUri, decodeSide) { fullArtworkUrls(track.coverUri, decodeSide) }
    val image by produceState<CoilImage?>(null, urls, decodeSide) {
        // Keep the best actual decoded pixels while probing alternatives. INEXACT never fabricates
        // image resolution by upscaling during decode; FILL preserves the shorter edge for cropping.
        for (url in urls) {
            if (value?.let { minOf(it.width, it.height) >= decodeSide } == true) break
            val request = ImageRequest.Builder(context).data(url).size(decodeSide)
                .scale(Scale.FILL).precision(Precision.INEXACT).allowHardware(false)
                .memoryCacheKey(fullArtworkMemoryKey(url, decodeSide)).diskCacheKey(url).build()
            val candidate = (loader.execute(request) as? SuccessResult)?.image
            currentCoroutineContext().ensureActive()
            if (candidate != null && minOf(candidate.width, candidate.height) > (value?.let { minOf(it.width, it.height) } ?: 0)) {
                value = candidate
            }
        }
    }
    val bitmap = remember(image) { image?.toBitmap()?.asImageBitmap() }
    if (bitmap != null) {
        Image(bitmap, contentDescription = null, modifier = Modifier.fillMaxSize(),
            contentScale = fullArtworkContentScale, filterQuality = FilterQuality.High)
    } else {
        // Show the current track's cached mini-player art while the HD request loads or fails offline.
        val preview = track.cover(200)
        var failed by remember(preview) { mutableStateOf(false) }
        if (preview.isEmpty() || failed) Symbol("music_note", size = placeholderSize, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        else AsyncImage(coverRequest(preview), contentDescription = null, modifier = Modifier.fillMaxSize(),
            contentScale = fullArtworkContentScale, onError = { failed = true })
    }
}

@Composable
private fun TrackCardInfo(track: Track, error: String, height: Dp, compact: Boolean, replaced: Boolean, onOpenPage: (String) -> Unit) {
    val colors = MaterialTheme.colorScheme
    var artistsOpen by remember(track.id) { mutableStateOf(false) }
    val displayArtist = error.ifEmpty { track.artists }
    val hasArtist = error.isEmpty() && track.artistRefs.isNotEmpty()
    val hasAlbum = track.albumId.isNotEmpty()
    fun openArtist() {
        if (hasArtist && track.artistRefs.size == 1) onOpenPage("artist:${track.artistRefs[0].id}")
        else if (hasArtist) artistsOpen = true
        else if (hasAlbum) onOpenPage("album:${track.albumId}")
    }
    Box(Modifier.fillMaxWidth().height(height), contentAlignment = Alignment.Center) {
        Column(Modifier.fillMaxSize().padding(horizontal = 5.dp).clip(RoundedCornerShape(4.dp))
            .combinedClickable(enabled = hasArtist || hasAlbum, onClickLabel = if (hasArtist) "Открыть исполнителя" else "Открыть альбом",
                onClick = ::openArtist, onLongClickLabel = "Открыть альбом", onLongClick = if (hasAlbum) ({ onOpenPage("album:${track.albumId}") }) else null),
            horizontalAlignment = Alignment.Start, verticalArrangement = if (compact) Arrangement.Center else Arrangement.Top) {
            Text(if (compact && displayArtist.isNotEmpty()) "${track.title} · $displayArtist" else track.title,
                Modifier.fillMaxWidth(), style = if (compact) MaterialTheme.typography.titleMedium else MaterialTheme.typography.titleLarge.copy(fontSize = 28.sp, lineHeight = 32.sp),
                fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Start)
            if (!compact) Text(displayArtist, Modifier.fillMaxWidth(), style = MaterialTheme.typography.bodyLarge.copy(fontSize = 16.sp, lineHeight = 22.sp),
                color = if (error.isEmpty()) colors.onSurfaceVariant else colors.error, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Start)
            if (replaced && !compact) Text("Заменено", Modifier.clip(CircleShape)
                .background(colors.onSurface.copy(alpha = .12f)).padding(horizontal = 8.dp, vertical = 1.dp),
                style = MaterialTheme.typography.labelSmall, color = colors.onSurface, maxLines = 1)
        }
        DropdownMenu(expanded = artistsOpen, onDismissRequest = { artistsOpen = false }) {
            track.artistRefs.forEach { artist -> DropdownMenuItem(text = { Text(artist.name) },
                onClick = { artistsOpen = false; onOpenPage("artist:${artist.id}") }) }
        }
    }
}

/** Offline and playlist actions remain available through the cover's track menu. */
@Composable
internal fun FeedbackRow(track: Track, app: App) {
    val likedIds by app.library.likedIds.collectAsStateWithLifecycle()
    Row(Modifier.fillMaxWidth().height(48.dp), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
        LikeButton(track, app.library, Modifier.size(48.dp).semantics {
            contentDescription = if (track.id in likedIds) "Убрать отметку Мне нравится" else "Мне нравится"
        }, size = 26.dp)
        IconButton(onClick = { app.library.dislike(track); app.player.next() }, modifier = Modifier.size(48.dp)
            .semantics { contentDescription = "Не рекомендовать" }) { Symbol("thumb_down", size = 26.dp) }
    }
}

private data class CardAction(val icon: String, val label: String, val selected: Boolean = false,
                              val enabled: Boolean = true, val action: () -> Unit)
@Composable
internal fun CardActions(
    track: Track, state: PlayerState, app: App, slots: Int, volumePopup: Boolean,
    showTrackMenu: Boolean = false, modifier: Modifier = Modifier.fillMaxWidth(), showVolume: () -> Unit = {},
) {
    val trackMenu = LocalTrackMenu.current
    val likedIds by app.library.likedIds.collectAsStateWithLifecycle()
    val saved by app.downloads.done.collectAsStateWithLifecycle()
    val queued by app.downloads.pending.collectAsStateWithLifecycle()
    val permission by app.downloads.ownerPermission.collectAsStateWithLifecycle()
    val catalog by app.downloads.ownerCatalog.collectAsStateWithLifecycle()
    val checking by app.downloads.checking.collectAsStateWithLifecycle()
    val offline = offlineControl(offlinePlan(listOf(track), saved.keys, queued.map { it.id }.toSet()) { id ->
        permission.enabled && catalog?.entry(id)?.downloadAllowed == true
    }, checking = checking)
    val liked = track.id in likedIds
    val actions = buildList {
        add(CardAction("shuffle", "Перемешать", state.shuffle, !state.wave, app.player::toggleShuffle))
        add(CardAction("favorite", if (liked) "Убрать отметку Мне нравится" else "Мне нравится", liked) { app.library.toggleLike(track) })
        add(CardAction(if (state.repeat == Player.REPEAT_MODE_ONE) "repeat_one" else "repeat", "Повтор", state.repeat != Player.REPEAT_MODE_OFF, action = app.player::cycleRepeat))
        when (offline) {
            OfflineControl.Save -> add(CardAction("download", "Сохранить офлайн") { app.downloads.enqueue(listOf(track)) })
            OfflineControl.Cancel -> add(CardAction("close", "Отменить скачивание") { app.downloads.remove(listOf(track.id)) })
            OfflineControl.Remove -> add(CardAction("download_done", "Удалить из скачанных", true) { app.downloads.remove(listOf(track.id)) })
            else -> Unit
        }
        add(CardAction("thumb_down", "Не рекомендовать") { app.library.dislike(track); app.player.next() })
        if (volumePopup) add(CardAction("volume_up", "Громкость", action = showVolume))
        if (showTrackMenu) add(CardAction("more_vert", "Меню трека") { trackMenu(track) })
    }
    val visible = if (actions.size <= slots) actions else actions.take((slots - 1).coerceAtLeast(0))
    val overflow = actions.drop(visible.size)
    var more by remember(track.id) { mutableStateOf(false) }
    Row(modifier.height(48.dp), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
        val colors = MaterialTheme.colorScheme
        visible.forEach { action ->
            val savedAction = action.icon == "download" || action.icon == "download_done" || action.icon == "close"
            val fill = when {
                action.selected -> colors.primary
                savedAction -> colors.secondaryContainer
                action.icon == "favorite" || action.icon == "thumb_down" -> colors.surfaceContainerHigh
                else -> colors.surfaceContainer
            }
            val ink = when {
                action.selected -> colors.onPrimary
                savedAction -> colors.onSecondaryContainer
                else -> colors.onSurface
            }
            val modifier = Modifier.size(48.dp).clip(CircleShape).background(fill).semantics { contentDescription = action.label }
            if (action.icon == "favorite") LikeButton(track, app.library, modifier, tintOverride = ink)
            else IconButton(action.action, modifier, enabled = action.enabled) {
                Symbol(action.icon, filled = action.selected, tint = if (action.enabled) ink else ink.copy(alpha = .45f))
            }
        }
        if (overflow.isNotEmpty()) Box {
            IconButton(onClick = { more = true }, modifier = Modifier.size(48.dp).semantics { contentDescription = "Ещё действия" }) { Symbol("more_horiz") }
            DropdownMenu(expanded = more, onDismissRequest = { more = false }) {
                overflow.forEach { action -> DropdownMenuItem(text = { Text(action.label) }, enabled = action.enabled,
                    leadingIcon = { Symbol(action.icon, filled = action.selected) }, onClick = { more = false; action.action() }) }
            }
        }
    }
}

@Composable
internal fun CompactPlaybackFooter(state: PlayerState, player: PlayerConnection, compact: Boolean, extra: (@Composable () -> Unit)? = null) {
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val normalSeek = 48f + 20f * LocalDensity.current.fontScale.coerceAtLeast(1f)
        val short = compact || maxHeight.value < normalSeek + 56f + FOOTER_COMFORT_SPACE
        val seek = if (short) 48f else normalSeek
        val transport = if (short) 48f else 56f
        PlaybackFooter(state, player, seek.dp, short, transport.dp,
            footerSpacing(maxHeight.value, seek, transport), maxWidth.value, extra = extra, modes = expandedTransport(maxWidth.value - 2f * footerHorizontalInset(maxWidth.value, extra != null), extra != null))
    }
}

/** Full card, lyrics and queue use the same measured rounded panel. */
@Composable
private fun PlaybackFooter(
    state: PlayerState, player: PlayerConnection, seekHeight: Dp, compact: Boolean, transportHeight: Dp,
    spacing: FooterSpacing, width: Float, volume: MediaVolume? = null, modes: Boolean = false, extra: (@Composable () -> Unit)? = null,
) {
    Column(Modifier.fillMaxWidth()
        .padding(horizontal = footerHorizontalInset(width, extra != null).dp, vertical = spacing.vertical.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(spacing.gap.dp)) {
        CardSeek(state, player, seekHeight, compact)
        CardTransport(state, player, transportHeight, volume, modes, extra)
    }
}

@Composable
private fun CardSeek(state: PlayerState, player: PlayerConnection, height: Dp, compact: Boolean) {
    val position by produceState(player.positionMs, state.track?.id, state.playing) {
        while (true) { value = player.positionMs; delay(if (state.playing) 200 else 300) }
    }
    var drag by remember(state.attemptIdentity, state.index) { mutableStateOf<Float?>(null) }
    val shown = (drag?.let { (it * state.durationMs).toLong() } ?: position).coerceIn(0L, state.durationMs.coerceAtLeast(0L))
    val fraction = if (state.durationMs > 0) shown.toFloat() / state.durationMs else 0f
    val style = MaterialTheme.typography.labelMedium
    val color = MaterialTheme.colorScheme.onSurfaceVariant
    val progress: @Composable (Modifier) -> Unit = { modifier ->
        WavyProgress(value = { if (state.durationMs <= 0) 0f else (player.positionMs.toFloat() / state.durationMs).coerceIn(0f, 1f) },
            wavy = state.playing && !state.buffering, modifier = modifier.padding(horizontal = 5.dp).semantics {
                contentDescription = "Перемотка, ${formatTime(shown)} из ${formatTime(state.durationMs)}"
                progressBarRangeInfo = ProgressBarRangeInfo(fraction, 0f..1f)
                if (state.durationMs > 0) setProgress { value -> player.seekTo((value.coerceIn(0f,1f) * state.durationMs).toLong(), state.attemptIdentity, state.index) }
            }, thickness = 2.dp, amplitude = 2.dp, wavelength = 58.dp, phaseSpeed = 3f, showCursor = true, cursorRadius = 4.5.dp,
            onDrag = { drag = it }, onSeek = if (state.durationMs > 0) ({ f -> player.seekTo((f * state.durationMs).toLong(), state.attemptIdentity, state.index) }) else null,
            seekKey = state.attemptIdentity to state.index)
    }
    if (compact) BoxWithConstraints(Modifier.fillMaxWidth().height(height)) {
        val timeLabelWidth = maxWidth * .25f
        Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(formatTime(shown), Modifier.widthIn(max = timeLabelWidth), maxLines = 1, overflow = TextOverflow.Ellipsis, style = style, color = MaterialTheme.colorScheme.primary)
            progress(Modifier.weight(1f).height(48.dp))
            Text(formatTime(state.durationMs), Modifier.widthIn(max = timeLabelWidth), maxLines = 1, overflow = TextOverflow.Ellipsis, style = style, color = color)
        }
    } else Column(Modifier.fillMaxWidth().height(height)) {
        progress(Modifier.fillMaxWidth().height(48.dp))
        Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text(formatTime(shown), maxLines = 1, overflow = TextOverflow.Ellipsis, style = style, color = MaterialTheme.colorScheme.primary)
            Text(formatTime(state.durationMs), maxLines = 1, overflow = TextOverflow.Ellipsis, style = style, color = color)
        }
    }
}

@Composable
private fun CardTransport(state: PlayerState, player: PlayerConnection, height: Dp, volume: MediaVolume?, modes: Boolean, extra: (@Composable () -> Unit)? = null) {
    val colors = MaterialTheme.colorScheme
    val buttons: @Composable (Modifier) -> Unit = { modifier ->
        BoxWithConstraints(modifier.height(height)) {
            val playSize = transportButtonSize(maxWidth.value, height.value, extra != null).dp
            Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                val skip: @Composable (Boolean, () -> Unit) -> Unit = { next, action ->
                    val enabled = !next || state.hasNext
                    IconButton(action, Modifier.size(48.dp).semantics { contentDescription = if (next) "Следующий трек" else "Предыдущий трек" }, enabled = enabled) {
                        Box(Modifier.size(minOf(44.dp, playSize - 12.dp)), contentAlignment = Alignment.Center) {
                            Symbol(if (next) "skip_next" else "skip_previous", size = 30.dp, filled = true,
                                tint = if (enabled) colors.onSurface else colors.onSurfaceVariant.copy(alpha = .45f))
                        }
                    }
                }
                if (modes) IconButton(onClick = player::toggleShuffle, enabled = !state.wave, modifier = Modifier.size(48.dp)
                    .semantics { contentDescription = "Перемешать"; stateDescription = if (state.shuffle) "Включено" else "Выключено" }) {
                    Symbol("shuffle", tint = if (state.wave) colors.onSurface.copy(alpha = .38f) else if (state.shuffle) colors.primary else colors.onSurface)
                }
                skip(false, player::previous)
                RoundPlayButton(state.playing, player::togglePlay, size = playSize, visualSize = playSize - 8.dp)
                skip(true, player::next)
                if (modes) IconButton(onClick = player::cycleRepeat, modifier = Modifier.size(48.dp).semantics {
                    contentDescription = "Повтор"; stateDescription = when (state.repeat) {
                        Player.REPEAT_MODE_ONE -> "Один трек"; Player.REPEAT_MODE_ALL -> "Вся очередь"; else -> "Выключено"
                    }
                }) { Symbol(if (state.repeat == Player.REPEAT_MODE_ONE) "repeat_one" else "repeat", tint = if (state.repeat == Player.REPEAT_MODE_OFF) colors.onSurface else colors.primary) }
                extra?.invoke()
            }
        }
    }
    if (volume == null) buttons(Modifier.fillMaxWidth())
    else Row(Modifier.fillMaxWidth().height(height), verticalAlignment = Alignment.CenterVertically) {
        buttons(Modifier.weight(1f)); Spacer(Modifier.width(8.dp)); MediaVolumeSlider(volume, Modifier.weight(.9f), compact = true)
    }
}

private data class MediaVolume(val level: Int, val min: Int, val max: Int, val enabled: Boolean, val set: (Int) -> Unit)
@Composable
private fun rememberMediaVolume(): MediaVolume {
    val context = LocalContext.current
    val manager = remember(context) { context.getSystemService(AudioManager::class.java) }
    val stream = AudioManager.STREAM_MUSIC
    val min = remember(manager) { manager?.getStreamMinVolume(stream) ?: 0 }
    val max = remember(manager) { maxOf(min + 1, manager?.getStreamMaxVolume(stream) ?: 1) }
    var level by remember(manager) { mutableIntStateOf((manager?.getStreamVolume(stream) ?: min).coerceIn(min, max)) }
    LaunchedEffect(manager) {
        while (manager != null) { level = manager.getStreamVolume(stream).coerceIn(min, max); delay(350) }
    }
    return MediaVolume(level, min, max, manager != null && !manager.isVolumeFixed) { requested ->
        if (manager != null && !manager.isVolumeFixed) {
            val next = requested.coerceIn(min,max)
            if (next != level) runCatching { manager.setStreamVolume(stream, next, 0) }.onSuccess { level = next }
        }
    }
}
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MediaVolumeSlider(volume: MediaVolume, modifier: Modifier = Modifier, compact: Boolean) {
    val percent = ((volume.level - volume.min) * 100f / (volume.max - volume.min)).roundToInt()
    var dragged by remember { mutableStateOf<Float?>(null) }
    Row(modifier.height(48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (compact) 4.dp else 8.dp)) {
        Symbol("volume_up", size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        val slider = remember(volume.min, volume.max) { SliderState(value = volume.level.toFloat(),
            trackRange = volume.min.toFloat()..volume.max.toFloat()) }
        slider.value = dragged ?: volume.level.toFloat()
        Slider(state = slider, onValueChange = { dragged = it; volume.set(it.roundToInt()) },
            onValueChangeFinished = { dragged = null }, enabled = volume.enabled,
            modifier = Modifier.weight(1f).semantics { contentDescription = "Громкость"; stateDescription = "$percent процентов" },
            track = {
                val ink = MaterialTheme.colorScheme.primary
                val rail = MaterialTheme.colorScheme.onSurface.copy(alpha = .18f)
                val fraction = ((slider.value - volume.min) / (volume.max - volume.min)).coerceIn(0f, 1f)
                Canvas(Modifier.fillMaxWidth().height(4.dp)) {
                    val y = size.height / 2f
                    drawLine(rail, Offset(0f, y), Offset(size.width, y), size.height, StrokeCap.Round)
                    if (fraction > 0) drawLine(ink, Offset(0f, y), Offset(size.width * fraction, y), size.height, StrokeCap.Round)
                }
            },
            thumb = { Box(Modifier.size(12.dp).background(
                if (volume.enabled) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = .38f),
                CircleShape)) })
        if (!compact) Text("$percent%", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.primary)
    }
}
