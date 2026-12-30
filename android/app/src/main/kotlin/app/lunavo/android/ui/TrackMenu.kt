package app.lunavo.android.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.SheetValue
import androidx.compose.material3.TextButton
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.Player
import app.lunavo.android.App
import app.lunavo.android.api.Playlist
import app.lunavo.android.api.Track
import app.lunavo.android.data.offlinePlan
import app.lunavo.android.data.offlineControl
import app.lunavo.android.data.OfflineControl
import app.lunavo.android.data.validPlaylistName
import app.lunavo.android.playback.PlayerState
import kotlinx.coroutines.launch

/** Открыть меню трека. Строки треков и пилюля мини-плеера зовут его по долгому нажатию. */
val LocalTrackMenu = staticCompositionLocalOf<(Track) -> Unit> { {} }

/** То, что меню просит у главного экрана: он владеет разделами и полноэкранным плеером. */
class TrackMenuActions(
    val openQueue: () -> Unit,
    val openSettings: () -> Unit,
    /** Страница вида `album:ID`, `album:ID#TRACK` или `artist:ID`. */
    val openPage: (String) -> Unit,
)

/**
 * Меню трека (перенос TrackMenu.qml): волна, повтор, очередь, плейлисты, переходы. На телефоне
 * это нижний лист поверх всего приложения; подменю «Добавить в плейлист» —
 * страницы того же листа. Пункты собраны в группы: у группы скруглены внешние углы, между пунктами —
 * узкий зазор, нажатый пункт скругляется сильнее.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TrackMenuSheet(track: Track, app: App, state: PlayerState, actions: TrackMenuActions, onDismiss: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    var busy by remember { mutableStateOf(false) }
    var mutationError by remember { mutableStateOf("") }
    val sheet = rememberModalBottomSheetState(skipPartiallyExpanded = true, confirmValueChange = { !busy || it != SheetValue.Hidden })
    val scope = rememberCoroutineScope()
    val library = app.library
    var page by rememberSaveable { mutableStateOf("") }
    val depth = if (page.isEmpty()) 0 else if (page == "new") 2 else 1

    fun submit(mutate: ((String?) -> Unit) -> Unit) {
        if (busy) return
        busy = true; mutationError = ""
        mutate { failure ->
            busy = false
            if (failure == null) {
                scope.launch { sheet.hide() }.invokeOnCompletion { onDismiss() }
            } else mutationError = failure
        }
    }

    // Лист сначала уезжает вниз и только потом выполняется действие: переход не дёргает экран под ним
    fun close(then: () -> Unit = {}) {
        scope.launch { sheet.hide() }.invokeOnCompletion {
            onDismiss()
            then()
        }
    }

    ModalBottomSheet(
        onDismissRequest = { if (!busy) onDismiss() },
        sheetState = sheet,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        containerColor = colors.surfaceContainerLow,
        contentColor = colors.onSurface,
    ) {
        // imePadding: на странице «Новый плейлист» лист поднимается над клавиатурой
        Column(Modifier.fillMaxWidth().imePadding().padding(horizontal = 16.dp).padding(bottom = 16.dp)) {
            // Шапка: чей это список действий. Лайк — здесь: в строках треков его можно только снять
            if (page != "new") Row(Modifier.fillMaxWidth().padding(start = 4.dp, bottom = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                RoundedArtwork(track.cover(200), Modifier.size(56.dp), corner = 16.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(track.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(track.artists, style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                LikeButton(track, library)
            }

            val shift = with(LocalDensity.current) { 64.dp.roundToPx() }
            AnimatedContent(
                targetState = page to depth,
                transitionSpec = {
                    // shared axis X, как между страницами приложения: вглубь — справа, назад — слева
                    val way = if (targetState.second >= initialState.second) 1 else -1
                    val move = tween<IntOffset>(Motion.SpatialFast, easing = Motion.EmphasizedDecelerate)
                    (fadeIn(tween(220, delayMillis = 60)) + slideInHorizontally(move) { way * shift }) togetherWith
                        (fadeOut(tween(120)) + slideOutHorizontally(move) { -way * shift / 2 })
                },
                label = "menu",
            ) { (shown, _) ->
                Column(Modifier.fillMaxWidth().heightIn(max = 520.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    when (shown) {
                        "" -> Main(track, app, state, onPage = { page = it }, close = ::close, actions = actions)
                        "playlists" -> Playlists(app, busy, mutationError,
                            onBack = { mutationError = ""; page = "" },
                            onNew = { mutationError = ""; page = "new" },
                            onChoose = { playlist -> submit { done -> library.addToPlaylist(track, playlist, done) } })
                        "new" -> NewPlaylist(busy, mutationError,
                            onBack = { mutationError = ""; page = "playlists" }) { title ->
                            submit { done -> library.createPlaylist(title, track, done) }
                        }
                        "artists" -> {
                            Back("Исполнители", onBack = { page = "" })
                            Group {
                                track.artistRefs.forEachIndexed { index, artist ->
                                    Item("person", artist.name, at(index, track.artistRefs.size)) { close { actions.openPage("artist:${artist.id}") } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ColumnScope.Main(
    track: Track,
    app: App,
    state: PlayerState,
    onPage: (String) -> Unit,
    close: (() -> Unit) -> Unit,
    actions: TrackMenuActions,
) {
    val seed = "track:${track.id}"
    val pins by app.library.pins.collectAsStateWithLifecycle()
    val pinned = seed in pins
    val current = state.track?.id == track.id
    val hasAlbum = track.albumId.isNotEmpty()

    Group {
        Item("push_pin", if (pinned) "Открепить Мою волну" else "Закрепить Мою волну", Place.First, chosen = pinned) {
            app.library.toggleWavePin(seed)
            close {}
        }
        Item("radio", "Моя волна по треку", Place.Last) {
            app.wave.playStation(seed)
            close {}
        }
    }
    Group {
        val repeating = state.repeat != Player.REPEAT_MODE_OFF
        if (current) {
            val one = state.repeat == Player.REPEAT_MODE_ONE
            // лист остаётся открытым при переключении повтора; у волны нет повтора всей очереди
            Item(if (one) "repeat_one" else "repeat", "Повторять", Place.First, chosen = repeating, note = if (one) "Один трек" else if (repeating) "Всю очередь" else "") {
                app.player.cycleRepeat()
            }
        }
        Item("queue_music", "Открыть очередь", if (current) Place.Middle else Place.First, enabled = state.track != null) { close(actions.openQueue) }
        Item("tune", "Настройки звука", Place.Last) { close(actions.openSettings) }
    }
    val saved by app.downloads.done.collectAsStateWithLifecycle()
    val queued by app.downloads.pending.collectAsStateWithLifecycle()
    val permission by app.downloads.ownerPermission.collectAsStateWithLifecycle()
    val catalog by app.downloads.ownerCatalog.collectAsStateWithLifecycle()
    val checking by app.downloads.checking.collectAsStateWithLifecycle()
    val plan = offlinePlan(listOf(track), saved.keys, queued.map { it.id }.toSet()) { id ->
        permission.enabled && catalog?.entry(id)?.downloadAllowed == true
    }
    val offlineAction = offlineControl(plan, checking = checking)
    if (offlineAction != OfflineControl.Hidden && offlineAction != OfflineControl.Checking) Group {
        Item(if (offlineAction == OfflineControl.Remove) "download_done" else "download",
            when (offlineAction) {
                OfflineControl.Remove -> "Удалить из скачанных"
                OfflineControl.Cancel -> "Отменить скачивание"
                else -> "Сохранить офлайн"
            }, Place.Single) {
            if (offlineAction == OfflineControl.Remove || offlineAction == OfflineControl.Cancel)
                app.downloads.remove(listOf(track.id))
            else if (offlineAction == OfflineControl.Save) app.downloads.enqueue(listOf(track))
        }
    }
    Group {
        Item("playlist_add", "Добавить в плейлист", Place.First, more = true) { onPage("playlists") }
        Item("music_note", "Перейти к треку", Place.Middle, enabled = hasAlbum) { close { actions.openPage("album:${track.albumId}#${track.id}") } }
        Item("album", "Перейти к альбому", Place.Middle, enabled = hasAlbum) { close { actions.openPage("album:${track.albumId}") } }
        val artists = track.artistRefs
        Item("person", "Перейти к исполнителю", Place.Last, enabled = artists.isNotEmpty(), more = artists.size > 1) {
            if (artists.size == 1) close { actions.openPage("artist:${artists[0].id}") } else onPage("artists")
        }
    }
}

@Composable
private fun ColumnScope.Playlists(
    app: App, busy: Boolean, error: String, onBack: () -> Unit, onNew: () -> Unit,
    onChoose: (Playlist) -> Unit,
) {
    val all by app.library.playlists.collectAsStateWithLifecycle()
    val loading by app.library.playlistsLoading.collectAsStateWithLifecycle()
    val loadError by app.library.playlistsError.collectAsStateWithLifecycle()
    val own = app.library.ownPlaylists(all)
    val colors = MaterialTheme.colorScheme
    Back("Добавить в плейлист", onBack, enabled = !busy)
    Text("Выберите подборку или создайте новую для этого трека.",
        style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant, modifier = Modifier.padding(horizontal = 4.dp))
    Group { Item("playlist_add", "Новый плейлист", Place.Single, more = true, chosen = true,
        note = "Создать новую подборку", enabled = !busy, onClick = onNew) }
    Text("Ваши плейлисты", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold,
        modifier = Modifier.padding(start = 4.dp, top = 4.dp))
    if (busy) PlaylistStatus("Добавляем трек…", busy = true)
    if (error.isNotEmpty()) PlaylistStatus(error, failed = true)
    if (loading) PlaylistStatus(if (own.isEmpty()) "Загружаем плейлисты…" else "Обновляем список…", busy = true)
    else if (loadError.isNotEmpty()) PlaylistStatus(loadError, failed = true, retry = if (!busy) app.library::refreshPlaylists else null)
    else if (own.isEmpty()) PlaylistStatus("У вас пока нет своих плейлистов. Создайте первый.")
    if (own.isNotEmpty()) Group {
        own.forEachIndexed { index, playlist ->
            Item("queue_music", playlist.title, at(index, own.size), note = tracksCount(playlist.trackCount), enabled = !busy,
                leading = { RoundedArtwork(playlist.cover(200), Modifier.size(44.dp), corner = 12.dp, placeholder = "queue_music") },
                trailingIcon = "add") { onChoose(playlist) }
        }
    }
}

@Composable
private fun ColumnScope.NewPlaylist(busy: Boolean, error: String, onBack: () -> Unit, onCreate: (String) -> Unit) {
    var title by rememberSaveable { mutableStateOf("") }
    val colors = MaterialTheme.colorScheme
    val focus = LocalFocusManager.current
    fun submit() {
        val name = validPlaylistName(title) ?: return
        if (!busy) { focus.clearFocus(); onCreate(name) }
    }
    Back("Новый плейлист", onBack, enabled = !busy)
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(colors.surfaceContainerHigh)
        .padding(14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        PlaylistBadge("playlist_add")
        Text("Придумайте название. Трек автоматически добавится в новый плейлист.", Modifier.weight(1f),
            style = MaterialTheme.typography.bodyMedium, color = colors.onSurfaceVariant)
    }
    PlaylistNameField(title, { title = it }, !busy, ::submit)
    if (error.isNotEmpty()) PlaylistStatus(error, failed = true)
    Button(onClick = ::submit, enabled = !busy && validPlaylistName(title) != null, modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp)) {
        if (busy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
        else Text("Создать и добавить трек", style = MaterialTheme.typography.labelLarge)
    }
    TextButton(onClick = onBack, enabled = !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Отмена") }
}

/** Заголовок страницы-подменю со стрелкой назад. */
@Composable
private fun Back(title: String, onBack: () -> Unit, enabled: Boolean = true) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack, enabled = enabled, modifier = Modifier.semantics { contentDescription = "Назад" }) { Symbol("arrow_back") }
        Text(title, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Medium)
    }
}

@Composable
private fun Group(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp), content = content)
}

/** Место пункта в группе: от него зависит, какие углы скруглены сильно. */
private enum class Place { Single, First, Middle, Last }

private fun at(index: Int, count: Int) = when {
    count == 1 -> Place.Single
    index == 0 -> Place.First
    index == count - 1 -> Place.Last
    else -> Place.Middle
}

/**
 * Пункт меню. [chosen] — включённое состояние (закреплено, повтор): тональная подложка и залитый значок.
 * [more] — пункт ведёт на следующую страницу листа. Нажатый пункт скругляет все углы.
 */
@Composable
private fun Item(
    icon: String,
    text: String,
    place: Place,
    enabled: Boolean = true,
    chosen: Boolean = false,
    more: Boolean = false,
    note: String = "",
    leading: (@Composable () -> Unit)? = null,
    trailingIcon: String? = null,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val bounce = spring<Dp>(dampingRatio = 0.6f, stiffness = 700f)
    val outer = if (pressed) 28.dp else 20.dp
    val inner = if (pressed) 28.dp else 6.dp
    val top by animateDpAsState(if (place == Place.Single || place == Place.First) outer else inner, bounce, label = "top")
    val bottom by animateDpAsState(if (place == Place.Single || place == Place.Last) outer else inner, bounce, label = "bottom")
    val container by animateColorAsState(if (chosen) colors.secondaryContainer else colors.surfaceContainerHighest, tween(Motion.EffectsDefault), label = "container")
    val content = if (chosen) colors.onSecondaryContainer else colors.onSurface
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clip(RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom))
            .background(container)
            .clickable(interaction, LocalIndication.current, enabled = enabled, onClick = onClick)
            .alpha(if (enabled) 1f else 0.38f)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides content) {
            if (leading != null) leading()
            else Symbol(icon, filled = chosen, tint = if (chosen) colors.onSecondaryContainer else colors.onSurfaceVariant)
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (note.isNotEmpty()) {
                    Text(note, style = MaterialTheme.typography.bodySmall, color = if (chosen) content.copy(alpha = 0.8f) else colors.onSurfaceVariant, maxLines = 1)
                }
            }
            if (trailingIcon != null) Symbol(trailingIcon, size = 22.dp, tint = colors.onSurfaceVariant)
            else if (more) Box(Modifier.rotate(-90f)) { Symbol("keyboard_arrow_down", size = 20.dp, tint = colors.onSurfaceVariant) }
        }
    }
}
