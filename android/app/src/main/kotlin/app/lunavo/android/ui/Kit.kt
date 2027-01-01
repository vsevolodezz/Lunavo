package app.lunavo.android.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseInOutCubic
import androidx.compose.animation.core.EaseOutCubic
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import coil3.compose.AsyncImage
import app.lunavo.android.R
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInParent
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.lunavo.android.api.Track
import app.lunavo.android.data.Library
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.min
import kotlin.math.sin
import kotlin.random.Random
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Линейный прогресс MD3 Expressive: проигранная часть — бегущая волна, остаток — прямой трек с зазором
 * и stop-точкой. На паузе ([wavy] = false) волна плавно выпрямляется. С [onSeek] превращается в перемотку:
 * пока палец ведёт, [onDrag] сообщает значение под ним (null — отпустили).
 */
@Composable
fun WavyProgress(
    value: () -> Float,
    wavy: Boolean,
    modifier: Modifier = Modifier,
    thickness: Dp = 4.dp,
    amplitude: Dp = 3.dp,
    wavelength: Dp = 40.dp,
    onDrag: (Float?) -> Unit = {},
    onSeek: ((Float) -> Unit)? = null,
    phaseSpeed: Float = 2 * PI.toFloat(),
    showCursor: Boolean = false,
    seekKey: Any? = null,
    cursorRadius: Dp = thickness * 1.15f,
) {
    val colors = MaterialTheme.colorScheme
    val amp by animateDpAsState(if (wavy) amplitude else 0.dp, tween(Motion.SpatialDefault, easing = Motion.Emphasized), label = "amp")
    val time = rememberTime(wavy)
    var drag by remember { mutableStateOf<Float?>(null) }
    val path = remember { Path() }
    // Показанное значение догоняет настоящее плавно: перемотка и смена трека — не скачком.
    // Обычный ход трека меньше порога и идёт без запаздывания.
    val shownValue = remember { mutableFloatStateOf(value()) }
    val target by rememberUpdatedState(value)
    val moving by rememberUpdatedState(wavy)
    LaunchedEffect(Unit) {
        var last = withFrameNanos { it }
        while (true) {
            val now = withFrameNanos { it }
            val dt = (now - last) / 1e9f
            last = now
            val wanted = drag ?: target()
            val gap = wanted - shownValue.floatValue
            if (drag != null || abs(gap) < 0.0006f) {
                shownValue.floatValue = wanted
                if (!moving && drag == null) { // стоит на месте — не будить кадры зря
                    delay(120)
                    last = withFrameNanos { it }
                }
            } else {
                shownValue.floatValue += gap * (1f - exp(-dt / 0.11f))
            }
        }
    }
    val latestSeek by rememberUpdatedState(onSeek)
    val latestDrag by rememberUpdatedState(onDrag)
    Canvas(
        modifier.graphicsLayer().pointerInput(onSeek != null, seekKey) {
            if (latestSeek == null) return@pointerInput
            val cap = thickness.toPx() / 2
            awaitEachGesture {
                val down = awaitFirstDown()
                val gestureSeek = latestSeek
                var last = seekFraction(down.position.x, size.width.toFloat(), cap) ?: return@awaitEachGesture
                var finished = false
                try {
                    drag = last
                    latestDrag(last)
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (change.isConsumed) break
                        val next = seekFraction(change.position.x, size.width.toFloat(), cap) ?: break
                        last = next
                        if (!change.pressed) { finished = true; break }
                        drag = last
                        latestDrag(last)
                        change.consume()
                    }
                    if (finished) gestureSeek?.invoke(last)
                } finally {
                    drag = null
                    latestDrag(null)
                }
            }
        },
    ) {
        val stroke = thickness.toPx()
        val cap = stroke / 2
        val cy = size.height / 2
        val x0 = cap
        val x1 = size.width - cap
        val shown = (drag ?: shownValue.floatValue).coerceIn(0f, 1f)
        val activeEnd = x0 + (x1 - x0) * shown
        val gap = 4.dp.toPx()
        val trackStart = min(x1, if (showCursor) activeEnd else activeEnd + gap + stroke)
        if (trackStart < x1) drawLine(colors.secondaryContainer, Offset(trackStart, cy), Offset(x1, cy), stroke, StrokeCap.Round)
        if (!showCursor && activeEnd < x1 - gap - stroke) drawCircle(colors.primary, cap, Offset(x1, cy))
        if (shown > 0f) {
            val a = amp.toPx()
            val k = 2 * PI.toFloat() / wavelength.toPx()
            val phase = time() * phaseSpeed
            path.rewind()
            var x = x0
            path.moveTo(x, cy + a * sin(k * x - phase))
            while (x < activeEnd) {
                x = min(activeEnd, x + 1.5.dp.toPx())
                path.lineTo(x, cy + a * sin(k * x - phase))
            }
            drawPath(path, colors.primary, style = Stroke(stroke, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        if (showCursor) drawCircle(colors.primary, cursorRadius.toPx(), Offset(activeEnd, cy))
    }
}

/**
 * Пустое состояние: значок в перетекающих фигурах, заголовок, пояснение, необязательная кнопка.
 * Фигуры медленно перетекают одна в другую: морф раз в несколько секунд, между морфами экран
 * не перерисовывается. За основной фигурой — бледная побольше, со сдвигом по фазе.
 */
@Composable
fun EmptyState(
    icon: String,
    title: String,
    modifier: Modifier = Modifier,
    text: String = "",
    shape: PolarShape = Shapes.Cookie9,
    actionText: String = "",
    onAction: () -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    Column(modifier.padding(horizontal = 18.dp).clip(RoundedCornerShape(22.dp)).background(colors.surfaceContainer)
        .padding(22.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.size(56.dp).clip(RoundedCornerShape(18.dp)).background(colors.primaryContainer), contentAlignment = Alignment.Center) {
            Symbol(icon, size = 28.dp, filled = true, tint = colors.onPrimaryContainer)
        }
        Text(title, style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
        if (text.isNotEmpty()) Text(text, style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant, textAlign = TextAlign.Center)
        if (actionText.isNotEmpty()) FilledTonalButton(onClick = onAction) { Text(actionText) }
    }
}

/** Заголовок секции страницы с необязательной кнопкой справа («Все», «Свернуть»). */
@Composable
fun SectionHeader(text: String, modifier: Modifier = Modifier, actionText: String = "", onAction: () -> Unit = {}) {
    Row(modifier.fillMaxWidth().padding(start = 16.dp, end = 8.dp, top = 20.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold)
        if (actionText.isNotEmpty()) TextButton(onClick = onAction) { Text(actionText) }
    }
}

/** Надзаголовок шапки: «ПЛЕЙЛИСТ», «ИСПОЛНИТЕЛЬ». */
@Composable
fun Overline(text: String) {
    Text(text, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary, letterSpacing = 1.2.sp, maxLines = 1)
}

/** Отметка «E» у треков и альбомов с ненормативной лексикой. */
@Composable
fun ExplicitBadge() {
    val colors = MaterialTheme.colorScheme
    Box(Modifier.size(16.dp).background(colors.surfaceContainerHighest, RoundedCornerShape(4.dp)), contentAlignment = Alignment.Center) {
        Text("E", style = MaterialTheme.typography.labelSmall, color = colors.onSurfaceVariant)
    }
}

/** Верхняя панель страницы: «назад» и заголовок, который проявляется, когда шапка уехала из виду. */
@Composable
fun TopBar(title: String, showTitle: Boolean = true, onBack: (() -> Unit)? = null, actions: @Composable () -> Unit = {}) {
    val shown by animateFloatAsState(if (showTitle) 1f else 0f, tween(Motion.EffectsDefault), label = "title")
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (onBack != null) IconButton(onClick = onBack) { Symbol("arrow_back") } else Spacer(Modifier.width(12.dp))
        Text(
            title,
            Modifier.weight(1f).padding(start = 4.dp).graphicsLayer { alpha = shown },
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        actions()
    }
}

/** Общая шапка четырёх корневых экранов: неподвижный заголовок и знак Lunavo. */
@Composable
fun PageTitle(text: String, modifier: Modifier = Modifier, onBack: (() -> Unit)? = null, maxLines: Int = 1, action: (@Composable () -> Unit)? = null) {
    androidx.compose.foundation.layout.BoxWithConstraints(modifier.fillMaxWidth()) {
        val detail = if (maxLines > 1) detailTitleLayout(maxWidth.value, androidx.compose.ui.platform.LocalDensity.current.fontScale) else null
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 18.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            if (onBack != null) IconButton(onClick = onBack, modifier = Modifier.size(48.dp).semantics { contentDescription = "Назад" }) {
                Symbol("chevron_left", size = 28.dp)
            }
            Text(text, Modifier.weight(1f), fontSize = (detail?.fontSp ?: (if (onBack == null) 32 else 28)).sp,
                lineHeight = (if (detail?.fontSp == 22) 28 else 38).sp, fontWeight = FontWeight.Bold,
                maxLines = detail?.lines ?: maxLines, overflow = TextOverflow.Ellipsis)
            if (action != null) action()
            else if (detail?.showMark != false) Image(painterResource(R.drawable.lunavo_mark), contentDescription = null,
                modifier = Modifier.size(30.dp).clip(RoundedCornerShape(10.dp)), contentScale = ContentScale.Fit)
        }
    }
}

/** Полноцветные пилюли iOS, с адаптивным текстом и нативными 48dp touch targets. */
@Composable
fun NavItem(icon: String, text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val container by animateColorAsState(if (selected) colors.primary else colors.surfaceContainer, tween(Motion.EffectsDefault), label = "nav")
    val tint by animateColorAsState(if (selected) colors.onPrimary else colors.onSurface, tween(Motion.EffectsDefault), label = "navTint")
    BoxWithConstraints(modifier.height(48.dp).clip(CircleShape).background(container)
        .selectable(selected, role = Role.Tab, onClick = onClick).semantics { contentDescription = text },
        contentAlignment = Alignment.Center) {
        val font = androidx.compose.ui.platform.LocalDensity.current.fontScale
        val iconOnly = maxWidth < 74.dp * font
        val badge = maxWidth >= 117.dp && font <= 1.15f
        Row(Modifier.fillMaxWidth().padding(horizontal = if (badge) 6.dp else 3.dp),
            horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
            if (badge || iconOnly) {
                Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) { Symbol(icon, size = 18.dp, filled = selected, tint = tint) }
                if (!iconOnly) Spacer(Modifier.width(2.dp))
            }
            if (!iconOnly) Text(text, style = MaterialTheme.typography.labelLarge.copy(fontSize = if (badge) 14.sp else 13.sp),
                color = tint, maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
        }
    }
}

/** Неподвижная прямоугольная обложка iOS. Переход изображения остаётся Coil crossfade. */
@Composable
fun RoundedArtwork(url: String, modifier: Modifier = Modifier, corner: Dp = 14.dp, placeholder: String = "music_note") {
    val colors = MaterialTheme.colorScheme
    var failed by remember(url) { mutableStateOf(false) }
    Box(modifier.clip(RoundedCornerShape(corner)).background(colors.surfaceContainerHighest), contentAlignment = Alignment.Center) {
        if (url.isEmpty() || failed) Symbol(placeholder, size = 24.dp, tint = colors.onSurfaceVariant)
        else AsyncImage(coverRequest(url), contentDescription = null, modifier = Modifier.fillMaxSize(), contentScale = ContentScale.Crop,
            onError = { failed = true })
    }
}

@Composable
fun RoundPlayButton(playing: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, size: Dp = 56.dp, enabled: Boolean = true, visualSize: Dp = size) {
    val colors = MaterialTheme.colorScheme
    Box(modifier.size(size).clip(CircleShape).clickable(enabled = enabled, onClick = onClick)
        .semantics { contentDescription = if (playing) "Пауза" else "Воспроизвести" }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(visualSize).background(colors.primary, CircleShape), contentAlignment = Alignment.Center) {
            Symbol(if (playing) "pause" else "play_arrow", size = visualSize * .5f, filled = true, tint = colors.onPrimary)
        }
    }
}

/** Небольшие независимые пилюли на общей сетке, как в iOS. */
@Composable
fun PillChoices(
    options: List<Pair<String, String>>,
    selected: String,
    onSelect: (String) -> Unit,
    columns: Int,
    modifier: Modifier = Modifier,
    labelContent: (@Composable (key: String, title: String, tint: Color) -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        options.chunked(columns.coerceAtLeast(1)).forEach { group ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                group.forEach { (key, title) ->
                    val active = key == selected
                    val fill by animateColorAsState(if (active) colors.primary else colors.surfaceContainer, tween(Motion.EffectsDefault), label = "choice")
                    Box(Modifier.weight(1f).heightIn(min = 48.dp).clip(RoundedCornerShape(24.dp)).background(fill)
                        .selectable(active, role = Role.RadioButton, onClick = { onSelect(key) }).padding(horizontal = 8.dp, vertical = 6.dp),
                        contentAlignment = Alignment.Center) {
                        val tint = if (active) colors.onPrimary else colors.onSurface
                        if (labelContent != null) labelContent(key, title, tint)
                        else Text(title, style = MaterialTheme.typography.labelLarge, color = tint,
                            textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
                repeat(columns - group.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

/** Аватар-«печенька» с инициалами. */
@Composable
fun Avatar(name: String, size: Dp = 40.dp) {
    val colors = MaterialTheme.colorScheme
    val initials = name.split(Regex("\\s+")).filter { it.isNotEmpty() }.take(2).joinToString("") { it.take(1).uppercase() }
    Box(Modifier.size(size).clip(CircleShape).background(colors.tertiaryContainer), contentAlignment = Alignment.Center) {
        if (initials.isEmpty()) {
            Symbol("person", size = size * 0.55f, filled = true, tint = colors.onTertiaryContainer)
        } else {
            Text(
                initials,
                style = if (size >= 64.dp) MaterialTheme.typography.headlineSmall else MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                color = colors.onTertiaryContainer,
            )
        }
    }
}

/** Волнистый разделитель — как у заголовков секций боковой панели. */
@Composable
fun WavyDivider(modifier: Modifier = Modifier) {
    val color = MaterialTheme.colorScheme.outlineVariant
    val path = remember { Path() }
    Canvas(modifier.height(8.dp)) {
        val k = 2 * PI.toFloat() / 14.dp.toPx()
        val cy = size.height / 2
        path.rewind()
        var x = 0f
        path.moveTo(x, cy)
        while (x < size.width) {
            x = min(size.width, x + 1.5.dp.toPx())
            path.lineTo(x, cy + 2.dp.toPx() * sin(k * x))
        }
        drawPath(path, color, style = Stroke(1.5.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

/** «Мне нравится» для трека; при лайке — короткий «удар сердца». */
@Composable
fun LikeButton(track: Track?, library: Library, modifier: Modifier = Modifier, size: Dp = 24.dp, tintOverride: Color? = null) {
    val colors = MaterialTheme.colorScheme
    val likedIds by library.likedIds.collectAsStateWithLifecycle()
    val liked = track != null && track.isLiked(likedIds)
    val scale = remember { Animatable(1f) }
    var seen by remember(track?.id) { mutableStateOf(liked) }
    LaunchedEffect(liked) {
        if (liked && !seen) {
            scale.animateTo(1.22f, tween(110, easing = EaseOutCubic))
            scale.animateTo(1f, tween(260, easing = Motion.outBack(2.5f)))
        }
        seen = liked
    }
    IconButton(onClick = { track?.let(library::toggleLike) }, enabled = track != null, modifier = modifier) {
        Symbol(
            "favorite",
            Modifier.graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
            },
            size = size,
            filled = liked,
            tint = tintOverride ?: if (liked) colors.primary else colors.onSurfaceVariant,
        )
    }
}

/**
 * Плавающие фигуры за шапкой страницы (перенос HeroShapes.qml и FloatingShapes.qml): несколько крупных
 * фигур медленно плывут и вращаются. Раскладка детерминирована от [seed] — у каждого плейлиста своя.
 * Слой лежит под списком и едет вместе с шапкой по [scroll]; сверху (под верхней панелью) и снизу
 * фигуры растворяются — видимой рамки нет. Стоит, когда шапка уехала из виду.
 * [top] — высота верхней панели над шапкой, [headerHeight] — высота самой шапки, пиксели.
 */
@Composable
fun HeroShapes(seed: String, top: Dp, headerHeight: () -> Float, scroll: () -> Float, modifier: Modifier = Modifier, opacity: Float = 0.75f) {
    val color = MaterialTheme.colorScheme.primary.copy(alpha = opacity * .12f)
    var visible by remember { mutableStateOf(true) }
    val time = rememberTime(visible)
    val wavePhase = (seed.hashCode() % 360).toFloat() * PI.toFloat() / 180f
    val path = remember { Path() }
    Spacer(modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawBehind {
        val above = top.toPx()
        val below = 100.dp.toPx()
        val height = headerHeight()
        val offset = -scroll()
        visible = -offset < height + below
        if (!visible || height <= 0f) return@drawBehind
        val center = Offset(size.width * .76f, offset + above + height * .32f)
        for (ring in 0..2) {
            val radius = min(size.width, height) * (.28f + ring * .15f)
            path.rewind()
            for (step in 0..120) {
                val angle = step * (2f * PI.toFloat() / 120f)
                val r = radius + 5.dp.toPx() * sin(angle * (7 + ring) - time() * .45f + wavePhase + ring)
                val p = Offset(center.x + r * cos(angle), center.y + r * sin(angle))
                if (step == 0) path.moveTo(p.x,p.y) else path.lineTo(p.x,p.y)
            }
            path.close()
            drawPath(path, color, style = Stroke((2.5f - ring * .5f).dp.toPx()))
        }
        val total = above + height + below
        drawRect(Brush.verticalGradient(0f to Color.Transparent, above / total to Color.Black,
            1f - below / total to Color.Black, 1f to Color.Transparent, startY = offset, endY = offset + total),
            blendMode = BlendMode.DstIn)
    })
}

/** Поле поиска-пилюля. [focus] — сразу поставить курсор (поле только что открыли). */
@Composable
fun SearchField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    focus: Boolean = false,
    /** Значок слева; не «search» — поле для ввода названия, клавиша ввода тогда «Готово». */
    icon: String = "search",
    onSearch: () -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    val requester = remember { androidx.compose.ui.focus.FocusRequester() }
    if (focus) LaunchedEffect(Unit) { requester.requestFocus() }
    androidx.compose.material3.TextField(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier.focusRequester(requester),
        placeholder = { Text(placeholder, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = { Symbol(icon) },
        trailingIcon = { if (value.isNotEmpty()) IconButton(onClick = { onValueChange("") }) { Symbol("close") } },
        singleLine = true,
        shape = CircleShape,
        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
            imeAction = if (icon == "search") androidx.compose.ui.text.input.ImeAction.Search else androidx.compose.ui.text.input.ImeAction.Done,
        ),
        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onSearch = { onSearch() }, onDone = { onSearch() }),
        colors = androidx.compose.material3.TextFieldDefaults.colors(
            focusedContainerColor = colors.surfaceContainerHigh,
            unfocusedContainerColor = colors.surfaceContainerHigh,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
        ),
    )
}

/** Круглая кнопка нижней панели с цветом активной пилюли. */
@Composable
fun NavCircle(selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, label: String = "", content: @Composable (Color) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val fill by animateColorAsState(if (selected) colors.primary else colors.surfaceContainer, tween(Motion.EffectsDefault), label = "circle")
    val tint by animateColorAsState(if (selected) colors.onPrimary else colors.onSurface, tween(Motion.EffectsDefault), label = "circleTint")
    Box(modifier.size(48.dp).clip(CircleShape).background(fill)
        .selectable(selected, role = Role.Tab, onClick = onClick).semantics { if (label.isNotEmpty()) contentDescription = label },
        contentAlignment = Alignment.Center) { content(tint) }
}
