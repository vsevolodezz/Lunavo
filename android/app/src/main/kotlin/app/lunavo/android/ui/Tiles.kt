package app.lunavo.android.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.lunavo.android.api.Album
import app.lunavo.android.api.Artist

/**
 * Плитка альбома или исполнителя: обложка в фигуре MD3E, название, подпись. Под пальцем фигура морфится
 * (на десктопе — при наведении), у исполнителей — круг.
 */
@Composable
fun MediaTile(
    cover: String,
    title: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    subtitle: String = "",
    round: Boolean = false,
    placeholder: String = "album",
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val align = if (round) Alignment.CenterHorizontally else Alignment.Start
    Column(modifier.clickable(source, indication = null, onClick = onClick), horizontalAlignment = align) {
        RoundedArtwork(cover, Modifier.fillMaxWidth().aspectRatio(1f), corner = if (round) 200.dp else 18.dp, placeholder = placeholder)
        Spacer(Modifier.height(8.dp))
        Text(
            title,
            style = MaterialTheme.typography.titleSmall,
            textAlign = if (round) TextAlign.Center else TextAlign.Start,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (subtitle.isNotEmpty()) {
            Text(
                subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** Ряд плиток сетки: одинаковая ширина, недостающие места остаются пустыми. */
@Composable
fun <T> TileRow(items: List<T>, columns: Int = TILE_COLUMNS, tile: @Composable (T, Modifier) -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        for (item in items) tile(item, Modifier.weight(1f))
        repeat(columns - items.size) { Spacer(Modifier.weight(1f).width(0.dp)) }
    }
}

@Composable
fun AlbumTile(album: Album, modifier: Modifier, artist: Boolean = false, onOpen: (Album) -> Unit) {
    val year = album.year.takeIf { it > 0 }?.toString().orEmpty()
    val subtitle = if (artist) listOf(album.artists, year) else listOf(year, album.kind)
    MediaTile(album.cover(400), album.title, { onOpen(album) }, modifier, subtitle = subtitle.filter { it.isNotEmpty() }.joinToString(" · "))
}

@Composable
fun ArtistTile(artist: Artist, modifier: Modifier, onOpen: (Artist) -> Unit) {
    MediaTile(artist.cover(400), artist.name, { onOpen(artist) }, modifier, round = true, placeholder = "person")
}

const val TILE_COLUMNS = 2


@Composable
fun CatalogResultRow(cover: String, title: String, subtitle: String, onClick: () -> Unit,
                     modifier: Modifier = Modifier, placeholder: String = "album") {
    val colors = MaterialTheme.colorScheme
    Row(modifier.fillMaxWidth().padding(vertical = 3.dp).heightIn(min = 66.dp).clip(RoundedCornerShape(18.dp))
        .background(colors.surfaceContainerLow).clickable(onClick = onClick).padding(horizontal = 8.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically) {
        RoundedArtwork(cover, Modifier.size(52.dp), corner = 14.dp, placeholder = placeholder)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, color = colors.onSurface,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(subtitle, style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant,
                maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Symbol("chevron_right", size = 22.dp, tint = colors.onSurfaceVariant)
    }
}
