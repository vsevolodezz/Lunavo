package app.lunavo.android

import android.content.Intent
import android.content.pm.ApplicationInfo
import android.graphics.Color as AndroidColor
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.EaseOutCubic
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.Snackbar
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import app.lunavo.android.data.Catalog
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.lunavo.android.api.Track
import app.lunavo.android.data.AuthState
import app.lunavo.android.playback.PlayContext
import app.lunavo.android.playback.PlayerState
import app.lunavo.android.ui.ArtistScreen
import app.lunavo.android.ui.Avatar
import app.lunavo.android.ui.CollectionScreen
import app.lunavo.android.ui.DeletePlaylistDialog
import app.lunavo.android.ui.CoverBackdrop
import app.lunavo.android.ui.LocalDownloaded
import app.lunavo.android.ui.LocalLibrary
import app.lunavo.android.ui.LocalTheme
import app.lunavo.android.ui.LocalTrackMenu
import app.lunavo.android.ui.LoginScreen
import app.lunavo.android.ui.MiniPlayer
import app.lunavo.android.ui.Motion
import app.lunavo.android.ui.NavCircle
import app.lunavo.android.ui.NavItem
import app.lunavo.android.ui.NowPlaying
import app.lunavo.android.ui.PageTitle
import app.lunavo.android.ui.PlaylistStatus
import app.lunavo.android.ui.QueuePane
import app.lunavo.android.ui.routeKey
import app.lunavo.android.ui.activeRouteKeys
import app.lunavo.android.ui.homeFeedbackInset
import app.lunavo.android.data.showOfflineSettings
import app.lunavo.android.ui.SearchScreen
import app.lunavo.android.ui.DiscoveryTracks
import app.lunavo.android.ui.DiscoveryArtists
import app.lunavo.android.ui.RoomAccess
import app.lunavo.android.ui.SettingsScreen
import app.lunavo.android.ui.Shapes
import app.lunavo.android.ui.Symbol
import app.lunavo.android.ui.TrackListScreen
import app.lunavo.android.ui.TrackMenuActions
import app.lunavo.android.ui.TrackMenuSheet
import app.lunavo.android.ui.WaveScreen
import app.lunavo.android.ui.LunavoTheme

class MainActivity : ComponentActivity() {
    private val app get() = application as App

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        applyDebugExtras(intent)
        setContent {
            val auth by app.session.state.collectAsStateWithLifecycle()
            val playerState by app.player.state.collectAsStateWithLifecycle()
            val themeMode by app.settings.themeMode.flow.collectAsStateWithLifecycle()
            val dark = when (themeMode) {
                "dark" -> true
                "light" -> false
                else -> isSystemInDarkTheme()
            }
            // Значки системных панелей — под тему приложения, а не системы
            DisposableEffect(dark) {
                val style = if (dark) SystemBarStyle.dark(AndroidColor.TRANSPARENT) else SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
                onDispose { }
            }
            // Куда сменился трек: вперёд по очереди — шторка и обложка идут в одну сторону, назад — в другую
            val turn = remember { Turn(playerState.index) }
            val direction = turn.update(playerState.index)
            LunavoTheme(playerState.track?.cover(400).orEmpty(), dark, app.settings, direction) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
                    CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onSurface) {
                        when (val state = auth) {
                            is AuthState.SignedIn -> key(state.account.uid, app.api.authEpoch) { Home(app, app.catalogs.get(state.account.uid, app.api.authEpoch), playerState, direction) }
                            else -> LoginScreen(state, app.session)
                        }
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        applyDebugExtras(intent)
    }

    /** Только отладочная сборка: `--ez noReport true` выключает учёт прослушиваний и обратную связь волне. */
    private fun applyDebugExtras(intent: Intent?) {
        val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        if (debuggable && intent?.hasExtra("noReport") == true) {
            app.settings.noReport.value = intent.getBooleanExtra("noReport", false)
        }
    }

    // Связь с сервисом держим, только пока окно видно: без неё и без музыки сервис сам завершится
    override fun onStart() {
        super.onStart()
        app.updates.check()
        app.saynex.setUiVisible(true)
        app.player.connect()
    }

    override fun onStop() {
        app.player.disconnect()
        app.saynex.setUiVisible(false)
        super.onStop()
    }
}

/** Направление последней смены трека: +1 — вперёд по очереди, -1 — назад. */
private class Turn(private var index: Int) {
    private var direction = 1

    fun update(now: Int): Int {
        if (now != index) direction = if (now < index) -1 else 1
        index = now
        return direction
    }
}

// Разделы нижней панели: моя волна, коллекция, поиск и профиль
private enum class Tab(val title: String, val icon: String) {
    Search("Поиск", "search"),
    Wave("Моя волна", "graphic_eq"),
    Collection("Коллекция", "library_music"),
    Account("Профиль", "person"),
}

// Страницы поверх корня вкладки; путь вкладки — они же через перевод строки (так он переживает поворот экрана)
private const val PAGE_LIKED = "liked"
private const val PAGE_DOWNLOADED = "downloaded"
private const val PAGE_QUEUE = "queue"
private const val PAGE_PLAYLIST = "playlist:"
private const val PAGE_ALBUM = "album:"
private const val PAGE_ARTIST = "artist:"

/** Что показано: раздел, верхняя страница его стека и глубина стека — по ним выбирается переход. */
private data class Shown(val tab: Tab, val page: String, val depth: Int, val routePath: String)

/**
 * Главный экран: страница раздела, над ней плавает мини-плеер-пилюля, внизу — разделы. За всем этим —
 * атмосферный фон: размытая обложка играющего трека слабым цветным свечением.
 */
@Composable
private fun Home(app: App, catalog: Catalog, playerState: PlayerState, direction: Int) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    var playerTab by rememberSaveable { mutableStateOf("") }
    var origin by remember { mutableStateOf(Offset.Zero) }
    var tab by rememberSaveable { mutableStateOf(Tab.Wave) }
    // У каждого раздела свой стек страниц
    var paths by rememberSaveable { mutableStateOf(List(Tab.entries.size) { "" }) }
    val hasTrack = playerState.track != null
    val pageStates = rememberSaveableStateHolder()
    val retained = remember { activeRouteKeys(paths).toMutableSet() }
    LaunchedEffect(paths) {
        val active = activeRouteKeys(paths)
        (retained - active).forEach(pageStates::removeState)
        retained.clear()
        retained.addAll(active)
    }
    LaunchedEffect(hasTrack) {
        if (!hasTrack) { expanded = false; playerTab = "" }
    }

    val path = paths[tab.ordinal]
    val setPath: (String) -> Unit = { value -> paths = paths.mapIndexed { index, old -> if (index == tab.ordinal) value else old } }
    val push: (String) -> Unit = { page ->
        val current = paths[tab.ordinal]
        setPath(if (current.isEmpty()) page else "$current\n$page")
    }
    val pop: () -> Unit = { setPath(paths[tab.ordinal].substringBeforeLast('\n', "")) }
    val select: (Tab) -> Unit = {
        if (tab == it) setPath("") // повторное нажатие — к корню раздела
        tab = it
    }

    val theme = LocalTheme.current
    // Меню трека (долгое нажатие) и короткие сообщения библиотеки — поверх всего, включая полноэкранный плеер
    var menuTrack by remember { mutableStateOf<Track?>(null) }
    val snackbars = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { app.library.messages.collect { snackbars.showSnackbar(it) } }
    val menuActions = TrackMenuActions(
        openQueue = {
            playerTab = "queue"
            theme.coverCenter()?.let { origin = it }
            expanded = true
        },
        openSettings = {
            expanded = false
            paths = paths.mapIndexed { index, old -> if (index == Tab.Account.ordinal) "" else old }
            tab = Tab.Account
        },
        openPage = {
            expanded = false
            if (paths[tab.ordinal].substringAfterLast('\n') != it) push(it)
        },
    )
    val update by app.updates.state.collectAsStateWithLifecycle()
    val availableVersion = update.available?.version?.toString()
    var noticedVersion by rememberSaveable { mutableStateOf<String?>(null) }
    LaunchedEffect(availableVersion) {
        if (availableVersion != null && noticedVersion != availableVersion) {
            noticedVersion = availableVersion
            if (snackbars.showSnackbar("Доступно обновление Lunavo $availableVersion", actionLabel = "Открыть",
                    duration = SnackbarDuration.Long) == SnackbarResult.ActionPerformed) menuActions.openSettings()
        }
    }
    val settings = app.settings
    val ambient by settings.ambientBackground.flow.collectAsStateWithLifecycle()
    val mode by settings.backdropMode.flow.collectAsStateWithLifecycle()
    val drift by settings.nowPlayingDrift.flow.collectAsStateWithLifecycle()
    val downloadedIds by app.downloads.done.collectAsStateWithLifecycle()
    val density = LocalDensity.current
    val keyboardVisible = WindowInsets.ime.getBottom(density) > 0
    CompositionLocalProvider(
        LocalDownloaded provides downloadedIds.keys,
        LocalLibrary provides app.library,
        LocalTrackMenu provides { menuTrack = it },
    ) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val viewportHeight = maxHeight
            val viewportWidth = maxWidth
            if (ambient && hasTrack) {
                CoverBackdrop(
                    // зерно «стекла» под всем интерфейсом — лишнее
                    mode = if (mode == "glass") "gauss" else mode,
                    blur = 1f,
                    flow = drift,
                    running = playerState.playing && !expanded,
                    modifier = Modifier.fillMaxSize(),
                    alpha = if (theme.dark) 0.3f else 0.35f,
                )
            }
            Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).imePadding()) {
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                    val shortSearch = maxHeight < 228.dp
                    val padding = PaddingValues(
                        top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding(),
                        bottom = 0.dp, // мини-плеер измеряется отдельной строкой; не закрывает список
                    )
                    // Переходы — как у страниц десктопного клиента (Router.qml). Между разделами — fade through:
                    // новая страница всплывает снизу и чуть «дорастает» до размера. Вглубь и назад — shared axis X:
                    // страницы едут по горизонтали навстречу друг другу.
                    AnimatedContent(
                        targetState = Shown(tab, path.substringAfterLast('\n'), if (path.isEmpty()) 0 else path.count { it == '\n' } + 1, path),
                        transitionSpec = {
                            val into = tween<Float>(260, delayMillis = 60, easing = EaseOutCubic)
                            val out = tween<Float>(160, easing = EaseOutCubic)
                            val arrive = tween<IntOffset>(560, delayMillis = 60, easing = Motion.EmphasizedDecelerate)
                            val leave = tween<IntOffset>(300, easing = Motion.EmphasizedAccelerate)
                            with(density) {
                                if (initialState.tab != targetState.tab) {
                                    (fadeIn(into) + slideInVertically(arrive) { 72.dp.roundToPx() } +
                                        scaleIn(tween(560, delayMillis = 60, easing = Motion.EmphasizedDecelerate), initialScale = 0.94f)) togetherWith
                                        (fadeOut(out) + slideOutVertically(leave) { -24.dp.roundToPx() } + scaleOut(tween(300, easing = EaseOutCubic), targetScale = 0.97f))
                                } else {
                                    val way = if (targetState.depth >= initialState.depth) 1 else -1
                                    (fadeIn(into) + slideInHorizontally(arrive) { way * 140.dp.roundToPx() }) togetherWith
                                        (fadeOut(out) + slideOutHorizontally(leave) { -way * 70.dp.roundToPx() })
                                }
                            }
                        },
                        label = "page",
                    ) { shown ->
                        pageStates.SaveableStateProvider(routeKey(shown.tab.ordinal, shown.routePath)) {
                            val pagePush: (String) -> Unit = { target -> if (tab == shown.tab && paths[shown.tab.ordinal] == shown.routePath) push(target) }
                            val pagePop: () -> Unit = { if (tab == shown.tab && paths[shown.tab.ordinal] == shown.routePath) pop() }
                            if (shown.page.isEmpty()) {
                                Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
                                    if (shown.tab != Tab.Search || (!keyboardVisible && !shortSearch)) PageTitle(shown.tab.title)
                                    Box(Modifier.weight(1f).fillMaxWidth()) {
                                        Page(app, catalog, playerState, shown.tab, shown.page, PaddingValues(bottom = padding.calculateBottomPadding()), pagePush, pagePop, menuActions.openQueue)
                                    }
                                }
                            } else Page(app, catalog, playerState, shown.tab, shown.page, padding, pagePush, pagePop, menuActions.openQueue)
                        }
                    }
                }
                androidx.compose.animation.AnimatedVisibility(
                    visible = hasTrack && !keyboardVisible,
                    modifier = Modifier.fillMaxWidth(),
                    enter = slideInVertically { it } + fadeIn(),
                    exit = slideOutVertically { it } + fadeOut(),
                ) {
                    MiniPlayer(
                        state = playerState, app = app,
                        onOpen = { origin = it; expanded = true },
                        modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 8.dp),
                    )
                }
                if (!keyboardVisible) Row(
                    Modifier.fillMaxWidth().navigationBarsPadding().padding(horizontal = if (viewportWidth < 260.dp) 6.dp else 16.dp).padding(top = 4.dp, bottom = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    for (item in listOf(Tab.Wave, Tab.Collection)) {
                        NavItem(icon = item.icon, text = item.title, selected = tab == item, onClick = { select(item) }, modifier = Modifier.weight(1f))
                    }
                    NavCircle(tab == Tab.Search, { select(Tab.Search) }, label = "Поиск") { tint ->
                        Symbol("search", filled = tab == Tab.Search, tint = tint)
                    }
                    NavCircle(tab == Tab.Account, { select(Tab.Account) }, label = "Профиль") { tint ->
                        Symbol("person", filled = true, tint = tint)
                    }
                }
            }
            NowPlaying(
                open = hasTrack && expanded,
                origin = origin,
                state = playerState,
                app = app,
                direction = direction,
                tab = playerTab,
                onTab = { playerTab = it },
                onClose = { expanded = false },
                onOpenPage = {
                    expanded = false
                    if (paths[tab.ordinal].substringAfterLast('\n') != it) push(it)
                },
            )
            val feedbackInset = homeFeedbackInset(density.fontScale, hasTrack, expanded, keyboardVisible).dp.coerceAtMost((viewportHeight - 64.dp).coerceAtLeast(0.dp))
            val colors = MaterialTheme.colorScheme
            SnackbarHost(snackbars, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().imePadding()
                .padding(start = 16.dp, end = 16.dp, bottom = feedbackInset)) { data ->
                val failed = data.visuals.message.startsWith("Не удалось")
                Snackbar(data, shape = RoundedCornerShape(16.dp),
                    containerColor = if (failed) colors.errorContainer else colors.primary,
                    contentColor = if (failed) colors.onErrorContainer else colors.onPrimary)
            }
        }
        menuTrack?.let { track -> TrackMenuSheet(track, app, playerState, menuActions) { menuTrack = null } }
    }
    BackHandler(enabled = expanded || path.isNotEmpty()) {
        if (expanded) expanded = false else pop()
    }
}

/** Страница [page] вкладки [tab]; пустая — корень вкладки. */
@Composable
private fun Page(
    app: App,
    catalog: Catalog,
    playerState: PlayerState,
    tab: Tab,
    page: String,
    padding: PaddingValues,
    push: (String) -> Unit,
    pop: () -> Unit,
    openQueue: () -> Unit,
) {
    val playlists by app.library.playlists.collectAsStateWithLifecycle()
    val downloaded by app.downloads.done.collectAsStateWithLifecycle()
    val pending by app.downloads.pending.collectAsStateWithLifecycle()
    val ownerPermission by app.downloads.ownerPermission.collectAsStateWithLifecycle()
    val ownerCatalog by app.downloads.ownerCatalog.collectAsStateWithLifecycle()
    val canSaveNew = ownerPermission.enabled && ownerCatalog?.media?.values?.any { it.downloadAllowed } == true
    val playlist = playlists.firstOrNull { PAGE_PLAYLIST + it.id == page }
    when {
        page == PAGE_QUEUE -> Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
            PageTitle("Очередь", onBack = pop)
            QueuePane(app.player, playerState, heading = false, contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 4.dp, bottom = padding.calculateBottomPadding() + 16.dp))
        }
        page == "history" || page.startsWith("similar-tracks:") -> DiscoveryTracks(app, playerState, page, padding, pop)
        page == "excluded-artists" || page.startsWith("similar-artists:") || page.startsWith("exclude-artist:") ->
            DiscoveryArtists(app, page, padding, push, pop)
        page == "wave-rooms" -> RoomAccess(app, padding, pop)
        page == PAGE_LIKED -> TrackListScreen(
            title = "Мне нравится",
            list = app.library.likedList,
            overline = "КОЛЛЕКЦИЯ",
            heroIcon = "favorite",
            heroShape = Shapes.Clover4,
            emptyIcon = "favorite",
            emptyTitle = "Пока пусто",
            emptyText = "Отмечайте треки сердечком — они появятся здесь",
            context = PlayContext.Liked,
            player = app.player,
            playerState = playerState,
            contentPadding = padding,
            onRetry = app.library::refresh,
            onBack = pop,
            downloads = app.downloads,
        )
        page == PAGE_DOWNLOADED -> TrackListScreen(
            title = "Сохранённые",
            list = app.downloads.list,
            overline = "КОЛЛЕКЦИЯ",
            heroIcon = "download_done",
            heroShape = Shapes.Cookie6,
            emptyIcon = "download",
            emptyTitle = "Ничего не скачано",
            emptyText = "Здесь появятся сохранённые треки",
            context = PlayContext.Liked,
            player = app.player,
            playerState = playerState,
            contentPadding = padding,
            onRetry = {},
            onBack = pop,
            downloads = app.downloads,
            savedPage = true,
        )
        playlist != null -> {
            var deleteOpen by remember(playlist.id) { mutableStateOf(false) }
            TrackListScreen(
                title = playlist.title,
                list = remember(playlist.id) { app.library.tracksOf(playlist) },
                overline = "ПЛЕЙЛИСТ",
                heroImage = playlist.cover(400),
                emptyIcon = "queue_music",
                emptyTitle = "В плейлисте нет треков",
                context = PlayContext.playlist(playlist.id),
                player = app.player,
                playerState = playerState,
                contentPadding = padding,
                onRetry = { app.library.tracksOf(playlist, reload = true) },
                onBack = pop,
                downloads = app.downloads,
                onDeletePlaylist = if (app.library.canDeletePlaylist(playlist)) ({ deleteOpen = true }) else null,
            )
            if (deleteOpen) DeletePlaylistDialog(playlist, onDismiss = { deleteOpen = false }) { done ->
                app.library.deletePlaylist(playlist) { result ->
                    done(result)
                    if (result == null) pop()
                }
            }
        }
        page.startsWith(PAGE_PLAYLIST) -> {
            val loading by app.library.playlistsLoading.collectAsStateWithLifecycle()
            val error by app.library.playlistsError.collectAsStateWithLifecycle()
            if (app.library.wasPlaylistDeleted(page.removePrefix(PAGE_PLAYLIST))) {
                LaunchedEffect(page) { pop() }
            } else Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
                PageTitle("Плейлист", onBack = pop)
                Box(Modifier.padding(18.dp)) {
                    PlaylistStatus(
                        if (loading) "Загружаем плейлист…" else error.ifEmpty { "Плейлист больше недоступен" },
                        busy = loading, failed = !loading, retry = if (loading) null else app.library::refreshPlaylists)
                }
            }
        }
        page.startsWith(PAGE_ALBUM) -> {
            // album:ID или album:ID#TRACK — «Перейти к треку» из меню
            val id = page.removePrefix(PAGE_ALBUM).substringBefore('#')
            val data = remember(id) { catalog.album(id) }
            val album by data.info.collectAsStateWithLifecycle()
            TrackListScreen(
                title = album?.let { it.title + if (it.version.isNotEmpty()) " (${it.version})" else "" }.orEmpty(),
                list = data.list,
                overline = (album?.kind ?: "Альбом").uppercase(),
                subtitle = album?.year?.takeIf { it > 0 }?.toString().orEmpty(),
                heroImage = album?.cover(400).orEmpty(),
                heroIcon = "album",
                artists = album?.artistRefs.orEmpty(),
                onOpenArtist = { push(PAGE_ARTIST + it) },
                numbered = true,
                emptyIcon = "album",
                emptyTitle = "В альбоме нет треков",
                context = PlayContext.Album,
                player = app.player,
                playerState = playerState,
                contentPadding = padding,
                onRetry = { catalog.album(id, reload = true) },
                onBack = pop,
                downloads = app.downloads,
                focusTrackId = page.substringAfter('#', ""),
            )
        }
        page.startsWith(PAGE_ARTIST) -> {
            val id = page.removePrefix(PAGE_ARTIST)
            ArtistScreen(
                data = remember(id) { catalog.artist(id) },
                player = app.player,
                playerState = playerState,
                contentPadding = padding,
                onRetry = { catalog.artist(id, reload = true) },
                onBack = pop,
                onOpenAlbum = { push(PAGE_ALBUM + it.id) },
                onSimilar = { push("similar-artists:$id") }, onRecommendations = { push("exclude-artist:$id") },
            )
        }
        tab == Tab.Wave -> WaveScreen(app.wave, app.player, playerState, padding) { push("wave-rooms") }
        tab == Tab.Account -> SettingsScreen(app, padding)
        tab == Tab.Search -> SearchScreen(
            catalog = catalog,
            player = app.player,
            playerState = playerState,
            contentPadding = padding,
            onOpenAlbum = { push(PAGE_ALBUM + it.id) },
            onOpenArtist = { push(PAGE_ARTIST + it.id) },
        )
        else -> CollectionScreen(
            library = app.library,
            contentPadding = padding,
            onOpenLiked = { push(PAGE_LIKED) },
            onHistory = { push("history") }, onExclusions = { push("excluded-artists") },
            downloadedCount = downloaded.size,
            showSaved = showOfflineSettings(canSaveNew, downloaded.size, pending.size),
            onOpenDownloaded = { push(PAGE_DOWNLOADED) },
            onOpenPlaylist = { push(PAGE_PLAYLIST + it.id) },
            onOpenQueue = { push(PAGE_QUEUE) },
        )
    }
}
