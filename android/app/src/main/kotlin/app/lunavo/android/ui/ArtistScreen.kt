package app.lunavo.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.api.Album
import app.lunavo.android.data.ArtistData
import app.lunavo.android.playback.PlayContext
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.playback.PlayerState

/**
 * Исполнитель (перенос ArtistPage.qml): шапка — фото в фигуре (пока играет его музыка, круг морфится
 * в «печеньку»), Слушать / Перемешать; популярные треки; альбомы и синглы плитками. За шапкой плывут фигуры.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ArtistScreen(
    data: ArtistData,
    player: PlayerConnection,
    playerState: PlayerState,
    contentPadding: PaddingValues,
    onRetry: () -> Unit,
    onBack: () -> Unit,
    onOpenAlbum: (Album) -> Unit,
    onSimilar: () -> Unit, onRecommendations: () -> Unit,
) {
    val artist by data.info.collectAsStateWithLifecycle()
    val albums by data.albums.collectAsStateWithLifecycle()
    val tracks by data.popular.tracks.collectAsStateWithLifecycle()
    val playable = remember(tracks) { tracks.filter { it.available } }
    val loading by data.popular.loading.collectAsStateWithLifecycle()
    val error by data.popular.error.collectAsStateWithLifecycle()
    var allPopular by rememberSaveable { mutableStateOf(false) }
    var allAlbums by rememberSaveable { mutableStateOf(false) }
    val name = artist?.name.orEmpty()
    val playingHere = playerState.playing && tracks.any { it.id == playerState.track?.id }

    val listState = rememberLazyListState()
    Box(Modifier.fillMaxSize().padding(top = contentPadding.calculateTopPadding())) {
        Column {
            PageTitle(name.ifEmpty { "Исполнитель" }, onBack = onBack, maxLines = 2)
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(bottom = contentPadding.calculateBottomPadding() + 16.dp)) {
                item(key = "header") {
                    Column(Modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 4.dp, bottom = 8.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            RoundedArtwork(artist?.cover(600).orEmpty(), Modifier.size(72.dp), corner = 36.dp, placeholder = "person")
                            Spacer(Modifier.width(12.dp))
                            Text("Исполнитель", style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                        if (artist != null) {
                            androidx.compose.material3.TextButton(onClick = onSimilar, modifier = Modifier.fillMaxWidth()) { Text("Похожие исполнители") }
                            androidx.compose.material3.TextButton(onClick = onRecommendations, modifier = Modifier.fillMaxWidth()) { Text("Рекомендации исполнителя") }
                        }
                        if (tracks.isNotEmpty()) {
                            Spacer(Modifier.height(8.dp))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                val padding = PaddingValues(start = 14.dp, end = 18.dp)
                                Button(onClick = { if (playable.isNotEmpty()) player.play(playable, 0, PlayContext.Artist) }, enabled = playable.isNotEmpty(), contentPadding = padding) {
                                    Symbol("play_arrow", size = 18.dp, filled = true)
                                    Spacer(Modifier.width(6.dp))
                                    Text("Слушать")
                                }
                                FilledTonalButton(
                                    onClick = { if (playable.isNotEmpty()) player.play(playable, playable.indices.random(), PlayContext.Artist, shuffle = true) },
                                    enabled = playable.isNotEmpty(), contentPadding = padding,
                                ) {
                                    Symbol("shuffle", size = 18.dp)
                                    Spacer(Modifier.width(6.dp))
                                    Text("Перемешать")
                                }
                            }
                        }
                    }
                }
                if (error.isNotEmpty()) {
                    item(key = "error") {
                        EmptyState("person_off", "Исполнитель не загрузился", Modifier.fillMaxWidth().padding(top = 24.dp), text = error, actionText = "Повторить", onAction = onRetry)
                    }
                }
                if (tracks.isNotEmpty()) {
                    item(key = "popular") {
                        SectionHeader(
                            "Популярные треки",
                            Modifier.animateItem(),
                            actionText = if (tracks.size > POPULAR) (if (allPopular) "Свернуть" else "Все") else "",
                            onAction = { allPopular = !allPopular },
                        )
                    }
                    itemsIndexed(if (allPopular) tracks else tracks.take(POPULAR), key = { index, track -> "$index:${track.fullId}" }) { index, track ->
                        Box(Modifier.animateItem().padding(horizontal = 18.dp)) {
                            TrackRow(track, current = track.fullId == playerState.track?.fullId, onClick = { player.play(tracks, index, PlayContext.Artist) }, number = index + 1)
                        }
                    }
                }
                if (albums.isNotEmpty()) {
                    val shown = if (allAlbums) albums else albums.take(TILE_COLUMNS * 2)
                    item(key = "albums") {
                        SectionHeader(
                            "Альбомы и синглы",
                            Modifier.animateItem(),
                            actionText = if (albums.size > TILE_COLUMNS * 2) (if (allAlbums) "Свернуть" else "Все") else "",
                            onAction = { allAlbums = !allAlbums },
                        )
                    }
                    itemsIndexed(shown, key = { index, album -> "albums:$index:${album.id}" }) { _, album ->
                        CatalogResultRow(album.cover(200), album.title, album.artists.ifEmpty { "Альбом" }, { onOpenAlbum(album) }, Modifier.padding(horizontal = 18.dp).animateItem())
                    }
                }
                if (loading) {
                    item(key = "loading") {
                        Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { LoadingIndicator(Modifier.size(64.dp)) }
                    }
                }
            }
        }
    }
}

private const val POPULAR = 5
