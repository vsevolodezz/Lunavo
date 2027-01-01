package app.lunavo.android

import android.app.Application
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.request.crossfade
import app.lunavo.android.api.YandexApi
import app.lunavo.android.data.Catalog
import app.lunavo.android.data.CatalogSession
import app.lunavo.android.data.AuthState
import app.lunavo.android.data.discardLegacyCloudHistory
import app.lunavo.android.data.Downloads
import app.lunavo.android.data.Library
import app.lunavo.android.data.Session
import app.lunavo.android.data.Settings
import app.lunavo.android.data.TokenStore
import app.lunavo.android.data.Wave
import app.lunavo.android.lyrics.LyricsStore
import app.lunavo.android.playback.LevelMeter
import app.lunavo.android.playback.PlaybackTracker
import app.lunavo.android.playback.PlayerConnection
import app.lunavo.android.saynex.SaynexStore
import app.lunavo.android.update.UpdateStore
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient

/** Общие для интерфейса и сервиса воспроизведения объекты — в одном экземпляре на процесс. */
class App : Application(), SingletonImageLoader.Factory {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val http: OkHttpClient by lazy {
        OkHttpClient.Builder().connectTimeout(10, TimeUnit.SECONDS).readTimeout(20, TimeUnit.SECONDS).build()
    }
    val api by lazy { YandexApi(http) }
    val session by lazy { Session(scope, api, TokenStore(this)) }
    val settings by lazy { Settings(this) }
    internal val updates by lazy { UpdateStore(this, scope) }
    internal val saynex by lazy { SaynexStore(this, scope) }
    val library by lazy { Library(scope, api, session, filesDir) }
    val downloads by lazy { Downloads(scope, settings, this, saynex) }
    val player: PlayerConnection by lazy {
        PlayerConnection(this, { wave.cancelPendingPlayback(clearHistory = false) }, { wave.requestAfterTail(it) })
    }
    internal val historyRevision = kotlinx.coroutines.flow.MutableStateFlow(0L)
    val wave by lazy { Wave(scope, api, session, settings, player) { tracker } }
    internal val catalogs = CatalogSession(scope) { requestScope -> Catalog(requestScope, api) }
    val lyrics by lazy { LyricsStore(scope, api, http, this) }
    val levels = LevelMeter()

    /** Плеер в сервисе воспроизведения; null, пока сервис не запущен. */
    var tracker: PlaybackTracker? = null

    override fun onCreate() {
        super.onCreate()
        library.onFeedback = wave::liked // оба подписываются на вход
        scope.launch {
            session.state.collectLatest { auth ->
                val uid = (auth as? AuthState.SignedIn)?.account?.uid ?: run { catalogs.clear(); return@collectLatest }
                withContext(Dispatchers.IO) { discardLegacyCloudHistory(filesDir, uid) }
            }
        }
        session.start()
        updates.start()
        // Сеть появилась или сменилась (Wi-Fi вместо мобильной): продолжить скачивание, обновить библиотеку
        getSystemService(ConnectivityManager::class.java).registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = onNetwork()

            override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) = onNetwork()
        })
    }

    private fun onNetwork() {
        scope.launch {
            downloads.kick()
            library.retryIfFailed()
        }
    }

    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context).crossfade(true).build()
}
