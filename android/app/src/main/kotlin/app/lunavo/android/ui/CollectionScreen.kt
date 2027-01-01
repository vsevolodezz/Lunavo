package app.lunavo.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.api.Playlist
import app.lunavo.android.data.Library

/** Collection cards + compact navigation rows, with all native playlist destinations retained. */
@Composable
fun CollectionScreen(
    library: Library,
    contentPadding: PaddingValues,
    onOpenLiked: () -> Unit,
    downloadedCount: Int,
    showSaved: Boolean = downloadedCount > 0,
    onOpenDownloaded: () -> Unit,
    onOpenPlaylist: (Playlist) -> Unit,
    onOpenQueue: (() -> Unit)? = null,
    onHistory: () -> Unit,
    onExclusions: () -> Unit,
) {
    val playlists by library.playlists.collectAsStateWithLifecycle()
    val liked by library.liked.collectAsStateWithLifecycle()
    val missing by library.likedList.missing.collectAsStateWithLifecycle()
    val likedCount = liked.size + missing.first + missing.second
    val notice by library.notice.collectAsStateWithLifecycle()
    val loading by library.playlistsLoading.collectAsStateWithLifecycle()
    val loadError by library.playlistsError.collectAsStateWithLifecycle()
    var createOpen by remember { mutableStateOf(false) }
    val colors = MaterialTheme.colorScheme
    LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp),
        contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = contentPadding.calculateTopPadding() + 4.dp,
            bottom = contentPadding.calculateBottomPadding() + 16.dp)) {
        if (notice.isNotEmpty()) item(key = "notice") {
            Text(notice, style = MaterialTheme.typography.bodyMedium, color = colors.error)
        }
        item(key = "cards") {
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val paired = showSaved && maxWidth >= 280.dp && androidx.compose.ui.platform.LocalDensity.current.fontScale <= 1.35f
                val likes: @Composable (Modifier) -> Unit = { modifier ->
                    CollectionCard("Мне нравится", if (likedCount == 0) "Любимые треки" else tracksCount(likedCount), "favorite", colors.primaryContainer, colors.onPrimaryContainer,
                        colors.primary, colors.onPrimary, onOpenLiked, modifier)
                }
                val downloads: @Composable (Modifier) -> Unit = { modifier ->
                    CollectionCard("Сохранённые", if (downloadedCount == 0) "Без интернета" else "${tracksCount(downloadedCount)} · офлайн", "download_done", colors.tertiaryContainer, colors.onTertiaryContainer,
                        colors.tertiary, colors.onTertiary, onOpenDownloaded, modifier)
                }
                if (paired) Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    likes(Modifier.weight(1f)); downloads(Modifier.weight(1f))
                } else Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    likes(Modifier.fillMaxWidth()); if (showSaved) downloads(Modifier.fillMaxWidth())
                }
            }
        }
        if (onOpenQueue != null) item(key = "queue") {
            Entry("Очередь", "Что играет дальше", onOpenQueue) {
                Box(Modifier.size(48.dp).clip(RoundedCornerShape(16.dp)).background(colors.secondaryContainer), contentAlignment = Alignment.Center) {
                    Symbol("queue_music", size = 24.dp, tint = colors.onSecondaryContainer)
                }
            }
        }
        item(key = "history") { Entry("История", "Недавно прослушанные треки", onHistory) { PlaylistBadge("history") } }
        item(key = "exclusions") { Entry("Исключённые исполнители", "Настройки рекомендаций", onExclusions) { PlaylistBadge("person") } }
        item(key = "playlists") {
            Text("Плейлисты", Modifier.padding(top = 12.dp, bottom = 2.dp), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
        }
        item(key = "new-playlist") {
            Entry("Новый плейлист", "Создать свою подборку", { createOpen = true }) { PlaylistBadge("playlist_add") }
        }
        if (loading || loadError.isNotEmpty() || playlists.isEmpty()) item(key = "playlist-status") {
            when {
                loading -> PlaylistStatus("Загружаем плейлисты…", busy = true)
                loadError.isNotEmpty() -> PlaylistStatus(loadError, failed = true, retry = library::refreshPlaylists)
                else -> PlaylistStatus("Здесь будут ваши плейлисты. Создайте первый.")
            }
        }
        itemsIndexed(playlists, key = { index, playlist -> "$index:${playlist.id}" }) { _, playlist ->
            Entry(playlist.title, tracksCount(playlist.trackCount), { onOpenPlaylist(playlist) }, Modifier.animateItem()) {
                RoundedArtwork(playlist.cover(200), Modifier.size(48.dp), corner = 16.dp, placeholder = "queue_music")
            }
        }
    }
    if (createOpen) CreatePlaylistDialog(onDismiss = { createOpen = false }) { name, done ->
        library.createPlaylist(name, null, done)
    }
}

@Composable
private fun CollectionCard(title: String, subtitle: String, icon: String, color: Color, content: Color,
                           tile: Color, tileContent: Color, onClick: () -> Unit, modifier: Modifier) {
    Column(modifier.heightIn(min = 118.dp).clip(RoundedCornerShape(24.dp)).background(color).clickable(onClick = onClick)
        .padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(Modifier.size(46.dp).clip(RoundedCornerShape(15.dp)).background(tile), contentAlignment = Alignment.Center) {
            Symbol(icon, size = 24.dp, filled = true, tint = tileContent)
        }
        Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold,
            color = content, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(subtitle, style = MaterialTheme.typography.labelMedium, color = content, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Entry(title: String, subtitle: String, onClick: () -> Unit, modifier: Modifier = Modifier, leading: @Composable () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Row(modifier.fillMaxWidth().heightIn(min = 64.dp).clip(RoundedCornerShape(18.dp)).background(colors.surfaceContainerLow)
        .clickable(onClick = onClick).padding(horizontal = 8.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        leading()
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Symbol("chevron_right", size = 22.dp, tint = colors.onSurfaceVariant)
        Spacer(Modifier.width(4.dp))
    }
}
