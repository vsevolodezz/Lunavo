package app.lunavo.android.ui

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.os.PersistableBundle
import androidx.compose.ui.platform.LocalContext
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import app.lunavo.android.App
import app.lunavo.android.api.*
import app.lunavo.android.data.*
import app.lunavo.android.playback.*
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel

@Composable
internal fun DiscoveryTracks(app: App, player: PlayerState, page: String, padding: PaddingValues, back: () -> Unit) {
    val auth by app.session.state.collectAsStateWithLifecycle()
    val uid = (auth as? AuthState.SignedIn)?.account?.uid ?: return
    val epoch = app.api.authEpoch
    val history = page == "history"
    val result = remember(page, uid, epoch) { TrackList().apply { loading.value = true } }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var retry by remember(page) { mutableIntStateOf(0) }
    val current = { app.api.active(epoch) && app.session.account?.uid == uid }
    LaunchedEffect(result, lifecycle, retry) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            val wake = Channel<Unit>(Channel.CONFLATED)
            if (!history) wake.trySend(Unit)
            if (history) {
                launch { while (isActive) { delay(30_000); wake.trySend(Unit) } }
                launch { app.historyRevision.collect { wake.trySend(Unit) } }
            }
            for (event in wake) {
                if (!current()) break
                result.loading.value = result.tracks.value.isEmpty()
                try {
                    val tracks = if (history) app.api.cloudHistory(uid, epoch) else app.api.similarTracks(page.substringAfter(':'))
                    if (!current()) break
                    result.tracks.value = tracks; result.error.value = ""
                } catch (cancel: CancellationException) { throw cancel }
                catch (_: Exception) {
                    if (current()) {
                        result.error.value = if (history && result.tracks.value.isNotEmpty())
                            "Не удалось обновить историю. Показаны последние полученные данные."
                        else "Проверьте подключение к интернету."
                    }
                }
                finally { result.loading.value = false }
                if (!history) break
            }
        }
    }
    TrackListScreen(title = if (history) "История" else "Похожие треки", list = result,
        emptyTitle = if (history) "Пока нет прослушанных треков" else "Похожие треки не найдены",
        context = PlayContext.Search, player = app.player, playerState = player, contentPadding = padding,
        onRetry = { retry++ }, onBack = back, downloads = app.downloads, automaticRefresh = history)
}

@Composable
internal fun DiscoveryArtists(app: App, page: String, padding: PaddingValues, push: (String) -> Unit, back: () -> Unit) {
    val auth by app.session.state.collectAsStateWithLifecycle()
    val uid = (auth as? AuthState.SignedIn)?.account?.uid ?: return
    val epoch = app.api.authEpoch
    val similar = page.startsWith("similar-artists:")
    val single = page.startsWith("exclude-artist:")
    val id = page.substringAfter(':', "")
    key(page, uid, epoch) {
        val scope = rememberCoroutineScope()
        var artists by remember { mutableStateOf(emptyList<Artist>()) }
        var loading by remember { mutableStateOf(true) }
        var busy by remember { mutableStateOf(false) }
        var error by remember { mutableStateOf("") }
        var name by remember { mutableStateOf("") }
        var loaded by remember { mutableStateOf(false) }
        var retry by remember { mutableIntStateOf(0) }
        var choice by remember { mutableStateOf<Pair<Artist, Boolean>?>(null) }
        val current = { app.api.active(epoch) && app.session.account?.uid == uid }
        LaunchedEffect(retry) {
            loading = true; error = ""; loaded = false
            try {
                val values = if (similar) app.api.similarArtists(id) else app.api.excludedArtists(uid, epoch)
                if (current()) {
                    artists = values
                    if (single) {
                        name = values.firstOrNull { it.id == id }?.name ?: app.api.artistName(id)
                    }
                    loaded = current()
                }
            } catch (cancel: CancellationException) { throw cancel }
            catch (_: Exception) { if (current()) error = "Не удалось загрузить список." }
            finally { loading = false }
        }
        val title = if (similar) "Похожие исполнители" else if (single) "Рекомендации исполнителя" else "Исключённые исполнители"
        Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
            PageTitle(title, onBack = back, maxLines = 2)
            LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = padding.calculateBottomPadding() + 16.dp)) {
                if (loading) item { PlaylistStatus("Загрузка…", busy = true) }
                if (error.isNotBlank()) item { PlaylistStatus(error, failed = true, retry = if (busy) null else ({ retry++ })) }
                if (loaded && single) item {
                    Text(name, style = MaterialTheme.typography.titleLarge)
                    val exclude = artists.none { it.id == id }
                    TextButton(onClick = { choice = Artist(id, name, "") to exclude }, enabled = !busy) {
                        Text(if (exclude) "Не рекомендовать исполнителя" else "Снова рекомендовать")
                    }
                    TextButton(onClick = { push("excluded-artists") }) { Text("Все исключённые исполнители") }
                }
                if (loaded && !single && artists.isEmpty()) item { Text(if (similar) "Похожие исполнители не найдены" else "Нет исключённых исполнителей") }
                if (!single && loaded) items(artists, key = { it.id }) { artist ->
                    Card(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
                        Column(Modifier.fillMaxWidth().padding(horizontal = 8.dp, vertical = 4.dp)) {
                            TextButton(onClick = { push("artist:" + artist.id) }, modifier = Modifier.fillMaxWidth()) {
                                Row(Modifier.fillMaxWidth(), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                                    RoundedArtwork(artist.cover(200), Modifier.size(44.dp), corner = 22.dp, placeholder = "person")
                                    Spacer(Modifier.width(10.dp))
                                    Text(artist.name, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                                }
                            }
                            if (!similar) TextButton(onClick = { choice = artist to false }, enabled = !busy, modifier = Modifier.fillMaxWidth()) { Text("Вернуть в рекомендации") }
                        }
                    }
                }
            }
        }
        choice?.let { (artist, exclude) ->
            LunavoDialog(if (exclude) "Не рекомендовать исполнителя?" else "Вернуть рекомендации?",
                if (exclude) "Не рекомендовать" else "Вернуть", onDismiss = { choice = null },
                destructive = exclude, busy = busy, onConfirm = {
                    if (!busy) {
                        busy = true
                    scope.launch {
                        try {
                            app.api.excludeArtist(uid, epoch, artist.id, exclude)
                            if (current()) { retry++; choice = null }
                        } catch (cancel: CancellationException) { throw cancel }
                        catch (_: Exception) { if (current()) { choice = null; loaded = false; error = "Не удалось подтвердить изменение. Проверьте список." } }
                        finally { busy = false }
                    }
                    }
                }) {
                Text(if (exclude) "Яндекс Музыка перестанет рекомендовать треки исполнителя «${artist.name}» и снимет отметку «Нравится», если она есть."
                    else "Яндекс Музыка снова сможет рекомендовать треки исполнителя «${artist.name}».")
            }
        }
    }
}

/** Opening/checking reads metadata only. The play action revalidates the room independently. */
@Composable
internal fun RoomAccess(app: App, padding: PaddingValues, back: () -> Unit) {
    val auth by app.session.state.collectAsStateWithLifecycle()
    val uid = (auth as? AuthState.SignedIn)?.account?.uid ?: return
    val epoch = app.api.authEpoch
    key(uid, epoch) {
        val scope = rememberCoroutineScope()
        val context = LocalContext.current
        val lifecycle = LocalLifecycleOwner.current.lifecycle
        val current = { app.api.active(epoch) && app.session.account?.uid == uid }
        var confirmCreate by remember { mutableStateOf(false) }
        var creating by remember { mutableStateOf(false) }
        var invite by remember { mutableStateOf<RoomInvite?>(null) } // creation receipt, current screen/account only
        var listedInvite by remember { mutableStateOf(false) }
        var inviteNotice by remember { mutableStateOf("") }
        fun copyInvite(value: RoomInvite) {
            when (value.copy(current(), lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) { url ->
                val clip = ClipData.newPlainText("Приглашение в совместную волну", url)
                clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
                checkNotNull(context.getSystemService(ClipboardManager::class.java)).setPrimaryClip(clip)
            }) {
                RoomInvite.Copy.COPIED -> inviteNotice = "Ссылка-приглашение скопирована"
                RoomInvite.Copy.RETRY -> inviteNotice = "Не удалось скопировать ссылку. Попробуйте ещё раз."
                RoomInvite.Copy.STALE -> Unit
            }
        }
        var rooms by remember { mutableStateOf(emptyList<RoomInfo>()) }
        var error by remember { mutableStateOf("") }
        var busy by remember { mutableStateOf(true) }
        var messages by remember { mutableStateOf(emptyMap<String, String>()) }
        val starting by app.wave.loading.collectAsStateWithLifecycle()
        var attempt by remember { mutableIntStateOf(0) }
        LaunchedEffect(attempt) {
            busy = true; error = ""
            try {
                val result = app.api.rooms(uid, epoch)
                if (current()) {
                    rooms = result
                    invite?.let { receipt ->
                        val listed = result.firstOrNull { it.id == receipt.roomId }
                        if ((listed != null && !listed.receiptAllowed) || (listed == null && listedInvite)) {
                            invite = null; listedInvite = false; inviteNotice = ""
                        } else if (listed != null) listedInvite = true
                    }
                }
            }
            catch (e: CancellationException) { throw e }
            catch (_: Exception) { error = "Не удалось загрузить комнаты." }
            finally { busy = false }
        }
        val (drafts, otherRooms) = remember(rooms) { rooms.partition { it.draft } }
        val pending = drafts.isNotEmpty() || invite != null
        LaunchedEffect(lifecycle, pending) {
            if (pending) lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
                while (isActive) {
                    delay(30_000)
                    if (current() && !busy && !creating && !starting) attempt++
                }
            }
        }
        @Composable fun PendingInvite(link: RoomInvite?) {
            Column(Modifier.fillMaxWidth().padding(vertical = 6.dp)) {
                Text(if (link != null) "Ожидает принятия" else "Приглашение в волну", style = MaterialTheme.typography.bodyMedium)
                if (link != null) TextButton(onClick = { copyInvite(link) }, enabled = !creating && current()) { Text("Скопировать ссылку") }
            }
        }
        Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
            PageTitle("Совместная волна", onBack = back, maxLines = 2)
            LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = padding.calculateBottomPadding() + 16.dp)) {
                item {
                    FilledTonalButton(enabled = !busy && !creating && !starting, modifier = Modifier.fillMaxWidth(),
                        onClick = { if (current()) confirmCreate = true }) { Text("Создать волну") }
                }
                if (inviteNotice.isNotBlank()) item { Text(inviteNotice, style = MaterialTheme.typography.bodyMedium) }
                invite?.takeIf { receipt -> drafts.none { it.id == receipt.roomId } }?.let { receipt ->
                    item { PendingInvite(receipt) }
                }
                items(drafts, key = { "invite:${it.id}" }) { row ->
                    PendingInvite(row.ownDraftInvite ?: invite?.takeIf { row.receiptAllowed && it.roomId == row.id })
                }
                if (error.isNotBlank()) item { PlaylistStatus(error, failed = true, retry = { attempt++ }) }
                if (busy && rooms.isEmpty() && !pending) item { PlaylistStatus("Загрузка…", busy = true) }
                if (!busy && rooms.isEmpty() && !pending && error.isBlank()) item { Text("Нет доступных комнат") }
                if (starting) item { PlaylistStatus("Запускаем волну…", busy = true) }
                items(otherRooms, key = { "room:${it.id}" }) { row ->
                    Card(Modifier.fillMaxWidth().padding(vertical = 5.dp)) {
                        Column(Modifier.fillMaxWidth().padding(12.dp)) {
                            Text(row.name, style = MaterialTheme.typography.titleLarge)
                            messages[row.id]?.takeIf { it.isNotBlank() }?.let {
                                Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            TextButton(enabled = !busy && !creating && !starting, modifier = Modifier.fillMaxWidth(), onClick = {
                                busy = true
                                messages = messages - row.id
                                scope.launch {
                                    try {
                                        val detail = app.api.room(uid, epoch, row.id)
                                        rooms = rooms.map { if (it.id == row.id) detail else it }
                                        messages = messages + (row.id to if (detail.seeds != null) "Доступ подтверждён" else "Комната пока недоступна")
                                    } catch (e: CancellationException) { throw e }
                                    catch (_: Exception) {
                                        rooms = rooms.map { if (it.id == row.id) it.copy(seeds = null) else it }
                                        messages = messages + (row.id to "Не удалось подтвердить доступ.")
                                    } finally { busy = false }
                                }
                            }) { Text("Проверить доступ") }
                            if (row.seeds != null) FilledTonalButton(enabled = !busy && !creating && !starting, modifier = Modifier.fillMaxWidth(), onClick = {
                                busy = true
                                messages = messages + (row.id to "Запуск совместной волны")
                                scope.launch {
                                    try { app.wave.playRoom(row.id); messages = messages - row.id }
                                    catch (e: CancellationException) { throw e }
                                    catch (_: Exception) {
                                        rooms = rooms.map { if (it.id == row.id) it.copy(seeds = null) else it }
                                        messages = messages + (row.id to "Не удалось открыть комнату.")
                                    } finally { busy = false }
                                }
                            }) { Text("Слушать") }
                        }
                    }
                }
            }
        }
        if (confirmCreate) LunavoDialog("Создать совместную волну", "Создать", busy = creating,
            onDismiss = { confirmCreate = false }, onConfirm = {
                if (confirmCreate && !creating && !busy && !starting && current()) {
                    creating = true; inviteNotice = ""
                    scope.launch {
                        try {
                            val value = app.api.createRoomInvite(uid, epoch)
                            ensureActive()
                            if (current()) { invite = value; listedInvite = false; copyInvite(value); attempt++ }
                        } catch (e: CancellationException) { throw e }
                        catch (e: Exception) {
                            if (current()) {
                                inviteNotice = if (e is ApiException && e.code == "ROOM_LIMIT_EXCEEDED")
                                    "Достигнут лимит совместных волн."
                                    else "Не удалось подтвердить создание приглашения. Проверьте список волн."
                                attempt++ // refresh by GET: the failed POST may have committed; never replay it
                            }
                        } finally { creating = false; confirmCreate = false }
                    }
                }
            }) { Text("Ссылка-приглашение скопируется автоматически. Отправьте её другу: волна появится у вас обоих, когда он примет приглашение.") }
    }
}
