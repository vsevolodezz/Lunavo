package app.lunavo.android.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import android.widget.Toast
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.App
import app.lunavo.android.api.Track
import app.lunavo.android.lyrics.LyricLine
import app.lunavo.android.lyrics.Lyrics
import app.lunavo.android.lyrics.LyricsState
import app.lunavo.android.lyrics.LyricsQuery
import app.lunavo.android.lyrics.LyricsMode
import app.lunavo.android.lyrics.UnisonCredit
import app.lunavo.android.playback.PlayerConnection
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.sin
import kotlinx.coroutines.delay

/**
 * Синхронный текст играющего трека с подсветкой текущего слова. Активная строка
 * держится в верхней трети. Неактивные строки компактны и читаемы, паузы — три фигуры. Нажатие на строку — перемотка к ней.
 * Пока текст листают руками, автопрокрутка ждёт.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LyricsView(track: Track, app: App, playing: Boolean, modifier: Modifier = Modifier) {
    val source by app.saynex.source.collectAsStateWithLifecycle()
    val permission by app.saynex.permission.collectAsStateWithLifecycle()
    val catalog by app.saynex.catalog.collectAsStateWithLifecycle()
    val playerState by app.player.state.collectAsStateWithLifecycle()
    val current = source?.takeIf { it.trackId == track.id && it.generation == permission.generation }
    val mode = LyricsMode.forRecording(permission.enabled && current?.entry != null, current?.ownerReplacement == true)
    val replacement = mode == LyricsMode.Replacement
    val potentialReplacement = app.downloads.ownerReplacement(track.id) || permission.enabled && (catalog == null || catalog?.media?.containsKey(track.id) == true)
    if (!replacement && potentialReplacement && current?.ready != true && playerState.error.isEmpty()) {
        // Resolve the playback recording before selecting a text provider: no original lyrics flash.
        // The departed query's DisposableEffect cancels its own request; never cancel a newer query.
        Box(modifier, contentAlignment = Alignment.Center) { LoadingIndicator(Modifier.size(56.dp)) }
        return
    }
    val directUrl = if (replacement && current?.local == false) catalog?.texts?.get(track.id) else null
    val duration = if (replacement) playerState.durationMs.takeIf { it > 0 } ?: track.durationMs else track.durationMs
    val query = LyricsQuery(track.id, mode, duration,
        if (replacement) current?.attempt.orEmpty() else "", directUrl)
    val store = app.lyrics
    val state by store.state.collectAsStateWithLifecycle()
    fun request(force: Boolean = false) {
        store.request(track, query, force) {
            if (replacement && current != null && directUrl != null) app.saynex.lyricText(current, directUrl) else null
        }
    }
    LaunchedEffect(query) { request() }
    DisposableEffect(query) { onDispose {
        store.cancel(query)
        if (replacement) current?.attempt?.let(app.saynex::cancelText)
    } }
    Box(modifier, contentAlignment = Alignment.Center) {
        val result = state
        when {
            result is LyricsState.Found && result.query == query -> {
                val lyrics = result.lyrics
                val attempt = playerState.attemptIdentity.takeIf { playerState.track?.fullId == track.fullId }.orEmpty()
                key(query, attempt, playerState.index) {
                    if (lyrics.lines.isNotEmpty()) SyncedLyrics(lyrics, app.player, playing, attempt, playerState.index)
                    else {
                        val plainLines = remember(lyrics) { lyrics.plainText.lines() }
                        val ink = rememberLyricsVisuals().active
                        LazyColumn(Modifier.fillMaxSize().lyricsEdge(), contentPadding = PaddingValues(top = 12.dp, bottom = 36.dp)) {
                            itemsIndexed(plainLines) { _, line ->
                                Text(line, Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 7.dp),
                                    style = MaterialTheme.typography.bodyLarge.copy(fontSize = 20.sp, lineHeight = 27.sp),
                                    color = ink)
                            }
                            lyrics.credit?.let { credit -> item { LyricsCredits(credit) } }
                            if (lyrics.source == "Kugou") item { LyricsLink("Kugou · Better Lyrics", "https://docs.betterlyrics.org/docs/providers") }
                        }
                    }
                }
            }
            result is LyricsState.Missing && result.query == query -> EmptyState(
                icon = "lyrics", title = "Текст не найден", shape = Shapes.Flower6,
                actionText = "Повторить", onAction = { request(true) },
            )
            else -> LoadingIndicator(Modifier.size(56.dp))
        }
    }
}

@Composable
private fun SyncedLyrics(lyrics: Lyrics, player: PlayerConnection, playing: Boolean, expectedAttempt: String, expectedIndex: Int) {
    val lines = lyrics.lines
    val ink = rememberLyricsVisuals()
    val listState = rememberLazyListState()

    // Позиция — раз в кадр, пока играет: её читают только заливаемые строки и расчёт номера строки.
    // Плеер время от времени поправляет свою оценку позиции, в том числе назад, — заливка от этого
    // дёргалась. Поэтому между кадрами время идёт по часам, мелкое расхождение подтягивается плавно
    // и без шагов назад, а перемотка (расхождение больше 0,3 с) применяется скачком — как на десктопе.
    var position by remember { mutableFloatStateOf(player.positionMs / 1000f) }
    LaunchedEffect(playing) {
        position = player.positionMs / 1000f
        if (!playing) {
            while (true) {
                delay(250)
                position = player.positionMs / 1000f
            }
        }
        var last = withFrameNanos { it }
        while (true) {
            val now = withFrameNanos { it }
            val predicted = position + (now - last) / 1e9f
            last = now
            val error = player.positionMs / 1000f - predicted
            position = if (abs(error) > 0.3f) predicted + error else max(position, predicted + error * 0.06f)
        }
    }
    val active by remember(lines, playing) {
        derivedStateOf { focusLyricIndex(lines.size, position, playing) { lines[it].start } }
    }
    val dragged by listState.interactionSource.collectIsDraggedAsState()
    var holdUntil by remember { mutableLongStateOf(0L) }
    LaunchedEffect(dragged) { if (dragged) holdUntil = Long.MAX_VALUE else if (holdUntil != 0L) holdUntil = System.currentTimeMillis() + HOLD_MS }
    LaunchedEffect(active, holdUntil) {
        val wait = holdUntil - System.currentTimeMillis()
        if (wait > HOLD_MS) return@LaunchedEffect // текст держат пальцем
        if (wait > 0) delay(wait)
        if (active < 0) { listState.scrollToItem(0); return@LaunchedEffect }
        // At the start follow from the top; only scroll when enough preceding text exists.
        val viewport = listState.layoutInfo.viewportSize.height
        if (active == 0) listState.animateScrollToItem(0)
        else listState.animateScrollToItem(active, scrollOffset = -(viewport * ANCHOR).toInt())
    }

    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize().lyricsEdge(),
        contentPadding = PaddingValues(top = 12.dp, bottom = 36.dp),
    ) {
        itemsIndexed(lines) { index, line ->
            if (line.gap) {
                Gap(line, isActive = index == active, position = { position }, modifier = Modifier)
            } else {
                Line(
                    line = line,
                    filling = index == active,
                    past = index < active,
                    ink = ink,
                    position = { position },
                    onClick = { player.seekTo((line.start * 1000).toLong(), expectedAttempt, expectedIndex) },
                    modifier = Modifier,
                )
            }
        }
        lyrics.credit?.let { credit -> item { LyricsCredits(credit) } }
        if (lyrics.source == "Kugou") item { LyricsLink("Kugou · Better Lyrics", "https://docs.betterlyrics.org/docs/providers") }
    }
}

@Composable
private fun LyricsCredits(credit: UnisonCredit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth()) {
        LyricsLink("Lyrics from Unison", credit.songUrl)
        LyricsLink(credit.name, credit.curatorUrl)
    }
}

@Composable
private fun LyricsLink(label: String, url: String) {
    val handler = LocalUriHandler.current
    val context = LocalContext.current
    TextButton(onClick = {
        runCatching { handler.openUri(url) }.onFailure {
            Toast.makeText(context, "Не удалось открыть ссылку", Toast.LENGTH_SHORT).show()
        }
    }) { Text(label) }
}

/** Fade the last few pixels, not the first visible lyric or the entire final line. */
private fun Modifier.lyricsEdge(): Modifier = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        drawRect(Brush.verticalGradient(listOf(Color.Black, Color.Transparent),
            startY = (size.height - 16.dp.toPx()).coerceAtLeast(0f), endY = size.height.coerceAtLeast(1f)),
            blendMode = BlendMode.DstIn)
    }

@Composable
private fun Line(line: LyricLine, filling: Boolean, past: Boolean, ink: LyricsVisuals, position: () -> Float, onClick: () -> Unit, modifier: Modifier) {
    val latestPosition by rememberUpdatedState(position)
    val phases by remember(line, filling) {
        derivedStateOf {
            if (!filling) emptyList() else {
                val now = latestPosition()
                line.words.map { lyricWordPhase(now, it.start, it.end) }
            }
        }
    }
    val text = remember(line, filling, past, ink, phases) {
        buildAnnotatedString {
            line.words.forEachIndexed { index, word ->
                val color = if (!filling) {
                    if (past) ink.past else ink.upcoming
                } else when (phases[index]) {
                    LyricWordPhase.Completed -> ink.active
                    LyricWordPhase.Current -> ink.currentWord
                    LyricWordPhase.Upcoming -> ink.upcoming
                }
                withStyle(SpanStyle(color = color)) { append(word.text) }
            }
        }
    }
    Text(
        text,
        modifier
            .fillMaxWidth().heightIn(min = 48.dp)
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClick,
                onClickLabel = "Перейти к строке")
            .semantics { selected = filling }
            .padding(vertical = 6.dp)
            .drawBehind {
                if (filling) drawRoundRect(ink.bar, Offset(1.dp.toPx(), 2.dp.toPx()),
                    Size(3.dp.toPx(), (size.height - 4.dp.toPx()).coerceAtLeast(0f)), CornerRadius(1.5.dp.toPx()))
            }
            .padding(start = 13.dp, end = 3.dp),
        style = if (filling) MaterialTheme.typography.headlineSmall.copy(fontWeight = FontWeight.Bold, fontSize = 28.sp, lineHeight = 33.sp)
            else MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Normal, fontSize = 20.sp, lineHeight = 27.sp),
    )
}

/** Пауза: вместо точек — три маленькие фигуры, которые «наливаются» по очереди и медленно вращаются. */
@Composable
private fun Gap(line: LyricLine, isActive: Boolean, position: () -> Float, modifier: Modifier) {
    val color = MaterialTheme.colorScheme.onSurface
    AnimatedVisibility(isActive, modifier, enter = expandVertically(tween(SCROLL_MS)) + fadeIn(tween(300)), exit = shrinkVertically(tween(SCROLL_MS)) + fadeOut(tween(300))) {
        val progress = { ((position() - line.start) / (line.end - line.start).coerceAtLeast(0.1f)).coerceIn(0f, 1f) }
        val lit by remember(line) { derivedStateOf { (progress() * 3).toInt() } }
        Row(
            Modifier.padding(horizontal = 6.dp, vertical = 14.dp).graphicsLayer {
                val now = position()
                val breathe = 1f + 0.09f * sin(now * 2 * PI.toFloat() / 1.9f)
                val tail = ((line.end - now) / 0.45f).coerceIn(0f, 1f)
                val scale = breathe * (0.35f + 0.65f * (1f - (1f - tail) * (1f - tail) * (1f - tail)))
                scaleX = scale
                scaleY = scale
                transformOrigin = TransformOrigin(0f, 0.5f)
            },
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            GAP_SHAPES.forEachIndexed { index, shape ->
                MorphShape(
                    if (lit > index) Shapes.Cookie9 else shape,
                    color,
                    Modifier.size(16.dp).graphicsLayer { alpha = DIM + (1f - DIM) * (progress() * 3 - index).coerceIn(0f, 1f) },
                    rotation = { position() * (if (index % 2 == 1) -40f else 50f) + index * 30f },
                )
            }
        }
    }
}

private val GAP_SHAPES = listOf(Shapes.Cookie4, Shapes.Clover4, Shapes.Cookie6)
private const val ANCHOR = 0.3f     // где держится активная строка, доля высоты
private const val DIM = 0.35f       // ещё не спетое
private const val SCROLL_MS = 700
private const val HOLD_MS = 3000L   // сколько автопрокрутка ждёт после ручной
