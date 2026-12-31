package app.lunavo.android.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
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
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.unit.sp
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.App
import app.lunavo.android.api.Track
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.PlayerState
import app.lunavo.android.playback.SwipeTarget
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Плавающий мини-плеер-пилюля: обложка в фигуре (рамка вращается, пока играет), название, волнистый
 * прогресс, лайк и управление. Нажатие раскрывает полный плеер — [onOpen] получает центр обложки,
 * из которого вырастает «окно». Пилюлю можно смахнуть: влево — следующий трек, вправо — предыдущий;
 * она уезжает за пальцем, а следом въезжает пилюля соседнего трека.
 */
@Composable
fun MiniPlayer(state: PlayerState, app: App, onOpen: (Offset) -> Unit, modifier: Modifier = Modifier) {
    val track = state.track ?: return
    val theme = LocalTheme.current
    val player = app.player
    val queue by player.queue.collectAsStateWithLifecycle()
    val next = queue.getOrNull(state.nextIndex)?.takeIf { it.identity != state.queueIdentity }?.track
    val previous = queue.getOrNull(state.previousIndex)?.takeIf { it.identity != state.queueIdentity }?.track
    val scope = rememberCoroutineScope()
    var offset by remember { mutableFloatStateOf(0f) }
    // Куда тянут: -1 — к следующему (пилюля едет влево), 1 — к предыдущему
    val pull by remember { derivedStateOf { if (offset < 0f) -1 else if (offset > 0f) 1 else 0 } }
    // Трек, на который только что перелистнули: плеер сообщит о смене чуть позже, а пилюля уже на месте
    var held by remember { mutableStateOf<SwipeTarget?>(null) }
    LaunchedEffect(held, state.queueIdentity) {
        val target = held ?: return@LaunchedEffect
        if (target.from == state.queueIdentity) delay(1500)
        if (held == target) held = null
    }
    val waiting = held?.takeIf { it.from == state.queueIdentity }
    val shown = waiting?.track ?: track
    var width by remember { mutableIntStateOf(0) }
    val density = LocalDensity.current
    val dockHeight = lunavoDockHeight(density.fontScale).dp
    val gap = with(density) { 12.dp.toPx() }
    val flick = with(density) { 200.dp.toPx() } // бросок: хватает короткого быстрого движения
    var cover by remember { mutableStateOf(Offset.Zero) }
    // Доводка после отпускания и перелистывание, которое она завершит: трек и направление
    var settle by remember { mutableStateOf<Job?>(null) }
    var turning by remember { mutableStateOf<SwipeTarget?>(null) }
    // Сам жест: идёт ли он и сколько пилюля прошла под пальцем
    var dragging by remember { mutableStateOf(false) }
    var travel by remember { mutableFloatStateOf(0f) }
    var gestureFrom by remember { mutableStateOf("") }
    // Соседняя пилюля становится текущей: подменяем их в одном кадре и только тогда переключаем трек.
    // [at] — где она в этот миг стоит (0 — доехала до места)
    fun turn(at: Float) {
        val target = turning ?: return
        turning = null
        if (player.commitSwipe(target)) {
            held = target
            offset = at
        } else offset = 0f
    }
    LaunchedEffect(state.queueIdentity) {
        if (turning?.let { it.from != state.queueIdentity } == true) {
            settle?.cancel()
            settle = null
            turning = null
            offset = 0f
        }
    }
    Box(
        modifier.fillMaxWidth().height(dockHeight).onSizeChanged { width = it.width }.draggable(
            state = rememberDraggableState { delta ->
                if (!dragging) {
                    // новое касание не ждёт конца доводки: перелистывание завершается сразу, а пилюля остаётся под пальцем.
                    // Делается здесь, а не в onDragStarted: тот срабатывает на кадр позже, и начало движения терялось бы
                    dragging = true
                    travel = 0f
                    settle?.cancel()
                    settle = null
                    turning?.let { target -> turn(offset + if (target.forward) width + gap else -(width + gap)) }
                    gestureFrom = player.currentOccurrence().orEmpty()
                }
                // тянуть некуда — пилюля поддаётся, но туго
                val stuck = (offset + delta < 0f && next == null) || (offset + delta > 0f && previous == null)
                offset += if (stuck) delta * 0.2f else delta
                travel += delta
            },
            orientation = Orientation.Horizontal,
            onDragStopped = { velocity ->
                dragging = false
                val step = width + gap
                // судим по самому жесту, а не по месту пилюли: её могли подхватить посреди доводки
                val moved = travel
                val forward = moved < 0f
                val along = if (forward) -velocity else velocity // скорость в сторону перелистывания
                val far = along > -flick && (abs(moved) > step * 0.2f || along > flick)
                // сосед — из самого плеера: после только что завершённого перелистывания состояние ещё старое
                val to = if (far) player.planSwipe(forward, gestureFrom) else null
                gestureFrom = ""
                turning = to
                settle = scope.launch {
                    animate(offset, if (to == null) 0f else if (forward) -step else step, velocity, spring(dampingRatio = 0.9f, stiffness = 420f)) { value, _ ->
                        offset = value
                    }
                    turn(0f)
                    settle = null
                }
            },
        ),
    ) {
        Pill(
            track = shown,
            state = state,
            app = app,
            current = waiting == null,
            live = waiting == null,
            onOpen = if (waiting == null) ({ onOpen(cover) }) else null,
            modifier = Modifier.graphicsLayer { translationX = offset },
            dockHeight = dockHeight,
            coverModifier = Modifier.onGloballyPositioned {
                cover = it.boundsInRoot().center
                theme.miniCover = it
            },
        )
        val neighbour = if (pull < 0) next else if (pull > 0) previous else null
        if (neighbour != null) {
            Pill(
                track = neighbour,
                state = state,
                app = app,
                current = false,
                live = false,
                onOpen = null,
                dockHeight = dockHeight,
                modifier = Modifier.graphicsLayer { translationX = offset - pull * (width + gap) },
            )
        }
    }
}

/**
 * Сама пилюля. [current] — она стоит на месте играющего трека: вращается рамка, показаны ошибка и загрузка;
 * иначе это сосед по очереди. Прогресс идёт, только когда в ней и правда играющий трек.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Pill(
    track: Track,
    state: PlayerState,
    app: App,
    current: Boolean,
    live: Boolean,
    onOpen: (() -> Unit)?,
    modifier: Modifier,
    coverModifier: Modifier = Modifier,
    dockHeight: androidx.compose.ui.unit.Dp = 72.dp,
) {
    val colors = MaterialTheme.colorScheme
    val player = app.player
    val menu = LocalTrackMenu.current
    val haptics = LocalHapticFeedback.current
    Surface(modifier = modifier.fillMaxWidth().height(dockHeight), shape = CircleShape,
        color = colors.surfaceContainer, shadowElevation = 3.dp) {
        Row(Modifier.combinedClickable(enabled = onOpen != null, onClick = { onOpen?.invoke() }, onDoubleClick = { menu(track) }, onLongClick = {
            haptics.performHapticFeedback(HapticFeedbackType.LongPress); menu(track)
        }).padding(start = 9.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundedArtwork(track.cover(200), Modifier.size(48.dp).then(coverModifier), corner = 14.dp)
            Spacer(Modifier.width(8.dp))
            Column(Modifier.weight(1f)) {
                val error = state.error.takeIf { live }.orEmpty()
                Text(track.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(error.ifEmpty { track.artists }, style = MaterialTheme.typography.bodySmall,
                    color = if (error.isEmpty()) colors.onSurfaceVariant else colors.error, maxLines = 1, overflow = TextOverflow.Ellipsis)
                WavyProgress(value = { if (live) fraction(player.positionMs, state.durationMs) else 0f },
                    wavy = live && state.playing, modifier = Modifier.fillMaxWidth().height(10.dp), thickness = 3.dp,
                    amplitude = 2.dp, wavelength = 28.dp, phaseSpeed = 5f, showCursor = true)
            }
            Spacer(Modifier.width(4.dp))
            Box(Modifier.size(52.dp), contentAlignment = Alignment.Center) {
                RoundPlayButton(live && state.playing, player::togglePlay, size = 52.dp, enabled = current)
                if (current && live && state.buffering) LoadingIndicator(Modifier.requiredSize(60.dp).alpha(.5f), color = colors.primary)
            }
            IconButton(onClick = { player.next() }, enabled = current && state.hasNext,
                modifier = Modifier.size(48.dp).semantics { contentDescription = "Следующий трек" }) { Symbol("skip_next", filled = true) }
        }
    }
}

/**
 * Полноэкранный плеер. Раскрывается через «окно» — случайную фигуру MD3 Expressive: фаза 1 — фигура
 * быстро вращается и растёт из маленькой (на обложке мини-плеера, [origin]) до средней, уходя к центру;
 * фаза 2 — растёт на весь экран, пока весь экран не окажется внутри неё. Закрытие — тот же путь обратно.
 * [tab] — что показано вместо обложки: "" — обложка, lyrics — текст, queue — очередь; выбор хранит вызывающий,
 * так что открытый текст остаётся открытым и после сворачивания плеера.
 * [onOpenPage] — перейти на страницу исполнителя или альбома (плеер при этом сворачивается).
 */
@Composable
fun NowPlaying(
    open: Boolean,
    origin: Offset,
    state: PlayerState,
    app: App,
    direction: Int,
    tab: String,
    onTab: (String) -> Unit,
    onClose: () -> Unit,
    onOpenPage: (String) -> Unit,
) {
    val reveal = remember { Animatable(0f) }
    val window = Shapes.SoftSquare
    LaunchedEffect(open) {
        // кривые — у каждой фазы свои, см. ниже
        reveal.animateTo(if (open) 1f else 0f, tween(if (open) 820 else 620, easing = LinearEasing))
    }
    val visible by remember { derivedStateOf { reveal.value > 0f } }
    val track = state.track
    if (track == null || !(visible || open)) return

    val colors = MaterialTheme.colorScheme
    val theme = LocalTheme.current
    val path = remember { Path() }
    Box(
        Modifier
            .fillMaxSize()
            // в самом конце сворачивания содержимое гаснет — без «обрубка» в крошечной фигуре
            .graphicsLayer { alpha = min(1f, reveal.value / 0.12f) }
            .drawWithContent {
                val r = reveal.value
                if (r >= 1f) return@drawWithContent drawContent()
                val e1 = inOut(min(1f, r / SPLIT))
                val e2 = inOut(max(0f, (r - SPLIT) / (1 - SPLIT)))
                val small = 36.dp.toPx()
                val medium = 0.42f * size.minDimension
                // во впадинах фигура уже описанного круга — берём с запасом, чтобы углы экрана оказались внутри
                val full = 2 * 1.6f * hypot(size.width / 2, size.height / 2)
                val d = if (r > SPLIT) medium + (full - medium) * e2 else small + (medium - small) * e1
                val at = Offset(origin.x + (size.width / 2 - origin.x) * e1, origin.y + (size.height / 2 - origin.y) * e1)
                path.outline(window.radii, window.radii, 0f, Size(d, d), 240 * e1 + 50 * e2, center = at)
                clipPath(path) { this@drawWithContent.drawContent() }
            }
            .pointerInput(Unit) { detectTapGestures { } } // не пропускать нажатия к приложению под плеером
            .background(colors.surface),
    ) {
        val settings = app.settings
        val mode by settings.backdropMode.flow.collectAsStateWithLifecycle()
        val blur by settings.nowPlayingBlur.flow.collectAsStateWithLifecycle()
        val drift by settings.nowPlayingDrift.flow.collectAsStateWithLifecycle()
        // Фон: размытая обложка + вуаль цвета темы
        CoverBackdrop(mode, blur, drift, running = open && state.playing, modifier = Modifier.fillMaxSize())
        val veil = if (tab == "lyrics") rememberLyricsVisuals().veil else if (theme.dark) .78f else .72f
        Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(
            colors.surface.copy(alpha = veil),
            colors.surface.copy(alpha = max(veil, if (theme.dark) .95f else .92f)),
        ))))

        val shift = with(LocalDensity.current) { 80.dp.roundToPx() }
        val fontScale = LocalDensity.current.fontScale
        BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
            val padding = if (maxWidth < 340.dp) 8.dp else if (maxWidth > 600.dp) 24.dp else 16.dp
            val headerWidth = maxWidth - padding * 2
            val narrow = headerWidth < 300.dp || fontScale > 1.3f
            Column(Modifier.fillMaxSize().padding(horizontal = padding), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.fillMaxWidth().height(52.dp)) {
                    IconButton(onClick = onClose, modifier = Modifier.align(Alignment.CenterStart).size(48.dp)
                        .semantics { contentDescription = "Свернуть плеер" }) { Symbol("keyboard_arrow_down", size = 28.dp) }
                    val segmentWidth = minOf(if (narrow) 160.dp else 208.dp, headerWidth - 52.dp)
                    Row(Modifier.align(if (segmentWidth + 96.dp <= headerWidth) Alignment.Center else Alignment.CenterEnd)
                        .width(segmentWidth.coerceAtLeast(0.dp)).height(48.dp).clip(RoundedCornerShape(14.dp))
                        .background(colors.surfaceContainer.copy(alpha = .8f)).selectableGroup().padding(2.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        for ((key, label) in listOf("lyrics" to "Текст", "queue" to "Очередь")) {
                            val selected = tab == key
                            Row(Modifier.weight(1f).fillMaxHeight().clip(RoundedCornerShape(12.dp))
                                .then(if (selected) Modifier.background(colors.onSurface.copy(alpha = .12f)) else Modifier)
                                .selectable(selected, role = Role.Tab, onClick = { onTab(if (selected) "" else key) })
                                .semantics { contentDescription = if (key == "lyrics") "Текст песни" else label },
                                horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                                if (key == "lyrics" || narrow) Symbol(if (key == "lyrics") "lyrics" else "queue_music", size = 18.dp)
                                if (!narrow) {
                                    if (key == "lyrics") Spacer(Modifier.width(5.dp))
                                    Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            }
                        }
                    }
                }
                // Общая анимация экрана и темы остаётся прежней.
                AnimatedContent(
                    targetState = tab,
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    transitionSpec = {
                        val spec = tween<androidx.compose.ui.unit.IntOffset>(460, easing = Motion.EmphasizedDecelerate)
                        (fadeIn(tween(460, easing = Motion.EmphasizedDecelerate)) + slideInHorizontally(spec) { shift * side(targetState) }) togetherWith
                            (fadeOut(tween(Motion.EffectsDefault)) + slideOutHorizontally(spec) { shift * side(initialState) })
                    },
                    label = "tab",
                ) { shown ->
                    if (shown.isEmpty()) TrackCard(track, state, app, open, onOpenPage)
                    else SecondaryPane(shown, track, state, app, onOpenPage)
                }
            }
        }
    }
}

/** Text and queue have their own scrolling area; transport never scrolls off the screen. */
@Composable
private fun SecondaryPane(tab: String, track: Track, state: PlayerState, app: App, onOpenPage: (String) -> Unit) {
    val theme = LocalTheme.current
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val bodyWidth = maxWidth
        val bodyHeight = maxHeight
        val headerHeight = maxOf(56.dp, (44f * LocalDensity.current.fontScale + 6f).dp)
        val overflow: @Composable () -> Unit = {
            CardActions(track, state, app, slots = 1, volumePopup = false, showTrackMenu = true, modifier = Modifier.width(48.dp))
        }
        val content: @Composable (Modifier, Boolean) -> Unit = { modifier, header ->
            Column(modifier) {
                if (header) BoxWithConstraints(Modifier.fillMaxWidth().height(headerHeight)) {
                    val showArt = maxWidth >= 220.dp
                    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                        if (showArt) {
                            RoundedArtwork(track.cover(200), Modifier.size(48.dp).onGloballyPositioned { theme.smallCover = it })
                            Spacer(Modifier.width(10.dp))
                        }
                        Column(Modifier.weight(1f)) {
                            Text(track.title, style = MaterialTheme.typography.titleLarge.copy(fontSize = 21.sp), fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            ArtistLink(track, state.error, MaterialTheme.typography.bodyMedium, onOpenPage)
                        }
                        overflow()
                    }
                }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    if (tab == "lyrics") LyricsView(track, app, state.playing && !state.buffering, Modifier.fillMaxSize())
                    else QueuePane(app.player, state)
                }
            }
        }
        if (bodyWidth >= 300.dp && bodyHeight < 300.dp) {
            val header = bodyHeight >= headerHeight + 48.dp
            val footerWidth = minOf(300.dp, maxOf(if (header) 156.dp else 192.dp, bodyWidth * .46f))
            Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                content(Modifier.weight(1f).fillMaxHeight(), header)
                Column(Modifier.width(footerWidth).fillMaxHeight(), verticalArrangement = Arrangement.Center) {
                    CompactPlaybackFooter(state, app.player, compact = true, extra = if (header) null else overflow)
                }
            }
        } else {
            // In a narrow split-window, redundant track header yields space to the lyrics or queue;
            // the action menu remains reachable beside playback controls.
            val header = bodyHeight >= headerHeight + 156.dp || bodyWidth < 192.dp
            Column(Modifier.fillMaxSize()) {
                content(Modifier.weight(1f).fillMaxWidth(), header)
                CompactPlaybackFooter(state, app.player, compact = bodyHeight < 300.dp, extra = if (header) null else overflow)
                if (header && bodyHeight >= 428.dp && bodyWidth >= 264.dp) FeedbackRow(track, app)
            }
        }
    }
}

/** Исполнители; нажатие открывает страницу (нескольких — через меню). Вместо них — ошибка, если она есть. */
@Composable
private fun ArtistLink(track: Track, error: String, style: TextStyle, onOpenPage: (String) -> Unit) {
    val colors = MaterialTheme.colorScheme
    var menu by remember(track.fullId) { mutableStateOf(false) }
    Box {
        Text(
            error.ifEmpty { track.artists },
            Modifier.clip(CircleShape).clickable(enabled = error.isEmpty() && track.artistRefs.isNotEmpty()) {
                if (track.artistRefs.size == 1) onOpenPage("artist:${track.artistRefs[0].id}") else menu = true
            },
            style = style,
            color = if (error.isEmpty()) colors.onSurfaceVariant else colors.error,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            for (artist in track.artistRefs) {
                DropdownMenuItem(
                    text = { Text(artist.name) },
                    leadingIcon = { Symbol("person") },
                    onClick = {
                        menu = false
                        onOpenPage("artist:${artist.id}")
                    },
                )
            }
        }
    }
}

/** Очередь: нажатие — перейти к треку, крестик — убрать из очереди. При открытии текущий трек — в поле зрения. */
@Composable
fun QueuePane(player: PlayerConnection, state: PlayerState, heading: Boolean = true, contentPadding: androidx.compose.foundation.layout.PaddingValues = androidx.compose.foundation.layout.PaddingValues()) {
    val queue by player.queue.collectAsStateWithLifecycle()
    val listState = rememberLazyListState(initialFirstVisibleItemIndex = queueScrollStart(state.index, queue.size, heading))
    LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = contentPadding) {
        if (heading) item(key = "header") {
            Box(Modifier.height(56.dp).padding(start = 4.dp), contentAlignment = Alignment.CenterStart) {
                Text("Очередь · ${queue.size}", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
            }
        }
        if (queue.isEmpty()) item(key = "empty") { EmptyState("queue_music", "Очередь пуста", Modifier.fillMaxWidth().padding(top = 8.dp)) }
        // Один и тот же трек может стоять в очереди дважды — ключом служит место
        itemsIndexed(queue, key = { index, entry -> "$index:${entry.identity}" }) { index, entry ->
            val track = entry.track
            val current = index == state.index && entry.identity == state.queueIdentity
            TrackRow(
                track = track,
                current = current,
                onClick = { player.playAt(index, entry.identity) },
                number = index + 1,
                modifier = Modifier.animateItem(),
                trailing = {
                    // У текущего трека крестика нет, но место под него остаётся: длительности стоят в один столбец
                    IconButton(onClick = { player.removeAt(index, entry.identity) }, modifier = Modifier.size(48.dp).semantics { contentDescription = "Убрать из очереди" }, enabled = !current) {
                        if (!current) Symbol("remove_circle_outline", size = 22.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                },
            )
        }
    }
}

private fun fraction(positionMs: Long, durationMs: Long): Float =
    if (durationMs <= 0) 0f else (positionMs.toFloat() / durationMs).coerceIn(0f, 1f)

private fun inOut(x: Float): Float = if (x < 0.5f) 4 * x * x * x else 1 - (-2 * x + 2).let { it * it * it } / 2

private fun side(tab: String) = when (tab) {
    "lyrics" -> -1
    "queue" -> 1
    else -> 0
}

private const val SPLIT = 0.45f
