package app.lunavo.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.lunavo.android.api.Playlist
import app.lunavo.android.data.PLAYLIST_NAME_LIMIT
import app.lunavo.android.data.validPlaylistName

@Composable
internal fun PlaylistBadge(icon: String, destructive: Boolean = false) {
    val colors = MaterialTheme.colorScheme
    Box(Modifier.size(52.dp).clip(RoundedCornerShape(18.dp))
        .background(if (destructive) colors.errorContainer else colors.primaryContainer), contentAlignment = Alignment.Center) {
        Symbol(icon, size = 27.dp, tint = if (destructive) colors.onErrorContainer else colors.onPrimaryContainer)
    }
}

@Composable
internal fun PlaylistNameField(
    name: String, onName: (String) -> Unit, enabled: Boolean, onSubmit: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val focus = remember { FocusRequester() }
    val manager = LocalFocusManager.current
    LaunchedEffect(Unit) { focus.requestFocus() }
    val invalid = name.isNotEmpty() && validPlaylistName(name) == null
    OutlinedTextField(
        value = name, onValueChange = onName, enabled = enabled, singleLine = true,
        label = { Text("Название") }, placeholder = { Text("Например, В дорогу") },
        leadingIcon = { Symbol("queue_music", tint = colors.onSurfaceVariant) },
        shape = RoundedCornerShape(18.dp), isError = invalid,
        supportingText = {
            Text(when {
                name.trim().length > PLAYLIST_NAME_LIMIT -> "Не более $PLAYLIST_NAME_LIMIT символов"
                name.trim().isEmpty() && invalid -> "Введите название"
                invalid -> "Введите название без переносов строк"
                else -> "${name.trim().length} / $PLAYLIST_NAME_LIMIT"
            })
        },
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = {
            if (enabled && validPlaylistName(name) != null) { manager.clearFocus(); onSubmit() }
        }),
        modifier = Modifier.fillMaxWidth().focusRequester(focus),
    )
}

@Composable
internal fun PlaylistStatus(text: String, busy: Boolean = false, failed: Boolean = false, retry: (() -> Unit)? = null) {
    val colors = MaterialTheme.colorScheme
    val ink = if (failed) colors.onErrorContainer else colors.onSurfaceVariant
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(if (failed) colors.errorContainer else colors.surfaceContainerHigh)
        .padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (busy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
            else Symbol(if (failed) "info" else "queue_music", size = 22.dp, tint = ink)
            Text(text, Modifier.weight(1f), color = ink, style = MaterialTheme.typography.bodyMedium)
        }
        if (retry != null) TextButton(onClick = retry, modifier = Modifier.align(Alignment.End)) {
            Text("Повторить", color = ink)
        }
    }
}

@Composable
internal fun CreatePlaylistDialog(
    onDismiss: () -> Unit,
    create: (String, (String?) -> Unit) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val colors = MaterialTheme.colorScheme
    val manager = LocalFocusManager.current
    fun submit() {
        val valid = validPlaylistName(name) ?: return
        if (busy) return
        manager.clearFocus()
        busy = true; error = ""
        create(valid) { result ->
            busy = false
            if (result == null) onDismiss() else error = result
        }
    }
    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        icon = { PlaylistBadge("playlist_add") },
        title = { Text("Новый плейлист", fontWeight = FontWeight.SemiBold) },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Text("Соберите музыку в отдельную подборку. Треки можно добавить в любое время.",
                    style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
                PlaylistNameField(name, { name = it; error = "" }, !busy, ::submit)
                if (error.isNotEmpty()) PlaylistStatus(error, failed = true)
            }
        },
        confirmButton = { Button(onClick = ::submit, enabled = !busy && validPlaylistName(name) != null, modifier = Modifier.heightIn(min = 48.dp)) {
            if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
            else Text("Создать")
        } },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !busy, modifier = Modifier.heightIn(min = 48.dp)) { Text("Отмена") } },
        shape = RoundedCornerShape(28.dp), containerColor = colors.surfaceContainerHigh,
    )
}

@Composable
internal fun DeletePlaylistDialog(
    playlist: Playlist,
    onDismiss: () -> Unit,
    delete: ((String?) -> Unit) -> Unit,
) {
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    val colors = MaterialTheme.colorScheme
    AlertDialog(
        onDismissRequest = { if (!busy) onDismiss() },
        icon = { PlaylistBadge("delete_outline", destructive = true) },
        title = { Text("Удалить плейлист?", fontWeight = FontWeight.SemiBold) },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(colors.surfaceContainer)
                    .padding(10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    RoundedArtwork(playlist.cover(200), Modifier.size(48.dp), corner = 12.dp, placeholder = "queue_music")
                    Column(Modifier.weight(1f)) {
                        Text(playlist.title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text(tracksCount(playlist.trackCount), style = MaterialTheme.typography.bodySmall, color = colors.onSurfaceVariant)
                    }
                }
                Text("Плейлист исчезнет из коллекции. Отдельные треки, скачанные записи и отметки «Мне нравится» останутся.",
                    color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                Text("Это действие нельзя отменить.", color = colors.error, style = MaterialTheme.typography.bodyMedium)
                if (error.isNotEmpty()) PlaylistStatus(error, failed = true)
            }
        },
        confirmButton = {
            Button(onClick = {
                if (!busy) {
                    busy = true; error = ""
                    delete { result -> busy = false; if (result == null) onDismiss() else error = result }
                }
            }, enabled = !busy, modifier = Modifier.heightIn(min = 48.dp),
                colors = ButtonDefaults.buttonColors(containerColor = colors.error, contentColor = colors.onError)) {
                if (busy) CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                else Text("Удалить")
            }
        },
        dismissButton = { TextButton(onClick = onDismiss, enabled = !busy, modifier = Modifier.heightIn(min = 48.dp)) { Text("Отмена") } },
        shape = RoundedCornerShape(28.dp), containerColor = colors.surfaceContainerHigh,
    )
}
