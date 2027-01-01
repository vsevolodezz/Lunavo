package app.lunavo.android.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.IconButton
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.api.Album
import app.lunavo.android.api.Artist
import app.lunavo.android.api.Best
import app.lunavo.android.api.SearchResult
import app.lunavo.android.data.Catalog
import app.lunavo.android.data.SearchState
import app.lunavo.android.playback.PlayContext
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.PlayerState

private val FILTER_OPTIONS = listOf("Всё", "Треки", "Альбомы", "Артисты").mapIndexed { index, title -> "$index" to title }
private const val ALL = 0
private const val TRACKS = 1
private const val ALBUMS = 2
private const val ARTISTS = 3

/**
 * Поиск (перенос SearchPage.qml): поле с задержкой ввода, фильтры-чипы. «Всё» — лучший результат
 * и по несколько из каждой категории, остальные фильтры — вся категория.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SearchScreen(
    catalog: Catalog,
    player: PlayerConnection,
    playerState: PlayerState,
    contentPadding: PaddingValues,
    onOpenAlbum: (Album) -> Unit,
    onOpenArtist: (Artist) -> Unit,
) {
    val query by catalog.query.collectAsStateWithLifecycle()
    val state by catalog.search.collectAsStateWithLifecycle()
    var filter by rememberSaveable { mutableIntStateOf(ALL) }
    val focus = LocalFocusManager.current
    Column(Modifier.fillMaxSize().padding(top = contentPadding.calculateTopPadding())) {
        val colors = MaterialTheme.colorScheme
        val field: @Composable (Modifier) -> Unit = { modifier -> Row(modifier.padding(vertical = 4.dp)
            .clip(CircleShape).background(colors.surfaceContainer).padding(end = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            TextField(value = query, onValueChange = catalog::search, modifier = Modifier.weight(1f),
                singleLine = true, placeholder = { Text("Трек, альбом, исполнитель", maxLines = 1, overflow = TextOverflow.Ellipsis) },
                shape = CircleShape,
                trailingIcon = if (query.isNotEmpty()) ({ IconButton(onClick = { catalog.search("") }) { Symbol("close") } }) else null,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Search),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onSearch = { focus.clearFocus() }),
                colors = TextFieldDefaults.colors(focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent,
                    focusedIndicatorColor = Color.Transparent, unfocusedIndicatorColor = Color.Transparent))
            Box(Modifier.size(48.dp).clip(CircleShape).background(colors.primary).clickable { focus.clearFocus() }
                .semantics { contentDescription = "Найти" }, contentAlignment = Alignment.Center) {
                Symbol("search", size = 22.dp, tint = colors.onPrimary)
            }
        } }
        val choices: @Composable (Modifier) -> Unit = { modifier ->
            BoxWithConstraints(modifier) {
                val density = LocalDensity.current
                val scrollable = maxWidth < 280.dp || density.fontScale > 1.35f
                if (scrollable) {
                    val cell = (86f * density.fontScale.coerceAtLeast(1f)).dp
                    val scroll = rememberScrollState()
                    LaunchedEffect(filter, cell) {
                        val target = with(density) { (cell * filter).roundToPx() }
                        scroll.animateScrollTo(target.coerceIn(0, scroll.maxValue))
                    }
                    Row(Modifier.fillMaxWidth().horizontalScroll(scroll)) {
                        PillChoices(FILTER_OPTIONS, "$filter", { filter = it.toInt() }, columns = 4,
                            modifier = Modifier.width(cell * 4 + 18.dp))
                    }
                } else PillChoices(FILTER_OPTIONS, "$filter", { filter = it.toInt() }, columns = 4)
            }
        }
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 18.dp)) {
            val wide = maxWidth >= 460.dp
            if (wide) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                field(Modifier.weight(.85f)); choices(Modifier.weight(1.15f))
            } else Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                field(Modifier.fillMaxWidth()); choices(Modifier.fillMaxWidth().padding(bottom = 8.dp))
            }
        }
        val bottom = contentPadding.calculateBottomPadding() + 16.dp
        // Состояние поиска и фильтр сменяются через fade through: новое всплывает снизу
        AnimatedContent(
            modifier = Modifier.weight(1f).fillMaxWidth(),
            targetState = state to filter,
            contentKey = { (search, chosen) -> if (search is SearchState.Found) "found:$chosen:${search.result.hashCode()}" else search::class },
            transitionSpec = {
                (fadeIn(tween(260, delayMillis = 60)) + slideInVertically(tween(460, delayMillis = 60, easing = Motion.EmphasizedDecelerate)) { it / 24 }) togetherWith
                    fadeOut(tween(120))
            },
            label = "search",
        ) { (search, chosen) ->
            when (search) {
                is SearchState.Found -> Results(search.result, chosen, { filter = it }, player, playerState, bottom, onOpenAlbum, onOpenArtist)
                SearchState.Loading -> Box(Modifier.fillMaxSize().padding(top = 64.dp), contentAlignment = Alignment.TopCenter) {
                    LoadingIndicator(Modifier.size(64.dp))
                }
                else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                    val colors = MaterialTheme.colorScheme
                    Surface(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 12.dp), shape = RoundedCornerShape(22.dp),
                        color = colors.surfaceContainerLow) {
                        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally) {
                            Symbol(if (search is SearchState.Failed) "cloud_off" else "search", size = 28.dp, tint = colors.primary)
                            Text(when (search) { SearchState.Empty -> "Ничего не нашлось"; is SearchState.Failed -> "Поиск не ответил"; else -> "Что послушаем?" },
                                style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                            Text(when (search) { SearchState.Empty -> "Попробуйте написать иначе"; is SearchState.Failed -> search.error; else -> "Ищите треки, альбомы и исполнителей" },
                                style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Results(
    result: SearchResult,
    filter: Int,
    onFilter: (Int) -> Unit,
    player: PlayerConnection,
    playerState: PlayerState,
    bottom: androidx.compose.ui.unit.Dp,
    onOpenAlbum: (Album) -> Unit,
    onOpenArtist: (Artist) -> Unit,
) {
    val focus = LocalFocusManager.current
    val all = filter == ALL
    val tracks = if (all) result.tracks.take(5) else result.tracks
    val artists = if (all) result.artists.take(TILE_COLUMNS) else result.artists
    val albums = if (all) result.albums.take(TILE_COLUMNS) else result.albums
    val play: (Int) -> Unit = {
        focus.clearFocus()
        player.play(result.tracks, it, PlayContext.Search)
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = bottom)) {
        val emptyCategory = when (filter) {
            TRACKS -> if (tracks.isEmpty()) "Треки не найдены" else null
            ALBUMS -> if (albums.isEmpty()) "Альбомы не найдены" else null
            ARTISTS -> if (artists.isEmpty()) "Исполнители не найдены" else null
            else -> null
        }
        if (emptyCategory != null) item(key = "empty-filter") {
            EmptyState("search", emptyCategory, Modifier.fillMaxWidth().padding(top = 12.dp),
                actionText = "Все результаты", onAction = { onFilter(ALL) })
        }
        val best = result.best
        if (all && best != null) {
            item(key = "best") {
                BestCard(best, playerState, onClick = {
                    when {
                        best.artist != null -> onOpenArtist(best.artist)
                        best.album != null -> onOpenAlbum(best.album)
                        best.track != null -> result.tracks.indexOfFirst { it.fullId == best.track.fullId }.let {
                            if (it >= 0) play(it) else player.play(listOf(best.track), 0, PlayContext.Search)
                        }
                    }
                })
            }
        }
        if (tracks.isNotEmpty() && (all || filter == TRACKS)) {
            item(key = "tracks") {
                SectionHeader("Треки", actionText = if (all && result.tracks.size > tracks.size) "Все" else "", onAction = { onFilter(TRACKS) })
            }
            // Один трек может прийти дважды (разные издания) — ключ с номером строки
            itemsIndexed(tracks, key = { index, track -> "$index:${track.id}" }) { index, track ->
                Box(Modifier.padding(horizontal = 18.dp)) {
                    TrackRow(track, current = track.fullId == playerState.track?.fullId, onClick = { play(index) })
                }
            }
        }
        if (artists.isNotEmpty() && (all || filter == ARTISTS)) {
            item(key = "artists") {
                SectionHeader("Исполнители", actionText = if (all && result.artists.size > artists.size) "Все" else "", onAction = { onFilter(ARTISTS) })
            }
            itemsIndexed(artists, key = { index, artist -> "artist:$index:${artist.id}" }) { _, artist ->
                CatalogResultRow(artist.cover(200), artist.name, "Исполнитель", { onOpenArtist(artist) }, Modifier.padding(horizontal = 18.dp), placeholder = "person")
            }
        }
        if (albums.isNotEmpty() && (all || filter == ALBUMS)) {
            item(key = "albums") {
                SectionHeader("Альбомы", actionText = if (all && result.albums.size > albums.size) "Все" else "", onAction = { onFilter(ALBUMS) })
            }
            itemsIndexed(albums, key = { index, album -> "album:$index:${album.id}" }) { _, album ->
                CatalogResultRow(album.cover(200), album.title, album.artists.ifEmpty { "Альбом" }, { onOpenAlbum(album) }, Modifier.padding(horizontal = 18.dp))
            }
        }
    }
}

/** Лучший результат: крупная карточка с обложкой в фигуре; у трека — кнопка воспроизведения. */
@Composable
private fun BestCard(best: Best, playerState: PlayerState, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val cover = best.track?.cover(400) ?: best.album?.cover(400) ?: best.artist?.cover(400).orEmpty()
    val title = best.track?.title ?: best.album?.title ?: best.artist?.name.orEmpty()
    val subtitle = best.track?.artists ?: best.album?.artists.orEmpty()
    val overline = when {
        best.track != null -> "ТРЕК"
        best.album != null -> best.album.kind.uppercase()
        else -> "ИСПОЛНИТЕЛЬ"
    }
    Surface(
        onClick = onClick,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 4.dp),
        shape = RoundedCornerShape(24.dp),
        color = colors.surfaceContainerHigh,
    ) {
        Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundedArtwork(cover, Modifier.size(72.dp), corner = if (best.artist != null) 36.dp else 16.dp,
                placeholder = if (best.artist != null) "person" else "album")
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Overline(overline)
                Text(title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (subtitle.isNotEmpty()) {
                    Text(subtitle, style = MaterialTheme.typography.bodyLarge, color = colors.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (best.track != null) {
                Spacer(Modifier.width(8.dp))
                RoundPlayButton(playing = playerState.playing && playerState.track?.id == best.track.id, onClick = onClick, size = 56.dp)
            }
        }
    }
}
