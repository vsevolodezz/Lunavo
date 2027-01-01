package app.lunavo.android.ui

import androidx.compose.foundation.border
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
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
import app.lunavo.android.data.playlistNameLength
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
    var focused by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(12.dp)
    BasicTextField(
        value = name, onValueChange = onName, enabled = enabled, singleLine = true,
        textStyle = MaterialTheme.typography.bodyMedium.copy(color = colors.onSurface),
        cursorBrush = SolidColor(colors.primary),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = {
            if (enabled && validPlaylistName(name) != null) { manager.clearFocus(); onSubmit() }
        }),
        modifier = Modifier.fillMaxWidth().focusRequester(focus).onFocusChanged { focused = it.isFocused }
            .semantics { contentDescription = "Название" },
        decorationBox = { inner ->
            Box(Modifier.fillMaxWidth().heightIn(min = 42.dp).clip(shape).background(colors.surfaceContainerHigh)
                .border(1.dp, if (invalid) colors.error else if (focused) colors.primary else colors.outlineVariant, shape)
                .padding(horizontal = 12.dp, vertical = 7.dp), contentAlignment = Alignment.CenterStart) {
                if (name.isEmpty()) Text("Например, В дорогу", color = colors.onSurfaceVariant)
                inner()
            }
        },
    )
    Text(when {
        playlistNameLength(name) > PLAYLIST_NAME_LIMIT -> "Не более $PLAYLIST_NAME_LIMIT символов"
        name.trim().isEmpty() && invalid -> "Введите название"
        invalid -> "Введите название без переносов строк"
        else -> "${playlistNameLength(name)} / $PLAYLIST_NAME_LIMIT · Публичный плейлист"
    }, color = if (invalid) colors.error else colors.onSurfaceVariant)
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
    trackTitle: String? = null,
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
    LunavoDialog("Новый плейлист", "Создать", ::submit, onDismiss,
        enabled = validPlaylistName(name) != null, busy = busy) {
        Text(trackTitle?.let { "Создадим плейлист и добавим «$it»." } ?: "Создайте плейлист и добавляйте любимые треки.")
        Text("Название")
        PlaylistNameField(name, { name = it; error = "" }, !busy, ::submit)
        if (error.isNotEmpty()) PlaylistStatus(error, failed = true)
    }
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
    LunavoDialog("Удалить плейлист?", "Удалить", onConfirm = {
        if (!busy) {
            busy = true; error = ""
            delete { result -> busy = false; if (result == null) onDismiss() else error = result }
        }
    }, onDismiss = onDismiss, destructive = true, busy = busy) {
        Text("«${playlist.title}» (треков: ${playlist.trackCount.coerceAtLeast(0)}) будет удалён из аккаунта. Отменить удаление нельзя.")
        if (error.isNotEmpty()) PlaylistStatus(error, failed = true)
    }
}
