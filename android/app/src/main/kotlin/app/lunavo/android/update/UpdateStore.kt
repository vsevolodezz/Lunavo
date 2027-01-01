package app.lunavo.android.update

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.SystemClock
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.Call
import okhttp3.OkHttpClient
import okhttp3.Request

/** A public release check; downloading and installation always require separate user actions. */
internal class UpdateStore(private val context: Context, private val scope: CoroutineScope) {
    data class State(
        val checking: Boolean = false, val available: ReleasePolicy.Asset? = null,
        val checkMessage: String = "", val downloading: Boolean = false,
        val progress: Int = 0, val ready: Boolean = false, val downloadMessage: String = "",
    )

    private val pm = context.packageManager
    private val signatureFlags = PackageManager.PackageInfoFlags.of(PackageManager.GET_SIGNING_CERTIFICATES.toLong())
    private val installed = identity(pm.getPackageInfo(context.packageName, signatureFlags))
    val currentVersion = installed.versionName.orEmpty()
    val enabled: Boolean = ReleasePolicy.updatesEnabled(context.packageName)
    private val _state = MutableStateFlow(State())
    val state = _state.asStateFlow()
    private val http = OkHttpClient.Builder().followRedirects(false).followSslRedirects(false)
        .connectTimeout(10, TimeUnit.SECONDS).readTimeout(20, TimeUnit.SECONDS).callTimeout(5, TimeUnit.MINUTES).build()
    private var lastAttempt: Long? = null
    private var loop: Job? = null
    private var checkJob: Job? = null
    private var downloadJob: Job? = null
    @Volatile private var downloadCall: Call? = null
    private val dir = File(context.cacheDir, "updates")
    private val verified = File(dir, "Lunavo-update.apk")

    fun start() {
        if (!enabled) return
        if (loop != null) return
        loop = scope.launch {
            while (isActive) {
                check()
                delay(ReleasePolicy.millisUntilCheck(lastAttempt, SystemClock.elapsedRealtime()).coerceAtLeast(1_000))
            }
        }
    }

    /** The same elapsed-time gate is used when returning from sleep and during the process loop. */
    fun check(force: Boolean = false) {
        if (!enabled) return
        if (checkJob?.isActive == true || downloadJob?.isActive == true) return
        val now = SystemClock.elapsedRealtime()
        if (!force && ReleasePolicy.millisUntilCheck(lastAttempt, now) != 0L) return
        val version = ReleasePolicy.version(currentVersion) ?: return
        lastAttempt = now
        _state.update { it.copy(checking = true, checkMessage = "") }
        checkJob = scope.launch {
            try {
                val asset = withContext(Dispatchers.IO) {
                    val request = Request.Builder().url(ReleasePolicy.API)
                        .header("Accept", "application/vnd.github+json").header("User-Agent", "Lunavo-Android").build()
                    http.newCall(request).execute().use { response ->
                        if (response.code == 404) return@withContext null
                        if (!response.isSuccessful) throw IOException("GitHub недоступен")
                        val source = response.body.source()
                        if (response.body.contentLength() > ReleasePolicy.MAX_METADATA || source.request(ReleasePolicy.MAX_METADATA + 1))
                            throw IOException("Слишком большой ответ")
                        ReleasePolicy.newerRelease(source.readUtf8(), version)
                    }
                }
                if (_state.value.available != asset) {
                    verified.delete()
                    _state.update { State(available = asset, checkMessage = if (asset == null) "У вас последняя версия" else "") }
                } else _state.update { it.copy(checking = false, checkMessage = if (asset == null) "У вас последняя версия" else "") }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                _state.update { it.copy(checkMessage = "Не удалось проверить обновления") }
            } finally { _state.update { it.copy(checking = false) } }
        }
    }

    fun download() {
        if (!enabled) return
        val snapshot = _state.value
        val asset = snapshot.available ?: return
        val expected = asset.sha256 ?: return
        if (snapshot.checking || snapshot.ready || downloadJob?.isActive == true) return
        _state.update { it.copy(downloading = true, progress = 0, downloadMessage = "") }
        downloadJob = scope.launch {
            var part: File? = null
            try {
                withContext(Dispatchers.IO) {
                    if (!dir.exists() && !dir.mkdirs()) throw IOException("Не удалось создать файл обновления")
                    part = File.createTempFile("update-", ".apk", dir)
                    verified.delete()
                    var url = asset.url
                    var complete = false
                    for (redirect in 0 until 5) {
                        val call = http.newCall(Request.Builder().url(url).header("User-Agent", "Lunavo-Android").build())
                        downloadCall = call
                        try {
                            currentCoroutineContext().ensureActive()
                            val job = currentCoroutineContext()[Job]!!
                            call.execute().use { response ->
                                if (response.code in setOf(301, 302, 303, 307, 308)) {
                                    val next = response.header("Location")?.let(url::resolve)
                                    if (next == null || !ReleasePolicy.redirectAllowed(asset.url, next)) throw IOException("Недопустимый адрес обновления")
                                    url = next
                                } else {
                                    if (!response.isSuccessful) throw IOException("Не удалось скачать обновление")
                                    if (response.body.contentLength().let { it >= 0 && it != asset.bytes })
                                        throw IOException("Размер обновления не совпадает")
                                    part!!.outputStream().use { out ->
                                        ReleasePolicy.copyVerified(response.body.byteStream(), out, asset.bytes, expected, job::ensureActive) { bytes ->
                                            val percent = (bytes * 100 / asset.bytes).toInt()
                                            _state.update { if (it.downloading && it.progress != percent) it.copy(progress = percent) else it }
                                        }
                                    }
                                    complete = true
                                }
                            }
                        } finally { downloadCall = null }
                        if (complete) break
                    }
                    if (!complete) throw IOException("Слишком много перенаправлений")
                    currentCoroutineContext().ensureActive()
                    val archive = pm.getPackageArchiveInfo(part!!.absolutePath, signatureFlags)
                        ?.let(::identity) ?: throw IOException("APK повреждён или не подписан")
                    when (ReleasePolicy.validateArchive(installed, archive, asset.version)) {
                        ReleasePolicy.ArchiveCheck.PACKAGE -> throw IOException("APK принадлежит другому приложению")
                        ReleasePolicy.ArchiveCheck.VERSION -> throw IOException("Версия APK не соответствует обновлению")
                        ReleasePolicy.ArchiveCheck.SIGNATURE -> throw IOException("Подпись APK отличается. Обновление поверх этой версии невозможно.")
                        ReleasePolicy.ArchiveCheck.VALID -> Unit
                    }
                    currentCoroutineContext().ensureActive()
                    if (!part!!.renameTo(verified)) throw IOException("Не удалось сохранить обновление")
                }
                _state.update { it.copy(ready = true, progress = 100) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: IOException) {
                _state.update { it.copy(downloadMessage = e.message?.takeIf { msg -> msg in safeErrors } ?: "Не удалось скачать обновление") }
            } catch (_: Exception) {
                _state.update { it.copy(downloadMessage = "Не удалось проверить APK") }
            } finally {
                part?.delete()
                if (!_state.value.ready) verified.delete()
                _state.update { it.copy(downloading = false) }
            }
        }
    }

    fun cancelDownload() {
        downloadJob?.cancel()
        downloadCall?.cancel()
    }

    /** No automatic installation or privileged path: Android confirms the user's request. */
    fun install() {
        if (!enabled) return
        val snapshot = _state.value
        if (!snapshot.ready || !verified.isFile || verified.length() != snapshot.available?.bytes) {
            _state.update { it.copy(ready = false, downloadMessage = "Скачайте обновление заново") }
            return
        }
        try {
            if (!pm.canRequestPackageInstalls()) {
                _state.update { it.copy(downloadMessage = "Разрешите установку из Lunavo, затем снова нажмите «Установить»") }
                context.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                return
            }
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.updates", verified)
            val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                .apply { clipData = ClipData.newRawUri("Обновление Lunavo", uri) }
            context.startActivity(intent)
            _state.update { it.copy(downloadMessage = "") }
        } catch (_: Exception) {
            _state.update { it.copy(downloadMessage = "Не удалось открыть установщик Android") }
        }
    }

    fun openRelease() {
        if (!enabled) return
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(ReleasePolicy.RELEASES)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: Exception) {
            _state.update { it.copy(downloadMessage = "Не удалось открыть GitHub") }
        }
    }

    private fun identity(info: PackageInfo) = ReleasePolicy.PackageIdentity(
        info.packageName, info.versionName, info.longVersionCode,
        info.signingInfo?.apkContentsSigners?.map { ReleasePolicy.sha256(it.toByteArray()) }?.toSet().orEmpty(),
    )

    private companion object {
        val safeErrors = setOf(
            "Не удалось создать файл обновления", "Недопустимый адрес обновления", "Размер обновления не совпадает",
            "Контрольная сумма или размер обновления не совпадают", "Слишком много перенаправлений",
            "APK повреждён или не подписан", "APK принадлежит другому приложению", "Версия APK не соответствует обновлению",
            "Подпись APK отличается. Обновление поверх этой версии невозможно.", "Не удалось сохранить обновление",
        )
    }
}
