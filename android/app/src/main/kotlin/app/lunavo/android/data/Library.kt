package app.lunavo.android.data

import android.util.Log
import app.lunavo.android.api.matchesOrdinary
import app.lunavo.android.api.ApiException
import app.lunavo.android.api.LikedCollection
import app.lunavo.android.api.Playlist
import app.lunavo.android.api.Track
import app.lunavo.android.api.YandexApi
import app.lunavo.android.api.toPlaylist
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** Список треков, который заполняется асинхронно. */
class TrackList {
    val tracks = MutableStateFlow<List<Track>>(emptyList())
    val missing = MutableStateFlow(0 to 0) // unresolved / explicitly unavailable without a title
    val loading = MutableStateFlow(false)
    val error = MutableStateFlow("")
}

@Serializable
private class LibrarySnapshot(
    val ordinaryPlaylistsVerified: Boolean = false,
    val liked: List<Track> = emptyList(), // older snapshots
    val likedCollection: LikedCollection? = null,
    val playlists: List<Playlist> = emptyList(),
    val playlistTracks: Map<String, List<Track>> = emptyMap(),
)

/**
 * Библиотека пользователя: «Мне нравится», плейлисты и их треки. Копия лежит на диске ([dir]):
 * с неё списки показываются сразу при запуске и остаются доступны без сети.
 */
class Library(
    private val scope: CoroutineScope,
    private val api: YandexApi,
    private val session: Session,
    private val dir: File,
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val disk = Dispatchers.IO.limitedParallelism(1)
    private var accountScope = CoroutineScope(scope.coroutineContext + SupervisorJob(scope.coroutineContext[Job]))
    private var owner: String? = null
    private var accountEpoch = 0L
    private var playlistsRequest = 0L
    private var likesGate = Mutex()
    private var playlistsGate = Mutex()
    private var committedLiked = LikedCollection()
    private var refreshFailed = false

    /** «Мне нравится» — такой же список, как у плейлистов. */
    val likedList = TrackList()
    private val _liked get() = likedList.tracks
    val liked = _liked.asStateFlow()

    /** Exact membership including album-qualified and unresolved track references. */
    private val _likedIds = MutableStateFlow<Set<String>>(emptySet())
    val likedIds = _likedIds.asStateFlow()

    /** Сбой, не привязанный к одному списку (плейлисты, лайк) — показывает экран коллекции. */
    val notice = MutableStateFlow("")

    private val _loading get() = likedList.loading
    private val _error get() = likedList.error

    private val _playlists = MutableStateFlow<List<Playlist>>(emptyList())
    val playlists = _playlists.asStateFlow()
    private val _playlistsLoading = MutableStateFlow(false)
    val playlistsLoading = _playlistsLoading.asStateFlow()
    private val _playlistsError = MutableStateFlow("")
    val playlistsError = _playlistsError.asStateFlow()
    private val deletedPlaylists = HashSet<String>()
    private val deletingPlaylists = HashSet<String>()
    private val creatingNames = HashSet<String>()
    private val addingTracks = HashSet<Pair<String, String>>()

    /** Короткие сообщения о сделанном («Добавлено в …», «Волна закреплена») — их показывает главный экран. */
    val messages = MutableSharedFlow<String>(extraBufferCapacity = 4)

    /** Сиды закреплённых волн ('track:123'). */
    private val _pins = MutableStateFlow<Set<String>>(emptySet())
    val pins = _pins.asStateFlow()

    /** Подсказка волне: (like | unlike | dislike, трек). */
    var onFeedback: ((String, Track) -> Unit)? = null

    private val playlistTracks = HashMap<String, TrackList>()
    private val loadedPlaylists = HashSet<String>() // обновлены с сервера в этом запуске
    private var job: Job? = null
    private var playlistsJob: Job? = null

    init {
        scope.launch {
            session.state.map { (it as? AuthState.SignedIn)?.account?.uid }.distinctUntilChanged().collectLatest { uid ->
                clear()
                owner = uid
                if (uid != null) {
                    restore(uid)
                    refresh()
                }
            }
        }
    }

    fun refresh() {
        val uid = owner?.takeIf { it == session.account?.uid } ?: return
        refreshFailed = false
        notice.value = ""
        refreshPlaylists()
        accountScope.launch {
            try { _pins.value = api.wavePins() }
            catch (e: IOException) { Log.w(TAG, "закреплённое не загрузилось: ${e.message}") }
        }
        val epoch = accountEpoch
        val apiEpoch = api.authEpoch
        job?.cancel()
        job = accountScope.launch {
            likesGate.withLock {
                _loading.value = true
                _error.value = ""
                try {
                    if (!accountCurrent(uid, epoch)) return@withLock
                    val result = api.likedCollection(uid, apiEpoch)
                    if (!accountCurrent(uid, epoch)) return@withLock
                    commitLikes(result)
                    save(uid)
                } catch (e: IOException) {
                    if (!accountCurrent(uid, epoch)) return@withLock
                    if (_liked.value.isEmpty()) _error.value = "Не удалось загрузить библиотеку: ${e.message}"
                    offline(e, "«Мне нравится»")
                } finally { if (accountCurrent(uid, epoch)) _loading.value = false }
            }
        }
    }

    private fun accountCurrent(uid: String, epoch: Long) =
        playlistAccountCurrent(owner, session.account?.uid, uid, accountEpoch, epoch)

    fun refreshPlaylists() {
        val uid = owner?.takeIf { it == session.account?.uid } ?: return
        val epoch = accountEpoch
        val generation = ++playlistsRequest
        playlistsJob?.cancel()
        _playlistsLoading.value = true
        _playlistsError.value = ""
        playlistsJob = accountScope.launch {
            playlistsGate.withLock {
                try {
                    if (!accountCurrent(uid, epoch)) return@withLock
                    val rows = api.playlists(uid)
                    if (accountCurrent(uid, epoch) && generation == playlistsRequest) {
                        _playlists.value = rows.filterNot { it.id in deletedPlaylists }
                        save(uid)
                    }
                } catch (e: Exception) {
                    if (e is CancellationException) throw e
                    if (accountCurrent(uid, epoch) && generation == playlistsRequest) {
                        refreshFailed = true
                        _playlistsError.value = if (e is IOException && e !is ApiException)
                            "Нет сети — показана сохранённая копия плейлистов" else "Не удалось загрузить плейлисты"
                    }
                } finally {
                    if (accountCurrent(uid, epoch) && generation == playlistsRequest) _playlistsLoading.value = false
                }
            }
        }
    }

    /** Сеть вернулась: если прошлое обновление не удалось, повторить. */
    fun retryIfFailed() {
        if (refreshFailed) refresh()
    }

    private fun offline(e: IOException, what: String) {
        refreshFailed = true
        notice.value = if (e is ApiException) "Не удалось обновить $what: ${e.message}" else "Нет сети — показана сохранённая копия"
    }

    private suspend fun restore(uid: String) {
        val snapshot = withContext(disk) {
            runCatching { json.decodeFromString(LibrarySnapshot.serializer(), readSnapshot(File(dir, "library-$uid.json"))) }.getOrNull()
        } ?: return
        if (session.account?.uid != uid) return
        commitLikes(snapshot.likedCollection ?: LikedCollection.fromLegacy(snapshot.liked))
        if (!snapshot.ordinaryPlaylistsVerified) return // legacy cache lacked collaboration metadata
        _playlists.value = snapshot.playlists
        for ((id, tracks) in snapshot.playlistTracks) playlistTracks.getOrPut(id) { TrackList() }.tracks.value = tracks
    }

    private fun save(uid: String) {
        if (uid != owner || uid != session.account?.uid) return
        val snapshot = LibrarySnapshot(
            ordinaryPlaylistsVerified = true,
            likedCollection = committedLiked,
            playlists = _playlists.value,
            playlistTracks = playlistTracks.filterKeys { id -> _playlists.value.any { it.id == id } }.mapValues { it.value.tracks.value }.filterValues { it.isNotEmpty() },
        )
        scope.launch(disk) {
            val file = File(dir, "library-$uid.json")
            try { writeSnapshot(file, json.encodeToString(LibrarySnapshot.serializer(), snapshot)) }
            catch (e: IOException) { Log.w(TAG, "Не удалось сохранить копию библиотеки", e) }
        }
    }

    /** Треки плейлиста: загружаются при первом обращении, [reload] — заново. */
    fun tracksOf(playlist: Playlist, reload: Boolean = false): TrackList {
        val uid = owner?.takeIf { it == session.account?.uid } ?: return TrackList()
        if (playlist.id in deletedPlaylists) return TrackList()
        val epoch = accountEpoch
        val known = playlistTracks[playlist.id]
        if (known != null && loadedPlaylists.contains(playlist.id) && !reload) return known
        val list = known ?: TrackList().also { playlistTracks[playlist.id] = it }
        loadedPlaylists += playlist.id
        list.loading.value = true
        list.error.value = ""
        accountScope.launch {
            playlistsGate.withLock {
                try {
                    if (!accountCurrent(uid, epoch) || playlist.id in deletedPlaylists) return@withLock
                    val tracks = api.playlistTracks(playlist.uid, playlist.kind).distinctBy { it.id }
                    if (accountCurrent(uid, epoch) && playlist.id !in deletedPlaylists) {
                        list.tracks.value = tracks
                        save(uid)
                    }
                } catch (e: IOException) {
                    if (accountCurrent(uid, epoch)) {
                        loadedPlaylists -= playlist.id
                        if (list.tracks.value.isEmpty()) list.error.value = "Не удалось загрузить плейлист: ${e.message}"
                    }
                } finally {
                    list.loading.value = false
                }
            }
        }
        return list
    }

    /** Лайк/снятие лайка. Интерфейс меняется сразу, при ошибке API — откат. */
    fun toggleLike(track: Track) {
        val uid = session.account?.uid ?: return
        val epoch = accountEpoch
        val apiEpoch = api.authEpoch
        fun current() = accountCurrent(uid, epoch) && api.active(apiEpoch)
        accountScope.launch {
            likesGate.withLock {
                if (!current()) return@withLock
                val key = committedLiked.keyFor(track)
                val before = committedLiked
                val liked = key !in _likedIds.value
                val updated = before.changed(key, track, liked)
                showLikes(updated)
                try {
                    api.setLiked(uid, key, liked, apiEpoch)
                    if (!current()) return@withLock
                    commitLikes(updated)
                    save(uid)
                    onFeedback?.invoke(if (liked) "like" else "unlike", track)
                } catch (e: IOException) {
                    if (!current()) return@withLock
                    showLikes(before)
                    notice.value = "Не удалось ${if (liked) "поставить" else "снять"} лайк: ${e.message}"
                }
            }
        }
    }

    /** Не даём позднему ответу дизлайка перезаписать более новый лайк. */
    fun dislike(track: Track) {
        val uid = session.account?.uid ?: return
        val epoch = accountEpoch
        val apiEpoch = api.authEpoch
        fun current() = accountCurrent(uid, epoch) && api.active(apiEpoch)
        accountScope.launch {
            likesGate.withLock {
                if (!current()) return@withLock
                try {
                    val key = committedLiked.keyFor(track)
                    api.setDisliked(uid, track.fullId, apiEpoch)
                    if (!current()) return@withLock
                    commitLikes(committedLiked.changed(key, track, false))
                    save(uid)
                    onFeedback?.invoke("dislike", track)
                } catch (e: IOException) {
                    if (!current()) return@withLock
                    notice.value = "Не удалось отметить «Не рекомендовать»: ${e.message}"
                }
            }
        }
    }

    // --- меню трека: плейлисты и закрепление волны ---------------------------------

    /** Свои пользовательские плейлисты: только в них можно добавлять треки. */
    fun ownPlaylists(all: List<Playlist>): List<Playlist> =
        all.filter { editablePlaylist(session.account?.uid, it) }

    private fun canChange(playlist: Playlist, uid: String, epoch: Long): Boolean =
        playlistMutationAllowed(owner, session.account?.uid, uid, accountEpoch, epoch, _playlists.value, deletedPlaylists, playlist)

    fun canDeletePlaylist(playlist: Playlist): Boolean =
        canChange(playlist, playlist.uid, accountEpoch) && playlist.id !in deletingPlaylists

    fun wasPlaylistDeleted(id: String): Boolean = id in deletedPlaylists

    private fun playlistResult(text: String, success: Boolean, done: (String?) -> Unit) {
        messages.tryEmit(text)
        done(if (success) null else text)
    }

    /** Keep errors in the dialog while allowing the existing snackbar to report background outcomes. */
    fun addToPlaylist(track: Track, playlist: Playlist, done: (String?) -> Unit = {}) {
        val uid = playlist.uid
        val epoch = accountEpoch
        if (!canChange(playlist, uid, epoch)) { done("Плейлист больше недоступен"); return }
        val operation = playlist.id to track.id
        if (!addingTracks.add(operation)) { done("Этот трек уже добавляется"); return }
        accountScope.launch {
            try {
                playlistsGate.withLock {
                    if (!accountCurrent(uid, epoch)) return@withLock
                    if (!canChange(playlist, uid, epoch)) { done("Плейлист больше недоступен"); return@withLock }
                    try {
                        insert(playlist, track, revision = null, epoch = epoch)
                        if (accountCurrent(uid, epoch)) playlistResult("Добавлено в «${playlist.title}»", true, done)
                    } catch (e: Exception) {
                        if (e is CancellationException) throw e
                        if (accountCurrent(uid, epoch)) playlistResult("Не удалось добавить трек: ${e.message.orEmpty()}", false, done)
                    }
                }
            } finally {
                if (accountCurrent(uid, epoch)) addingTracks.remove(operation)
            }
        }
    }

    /** Create and optionally insert the track. A partial success must never recreate the playlist. */
    fun createPlaylist(title: String, track: Track?, done: (String?) -> Unit = {}) {
        val uid = session.account?.uid ?: run { done("Войдите в аккаунт"); return }
        val name = validPlaylistName(title) ?: run { done("Укажите допустимое название"); return }
        val epoch = accountEpoch
        if (!accountCurrent(uid, epoch)) { done("Аккаунт ещё загружается"); return }
        if (!creatingNames.add(name)) { done("Этот плейлист уже создаётся"); return }
        accountScope.launch {
            try {
                playlistsGate.withLock {
                    if (!accountCurrent(uid, epoch)) return@withLock
                    val created = try {
                        api.playlistCreate(uid, name)
                    } catch (e: Exception) {
                        if (e is CancellationException) throw e
                        if (accountCurrent(uid, epoch)) playlistResult("Не удалось создать плейлист: ${e.message.orEmpty()}", false, done)
                        return@withLock
                    }
                    if (!accountCurrent(uid, epoch)) return@withLock
                    val playlist = created.toPlaylist()
                    if (!created.matchesOrdinary(uid,created.kind) || !editablePlaylist(uid, playlist)) {
                        // A malformed success response is ambiguous: refresh, don't offer duplicate creation.
                        refreshPlaylists()
                        playlistResult("Сервер не подтвердил создание. Проверьте обновлённый список.", true, done)
                        return@withLock
                    }
                    deletedPlaylists.remove(playlist.id)
                    _playlists.update { listOf(playlist) + it.filterNot { old -> old.id == playlist.id } }
                    var text = "Плейлист «${playlist.title.ifEmpty { name }}» создан"
                    if (track != null) {
                        text += try {
                            insert(playlist, track, created.revision, epoch)
                            " и трек добавлен"
                        } catch (e: Exception) {
                            if (e is CancellationException) throw e
                            ", но трек не добавлен: ${e.message.orEmpty()}"
                        }
                    }
                    if (accountCurrent(uid, epoch)) {
                        save(uid)
                        playlistResult(text, true, done)
                    }
                }
            } finally {
                if (accountCurrent(uid, epoch)) creatingNames.remove(name)
            }
        }
    }

    /** Delete only the confirmed current account's live playlist, never its tracks or likes. */
    fun deletePlaylist(playlist: Playlist, done: (String?) -> Unit = {}) {
        val uid = playlist.uid
        val epoch = accountEpoch
        if (!canDeletePlaylist(playlist) || !deletingPlaylists.add(playlist.id)) {
            done("Плейлист больше недоступен"); return
        }
        accountScope.launch {
            playlistsGate.withLock {
                if (!accountCurrent(uid, epoch)) return@withLock
                try {
                    if (!canChange(playlist, uid, epoch)) { done("Плейлист больше недоступен"); return@withLock }
                    api.playlistDelete(uid, playlist.kind)
                    if (!accountCurrent(uid, epoch)) return@withLock
                    deletedPlaylists += playlist.id
                    _playlists.update { list -> list.filterNot { it.id == playlist.id } }
                    playlistTracks.remove(playlist.id)?.let { it.tracks.value = emptyList(); it.loading.value = false; it.error.value = "" }
                    loadedPlaylists -= playlist.id
                    save(uid)
                    playlistResult("Плейлист «${playlist.title}» удалён", true, done)
                } catch (e: Exception) {
                    if (e is CancellationException) throw e
                    if (accountCurrent(uid, epoch)) playlistResult("Не удалось удалить плейлист: ${e.message.orEmpty()}", false, done)
                } finally {
                    if (accountCurrent(uid, epoch)) deletingPlaylists.remove(playlist.id)
                }
            }
        }
    }

    /** Вставка в начало; если ревизия устарела — перечитать её и повторить один раз. */
    private suspend fun insert(playlist: Playlist, track: Track, revision: Int?, epoch: Long) {
        fun checkAccount() {
            if (!accountCurrent(playlist.uid, epoch)) throw CancellationException("Account changed")
        }
        checkAccount()
        var current = revision ?: api.playlistRevision(playlist.uid, playlist.kind)
        checkAccount()
        val changed = try {
            api.playlistInsert(playlist.uid, playlist.kind, current, track)
        } catch (e: ApiException) {
            if (!e.staleRevision) throw e
            checkAccount()
            current = api.playlistRevision(playlist.uid, playlist.kind)
            checkAccount()
            api.playlistInsert(playlist.uid, playlist.kind, current, track)
        }
        checkAccount()
        _playlists.update { list ->
            list.map { if (it.id == playlist.id) it.copy(trackCount = changed.trackCount.takeIf { n -> n > 0 } ?: (it.trackCount + 1)) else it }
        }
        // если плейлист уже открыт — трек появляется в нём сразу
        playlistTracks[playlist.id]?.tracks?.update { tracks -> listOf(track) + tracks.filterNot { it.id == track.id } }
        save(playlist.uid)
    }

    /** Закрепить или открепить волну по сиду. Состояние меняется сразу, при ошибке — откат. */
    fun toggleWavePin(seed: String) {
        val pin = seed !in _pins.value
        _pins.update { if (pin) it + seed else it - seed }
        accountScope.launch {
            try {
                api.setWavePinned(seed, pin)
                messages.tryEmit(if (pin) "Волна закреплена" else "Волна откреплена")
            } catch (e: IOException) {
                _pins.update { if (pin) it - seed else it + seed }
                messages.tryEmit("Не удалось ${if (pin) "закрепить" else "открепить"} волну: ${e.message}")
            }
        }
    }

    private fun commitLikes(likes: LikedCollection) {
        committedLiked = likes
        showLikes(likes)
    }

    private fun showLikes(likes: LikedCollection) {
        _likedIds.value = likes.refs.filter(String::isNotEmpty).toSet()
        _liked.value = likes.tracks()
        likedList.missing.value = likes.missingCounts()
    }

    private fun clear() {
        accountEpoch++
        playlistsRequest++
        accountScope.cancel()
        accountScope = CoroutineScope(scope.coroutineContext + SupervisorJob(scope.coroutineContext[Job]))
        likesGate = Mutex()
        playlistsGate = Mutex()
        commitLikes(LikedCollection())
        refreshFailed = false
        owner = null
        _playlists.value = emptyList()
        _playlistsLoading.value = false
        _playlistsError.value = ""
        deletedPlaylists.clear()
        deletingPlaylists.clear()
        creatingNames.clear()
        addingTracks.clear()
        playlistTracks.values.forEach { it.tracks.value = emptyList(); it.loading.value = false; it.error.value = "" }
        playlistTracks.clear()
        loadedPlaylists.clear()
        _pins.value = emptySet()
        _loading.value = false
        _error.value = ""
        notice.value = ""
    }

    private companion object {
        const val TAG = "Lunavo"
    }
}
