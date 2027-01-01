package app.lunavo.android.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.FlowRowScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.api.ArtistRef
import app.lunavo.android.api.Track
import app.lunavo.android.data.Downloads
import app.lunavo.android.data.offlinePlan
import app.lunavo.android.data.offlineControl
import app.lunavo.android.data.OfflineControl
import app.lunavo.android.data.offlineStatusForUi
import app.lunavo.android.data.Library
import app.lunavo.android.data.TrackList
import app.lunavo.android.playback.PlayContext
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.PlayerState
import kotlinx.coroutines.delay

/**
 * Страница со списком треков (перенос TrackListPage.qml): шапка-«герой» прокручивается вместе со списком —
 * обложка или фигура со значком, надзаголовок, название, «N треков · длительность», Слушать / Перемешать.
 * За шапкой медленно плывут фигуры. Поиск по списку (кнопка в шапке): пока в поле есть текст, список
 * показывает найденное, и «Слушать», «Перемешать», нажатие на трек ставят в очередь именно найденное.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
@Composable
fun TrackListScreen(
    title: String,
    list: TrackList,
    overline: String = "",
    subtitle: String = "",
    heroImage: String = "",
    heroIcon: String = "queue_music",
    heroShape: PolarShape = Shapes.Cookie9,
    artists: List<ArtistRef> = emptyList(),
    onOpenArtist: (String) -> Unit = {},
    numbered: Boolean = false,
    emptyIcon: String = "music_note",
    emptyTitle: String = "Здесь пусто",
    emptyText: String = "",
    context: PlayContext,
    player: PlayerConnection,
    playerState: PlayerState,
    contentPadding: PaddingValues,
    onRetry: () -> Unit,
    onBack: () -> Unit,
    downloads: Downloads,
    /** «Перейти к треку»: список прокручивается к этому треку, строка ненадолго подсвечивается. */
    focusTrackId: String = "",
    savedPage: Boolean = false,
    onDeletePlaylist: (() -> Unit)? = null,
    automaticRefresh: Boolean = false,
) {
    val all by list.tracks.collectAsStateWithLifecycle()
    val missing by list.missing.collectAsStateWithLifecycle()
    val total = all.size + missing.first + missing.second
    val loading by list.loading.collectAsStateWithLifecycle()
    val error by list.error.collectAsStateWithLifecycle()
    var searchOpen by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    val tracks = remember(all, query) { filterTracks(all, query) }
    val playable = remember(tracks) { tracks.filter { it.available } }
    val historyKeys = remember(tracks, automaticRefresh) {
        if (automaticRefresh) historyRowKeys(tracks.map { it.fullId }) else emptyList()
    }
    val filtering = query.isNotBlank()

    val listState = rememberLazyListState()
    var focus by rememberSaveable(focusTrackId) { mutableStateOf(focusTrackId) }
    LaunchedEffect(focus, all.size) {
        if (focus.isEmpty()) return@LaunchedEffect
        val index = all.indexOfFirst { it.id == focus }
        if (index < 0) return@LaunchedEffect
        // +1 — шапка; строка встаёт в верхней трети экрана
        listState.animateScrollToItem(index + 1, -listState.layoutInfo.viewportSize.height / 3)
        delay(1800)
        focus = ""
    }
    Box(Modifier.fillMaxSize().padding(top = contentPadding.calculateTopPadding())) {
        Column {
            val deleteAction: (@Composable () -> Unit)? = if (onDeletePlaylist != null) ({
                IconButton(onClick = onDeletePlaylist, modifier = Modifier.size(48.dp).semantics { contentDescription = "Удалить плейлист" }) {
                    Symbol("delete_outline", tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }) else null
            PageTitle(title.ifEmpty { "Альбом" }, onBack = onBack, action = deleteAction)
            LazyColumn(
                Modifier.fillMaxSize(), state = listState,
                contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 4.dp, bottom = contentPadding.calculateBottomPadding() + 16.dp),
            ) {
                item(key = "header") {
                    Column(Modifier.fillMaxWidth().padding(bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (heroImage.isNotEmpty()) {
                                RoundedArtwork(heroImage, Modifier.size(72.dp), corner = 18.dp, placeholder = heroIcon)
                                Spacer(Modifier.width(10.dp))
                            }
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                if (artists.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    artists.forEachIndexed { index, artist ->
                                        Text(artist.name + if (index < artists.lastIndex) "," else "",
                                            Modifier.clip(CircleShape).clickable { onOpenArtist(artist.id) },
                                            style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                                    }
                                }
                                Text(when {
                                    all.isEmpty() && loading -> "Загружаем…"
                                    else -> listOf(subtitle, tracksCount(total), totalDuration(all)).filter { it.isNotEmpty() }.joinToString(" · ")
                                }, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                if (missing.first > 0) Text("Не удалось загрузить: ${tracksCount(missing.first)}",
                                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                if (missing.second > 0) Text("Недоступно: ${tracksCount(missing.second)}",
                                    style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                        if (all.isNotEmpty()) {
                            Spacer(Modifier.height(2.dp))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                val padding = PaddingValues(start = 12.dp, end = 16.dp)
                                Button(onClick = { if (playable.isNotEmpty()) player.play(playable, 0, context) }, enabled = playable.isNotEmpty(), contentPadding = padding) {
                                    Symbol("play_arrow", size = 18.dp, filled = true)
                                    Spacer(Modifier.width(6.dp))
                                    Text("Слушать")
                                }
                                FilledTonalButton(
                                    onClick = { if (playable.isNotEmpty()) player.play(playable, playable.indices.random(), context, shuffle = true) },
                                    enabled = playable.isNotEmpty(),
                                    contentPadding = padding,
                                ) {
                                    Symbol("shuffle", size = 18.dp)
                                    Spacer(Modifier.width(6.dp))
                                    Text("Перемешать")
                                }
                                DownloadButton(all, downloads, context == PlayContext.Liked, !loading)
                                if (searchOpen) {
                                    FilledTonalIconButton(onClick = {
                                        searchOpen = false
                                        query = ""
                                    }) { Symbol("search") }
                                } else {
                                    IconButton(onClick = { searchOpen = true }) { Symbol("search") }
                                }
                            }
                        }
                        AnimatedVisibility(searchOpen, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                            Row(Modifier.padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                                SearchField(query, { query = it }, "Найти в списке", Modifier.weight(1f), focus = true)
                                if (filtering) {
                                    Text(
                                        "${tracks.size} из ${all.size}",
                                        Modifier.padding(start = 12.dp),
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                }
                when {
                    error.isNotEmpty() -> item(key = "error") {
                        EmptyState("cloud_off", if (automaticRefresh && all.isNotEmpty()) "История пока не обновилась" else "Не удалось загрузить", Modifier.fillMaxWidth().padding(top = 24.dp), text = error, actionText = if (automaticRefresh) "" else "Повторить", onAction = onRetry)
                    }
                    total == 0 && !loading -> item(key = "empty") {
                        EmptyState(emptyIcon, emptyTitle, Modifier.fillMaxWidth().padding(top = 24.dp), text = emptyText, shape = heroShape)
                    }
                    filtering && tracks.isEmpty() -> item(key = "nothing") {
                        Text(
                            "По запросу «${query.trim()}» в этом списке ничего нет",
                            Modifier.fillMaxWidth().padding(24.dp),
                            style = MaterialTheme.typography.bodyLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            textAlign = TextAlign.Center,
                        )
                    }
                }
                itemsIndexed(tracks, key = { index, track -> if (automaticRefresh) historyKeys[index] else "$index:${track.fullId}" }) { index, track ->
                    TrackRow(
                        track = track,
                        current = track.fullId == playerState.track?.fullId,
                        onClick = { player.play(tracks, index, context) },
                        number = if (numbered) index + 1 else null,
                        modifier = Modifier.animateItem(),
                        focused = track.id == focus,
                        trailing = if (savedPage) ({
                            IconButton(onClick = { downloads.remove(listOf(track.id)) },
                                modifier = Modifier.size(48.dp).semantics { contentDescription = "Удалить сохранённую запись" }) {
                                Symbol("delete_outline", size = 22.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }) else null,
                    )
                }
                if (loading) {
                    item(key = "loading") {
                        Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
                            LoadingIndicator(Modifier.size(if (all.isEmpty()) 64.dp else 48.dp))
                        }
                    }
                }
            }
        }
    }
}

/** Обложка шапки или фигура со значком; за обложкой — медленно вращающаяся фигура. */
@Composable
private fun HeroCover(image: String, icon: String, shape: PolarShape) {
    val colors = MaterialTheme.colorScheme
    Box(Modifier.size(HERO_COVER).clip(RoundedCornerShape(30.dp)).background(colors.primaryContainer), contentAlignment = Alignment.Center) {
        if (image.isNotEmpty()) RoundedArtwork(image, Modifier.fillMaxSize(), corner = 30.dp, placeholder = icon)
        else Symbol(icon, size = HERO_COVER * .38f, filled = true, tint = colors.onPrimaryContainer)
    }
}

/** Найденное в списке: каждое слово запроса должно встретиться в названии, исполнителях или альбоме. */
private fun filterTracks(tracks: List<Track>, query: String): List<Track> {
    val words = query.lowercase().replace('ё', 'е').split(' ').filter { it.isNotEmpty() }
    if (words.isEmpty()) return tracks
    return tracks.filter { track ->
        val text = "${track.title} ${track.version} ${track.artists} ${track.album}".lowercase().replace('ё', 'е')
        words.all { it in text }
    }
}

private fun totalDuration(tracks: List<Track>): String {
    val minutes = Math.round(tracks.sumOf { it.durationMs } / 60000.0)
    return when {
        minutes <= 0 -> ""
        minutes >= 60 -> "${minutes / 60} ч ${minutes % 60} мин"
        else -> "$minutes мин"
    }
}

/**
 * Скачать список для игры без сети. Три состояния: не скачан → скачивается (сколько готово; нажатие
 * отменяет остаток) → скачан (нажатие предлагает удалить файлы).
 */
@Composable
private fun FlowRowScope.DownloadButton(tracks: List<Track>, downloads: Downloads, liked: Boolean, loaded: Boolean) {
    val done by downloads.done.collectAsStateWithLifecycle()
    val pending by downloads.pending.collectAsStateWithLifecycle()
    val status by downloads.status.collectAsStateWithLifecycle()
    val failedIds by downloads.failed.collectAsStateWithLifecycle()
    val checking by downloads.checking.collectAsStateWithLifecycle()
    val permission by downloads.ownerPermission.collectAsStateWithLifecycle()
    val catalog by downloads.ownerCatalog.collectAsStateWithLifecycle()
    val plan = remember(tracks, done, pending, permission, catalog) {
        offlinePlan(tracks, done.keys, pending.map { it.id }.toSet()) { id -> permission.enabled && catalog?.media?.get(id)?.downloadAllowed == true }
    }
    val ready = plan.saved.size
    val queued = plan.queued.size
    val control = offlineControl(plan, loaded, checking)
    if (control == OfflineControl.Hidden) return
    val canDownload = control == OfflineControl.Save
    val canRemove = control == OfflineControl.Remove
    if (control == OfflineControl.Checking) {
        Text("Проверяем…", Modifier.padding(start = 4.dp).align(Alignment.CenterVertically),
            style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        return
    }
    var confirmRemove by remember { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    val action: () -> Unit = {
        when {
            queued > 0 -> downloads.remove(plan.queued)
            canDownload -> downloads.enqueue(tracks)
            canRemove -> confirmRemove = true
        }
    }
    if (liked) {
        FilledTonalButton(onClick = action, enabled = queued > 0 || canDownload || canRemove) {
            Symbol(if (queued > 0) "download" else if (canRemove) "download_done" else "download", size = 18.dp)
            Spacer(Modifier.width(6.dp))
            Text(when {
                queued > 0 -> "$ready/${plan.total}"
                canRemove -> "Скачано: $ready"
                else -> "Скачать доступные"
            }, maxLines = 1)
        }
    } else FilledTonalIconButton(onClick = action, enabled = queued > 0 || canDownload || canRemove) {
        when {
            queued > 0 -> Text("$ready/${plan.total}", style = MaterialTheme.typography.labelSmall, maxLines = 1)
            canRemove -> Symbol("download_done", tint = colors.primary)
            else -> Symbol("download")
        }
    }
    if (liked) {
        val failedCount = plan.eligible.count { it.id in failedIds }
        if (failedCount > 0) Text("Не сохранено: $failedCount", Modifier.padding(start = 4.dp).align(Alignment.CenterVertically),
            style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
        if (queued == 0 && ready > 0 && !canRemove) Text("Скачано: $ready/${plan.total}", Modifier.padding(start = 4.dp).align(Alignment.CenterVertically),
            style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
    }
    val visibleStatus = offlineStatusForUi(status)
    if (queued > 0 && visibleStatus.isNotEmpty()) {
        Text(visibleStatus, Modifier.padding(start = 4.dp).align(Alignment.CenterVertically), style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
    }
    if (confirmRemove) {
        LunavoDialog("Удалить скачанное?", "Удалить", onConfirm = { confirmRemove = false; downloads.remove(plan.saved) },
            onDismiss = { confirmRemove = false }, destructive = true) {
            Text("Файлы этих треков (${tracksCount(ready)}) будут удалены с телефона. Сами треки останутся в коллекции.")
        }
    }
}

/** Идентификаторы скачанных треков: строки помечают их значком, не зная о хранилище. */
val LocalDownloaded = compositionLocalOf<Set<String>> { emptySet() }

/** Коллекция — строкам треков: залитое сердце у отмеченных, нажатие на него снимает отметку. */
val LocalLibrary = staticCompositionLocalOf<Library?> { null }

/**
 * A row owns its cover and text; the duration, heart and final action occupy a fixed trailing
 * edge. Narrow layouts stack time above the buttons rather than placing it among artist names.
 */
@Composable
fun TrackRow(
    track: Track,
    current: Boolean,
    onClick: () -> Unit,
    number: Int? = null,
    modifier: Modifier = Modifier,
    focused: Boolean = false,
    trailing: (@Composable () -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    val library = LocalLibrary.current
    val menu = LocalTrackMenu.current
    val haptics = LocalHapticFeedback.current
    val liked = library?.likedIds?.collectAsStateWithLifecycle()?.value?.let(track::isLiked) == true
    val highlight by animateColorAsState(
        when { focused -> colors.tertiaryContainer; current -> colors.secondaryContainer; else -> colors.surfaceContainerLow },
        tween(if (focused) Motion.EffectsDefault else 600), label = "current",
    )
    val content = when { !track.available -> colors.onSurfaceVariant; focused -> colors.onTertiaryContainer; current -> colors.onSecondaryContainer; else -> colors.onSurface }
    val secondary = if (focused || current) content.copy(alpha = .80f) else colors.onSurfaceVariant
    BoxWithConstraints(modifier.fillMaxWidth().padding(vertical = 3.dp)) {
        val layout = trackRowLayout(maxWidth.value, LocalDensity.current.fontScale, number != null)
        val time: @Composable () -> Unit = {
            Text(formatTime(track.durationMs), Modifier.width(layout.durationWidth.dp),
                style = MaterialTheme.typography.bodySmall, color = secondary,
                textAlign = TextAlign.End, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val actions: @Composable () -> Unit = {
            Row(Modifier.width(96.dp), verticalAlignment = Alignment.CenterVertically) {
                if (library != null) {
                    IconButton(onClick = { library.toggleLike(track) }, modifier = Modifier.size(48.dp)
                        .semantics { contentDescription = if (liked) "Убрать из любимых" else "Добавить в любимые" }) {
                        Symbol("favorite", size = 20.dp, filled = liked, tint = if (liked && !current) colors.primary else secondary)
                    }
                } else Spacer(Modifier.width(48.dp))
                Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    if (trailing != null) trailing() else IconButton(onClick = { menu(track) },
                        modifier = Modifier.size(48.dp).semantics { contentDescription = "Меню трека" }) {
                        Symbol("more_vert", size = 22.dp, tint = secondary)
                    }
                }
            }
        }
        Row(Modifier.fillMaxWidth().heightIn(min = 66.dp).clip(RoundedCornerShape(18.dp)).background(highlight)
            .combinedClickable(onClickLabel = if (track.available) "Воспроизвести" else "Трек недоступен",
                onClick = { if (track.available) onClick() }, onDoubleClick = { menu(track) },
                onLongClick = { haptics.performHapticFeedback(HapticFeedbackType.LongPress); menu(track) })
            .padding(start = 8.dp, end = 2.dp, top = 6.dp, bottom = 6.dp)
            .semantics { if (!track.available) stateDescription = "Недоступно" }, verticalAlignment = Alignment.CenterVertically) {
            if (number != null && layout.numberWidth > 0) {
                Text(number.toString(), Modifier.width(layout.numberWidth.dp), style = MaterialTheme.typography.labelMedium,
                    color = secondary, textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.width(4.dp))
            }
            if (layout.cover > 0) {
                RoundedArtwork(track.cover(200), Modifier.size(layout.cover.dp))
                Spacer(Modifier.width(8.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(buildAnnotatedString {
                        if (number != null && layout.numberWidth == 0f) append("$number. ")
                        append(track.title)
                        if (track.version.isNotEmpty()) withStyle(SpanStyle(color = secondary, fontWeight = FontWeight.Normal)) { append("  ${track.version}") }
                    }, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium,
                        color = content, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (track.explicit) { Spacer(Modifier.width(4.dp)); ExplicitBadge() }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    if (track.id in LocalDownloaded.current) {
                        Symbol("download_done", size = 16.dp, tint = if (current) content else colors.primary)
                        Spacer(Modifier.width(4.dp))
                    }
                    Text(listOf(if (!track.available) "Недоступен" else "", track.artists).filter { it.isNotEmpty() }.joinToString(" · "),
                        Modifier.weight(1f, fill = false), style = MaterialTheme.typography.bodySmall, color = secondary,
                        maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Spacer(Modifier.width(4.dp))
            if (layout.stacked) {
                Column(Modifier.width(layout.trailingWidth.dp), horizontalAlignment = Alignment.End) {
                    time()
                    actions()
                }
            } else {
                Row(Modifier.width(layout.trailingWidth.dp), verticalAlignment = Alignment.CenterVertically) {
                    time()
                    actions()
                }
            }
        }
    }
}

fun formatTime(ms: Long): String {
    val seconds = (ms / 1000).coerceAtLeast(0)
    return "%d:%02d".format(seconds / 60, seconds % 60)
}

fun tracksCount(n: Int): String {
    val word = when {
        n % 100 in 11..14 -> "треков"
        n % 10 == 1 -> "трек"
        n % 10 in 2..4 -> "трека"
        else -> "треков"
    }
    return "$n $word"
}

private val HERO_COVER = 128.dp
