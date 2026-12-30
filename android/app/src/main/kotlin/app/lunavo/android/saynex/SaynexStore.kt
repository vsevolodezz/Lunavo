package app.lunavo.android.saynex

import android.content.Context
import android.content.SharedPreferences
import android.os.SystemClock
import java.io.InputStream
import java.io.IOException
import java.util.concurrent.TimeUnit
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import okhttp3.Call
import okhttp3.OkHttpClient
import okhttp3.Request

/** One owner-authorized library, enabled by default unless a saved preference disables it. */
internal class SaynexStore(context: Context, private val scope: CoroutineScope) {
    data class Permission(val enabled: Boolean, val generation: Long) {
        fun allows(id: String) = enabled && SaynexPolicy.validId(id)

        companion object {
            fun fromPreferences(prefs: SharedPreferences) = Permission(prefs.getBoolean("enabled", true), 0)
        }
    }
    data class Source(val trackId: String, val attempt: String, val ready: Boolean,
                      val entry: SaynexPolicy.Entry?, val generation: Long, val local: Boolean = false, val ownerReplacement: Boolean = false)
    data class SavePermit(val id: String, val audio: String, val generation: Long)
    private val prefs = context.getSharedPreferences("fck-censor-v3", Context.MODE_PRIVATE)
    private val _permission = MutableStateFlow(Permission.fromPreferences(prefs))
    val permission = _permission.asStateFlow()
    private val _catalog = MutableStateFlow<SaynexPolicy.Catalog?>(null)
    val catalog = _catalog.asStateFlow()
    // UI for new offline saves is based on a successfully refreshed catalog, never an old
    // snapshot while its next authorization check is pending. Playback routing is unchanged.
    private val _saveCatalog = MutableStateFlow<SaynexPolicy.Catalog?>(null)
    val saveCatalog = _saveCatalog.asStateFlow()
    private val _status = MutableStateFlow(if (_permission.value.enabled) "Обновляем список…" else "Выключено")
    val status = _status.asStateFlow()
    private val _source = MutableStateFlow<Source?>(null)
    val source = _source.asStateFlow()
    private val refreshLock = Any()
    @Volatile private var lastRefreshAt: Long? = null
    private var refreshJob: Job? = null
    @Volatile private var uiVisible = false
    // Synchronous OkHttp calls remain active while the response body is being consumed.
    private val catalogCalls = ConcurrentHashMap.newKeySet<Call>()
    private val textCalls = ConcurrentHashMap.newKeySet<Call>()
    private val saveCalls = ConcurrentHashMap.newKeySet<Call>()

    // Separate clients, no account headers/cookies or redirect following. Strip all in-process markers.
    private fun client(timeout: Long) = OkHttpClient.Builder()
        .followRedirects(false).followSslRedirects(false)
        .connectTimeout(7, TimeUnit.SECONDS).readTimeout(timeout, TimeUnit.SECONDS)
    private val attemptHeader = "X-Lunavo-Internal-Attempt"
    private fun clean(request: Request) = request.newBuilder()
        .removeHeader(SaynexPolicy.PERMIT_HEADER).removeHeader(attemptHeader).build()
    private val catalogHttp = client(8).callTimeout(10, TimeUnit.SECONDS).addInterceptor { chain ->
        val request = chain.request(); val p = permission.value
        if (!p.enabled || request.header(SaynexPolicy.PERMIT_HEADER) != p.generation.toString() ||
            request.url.toString() != SaynexPolicy.MANIFEST) throw IOException("F#ck Censor выключен")
        chain.proceed(clean(request))
    }.build()
    private val textHttp = client(8).callTimeout(10, TimeUnit.SECONDS).addInterceptor { chain ->
        val request = chain.request()
        if (!textAllowed(request)) throw IOException("Текст больше недоступен")
        chain.proceed(clean(request))
    }.build()
    val mediaHttp = client(18).addInterceptor { chain ->
        val request = chain.request()
        if (!mediaAllowed(request.url.toString(), request.header(SaynexPolicy.PERMIT_HEADER)))
            throw IOException("Замена больше недоступна")
        chain.proceed(clean(request))
    }.build()
    private val saveHttp: OkHttpClient = client(18).callTimeout(120, TimeUnit.SECONDS).addInterceptor { chain ->
        val request = chain.request(); val p = permission.value
        val marker = request.header(SaynexPolicy.PERMIT_HEADER)
        if (SaynexPolicy.permitId(marker, p.generation, p.enabled) == null) throw IOException("Скачивание больше недоступно")
        // New requests await the metadata refresh. Active responses use the last valid grant
        // until the refresh completes and cancels any actually revoked permit.
        refresh(p)
        if (!mediaAllowed(request.url.toString(), marker, save = true, freshSave = true))
            throw IOException("Скачивание больше недоступно")
        chain.proceed(clean(request))
    }.build()

    init { if (permission.value.enabled) startRefresh() }

    @Synchronized fun setEnabled(enabled: Boolean) {
        val old = _permission.value
        if (old.enabled == enabled) return
        _permission.value = Permission(enabled, old.generation + 1)
        prefs.edit().putBoolean("enabled", enabled).apply()
        refreshJob?.cancel(); refreshJob = null
        _catalog.value = null; _saveCatalog.value = null; lastRefreshAt = null
        _source.value = null
        cancelRequests()
        _status.value = if (enabled) "Обновляем список…" else "Выключено"
        if (enabled) startRefresh()
    }

    fun setUiVisible(visible: Boolean) {
        uiVisible = visible
        val p = permission.value
        if (visible && p.enabled) {
            if (lastRefreshAt?.let { SystemClock.elapsedRealtime() - it >= 60_000 } != false) _saveCatalog.value = null
            scope.launch(Dispatchers.IO) { refresh(p) }
        }
    }

    private fun startRefresh() {
        val p = permission.value
        refreshJob = scope.launch(Dispatchers.IO) {
            while (isActive && permission.value == p) {
                val active = uiVisible || source.value != null || saveCalls.isNotEmpty()
                if (active) refresh(p)
                delay(if (active) (lastRefreshAt?.let { 60_000 - (SystemClock.elapsedRealtime() - it) } ?: 60_000).coerceIn(1_000, 60_000) else 60_000)
            }
        }
    }

    /** Serialize refresh and on-demand lookup. All blocking HTTP happens off the main thread. */
    private fun refresh(p: Permission): Unit = synchronized(refreshLock) refresh@ {
        if (!p.enabled || permission.value != p) return@refresh
        val now = SystemClock.elapsedRealtime()
        if (lastRefreshAt?.let { now - it < 60_000 } == true) return@refresh
        synchronized(this) {
            if (permission.value != p) return@refresh
            lastRefreshAt = now; _saveCatalog.value = null; _status.value = "Обновляем список…"
        }
        val next = request(catalogHttp, Request.Builder().url(SaynexPolicy.MANIFEST)
                .header("Accept", "application/json").header(SaynexPolicy.PERMIT_HEADER, p.generation.toString()).build(),
            SaynexPolicy.MAX_MANIFEST, false)?.let(SaynexPolicy::parseCatalog)
        synchronized(this) {
            if (permission.value == p) {
                _catalog.value = next
                _saveCatalog.value = next
                // A failed refresh or an explicit removal revokes future reads and in-flight requests.
                cancelInvalid(mediaHttp) { mediaAllowed(it.url.toString(), it.header(SaynexPolicy.PERMIT_HEADER)) }
                cancelInvalid(saveHttp, saveCalls) { mediaAllowed(it.url.toString(), it.header(SaynexPolicy.PERMIT_HEADER), save = true) }
                cancelInvalid(textHttp, textCalls, ::textAllowed)
                _status.value = if (next == null) "Список недоступен. Играют обычные версии."
                    else "Доступно замен: ${next.media.size} · текстов: ${next.texts.size}"
            }
        }
    }

    private fun cancelInvalid(http: OkHttpClient, tracked: Set<Call> = emptySet(), allowed: (Request) -> Boolean) {
        (http.dispatcher.runningCalls() + http.dispatcher.queuedCalls() + tracked).forEach { call ->
            if (!allowed(call.request())) call.cancel()
        }
    }
    fun cancelRequests() {
        catalogHttp.dispatcher.cancelAll(); textHttp.dispatcher.cancelAll()
        mediaHttp.dispatcher.cancelAll(); saveHttp.dispatcher.cancelAll()
        (catalogCalls + textCalls + saveCalls).forEach(Call::cancel)
    }
    fun cancelPlaybackRequests() { mediaHttp.dispatcher.cancelAll(); cancelTextCalls() }
    private fun cancelTextCalls() { textHttp.dispatcher.cancelAll(); textCalls.forEach(Call::cancel) }

    fun publishSource(value: Source?) {
        val wanted = value?.takeIf { it.generation == permission.value.generation }
        val previous = _source.value
        if (previous != wanted) {
            _source.value = wanted
            if (previous?.attempt != wanted?.attempt || previous?.local != wanted?.local) cancelTextCalls()
        }
    }

    fun mediaAllowed(url: String, permit: String?, save: Boolean = false, freshSave: Boolean = false): Boolean {
        val p = permission.value
        val snapshot = if (save && freshSave) saveCatalog.value else catalog.value
        return SaynexPolicy.mediaPermit(url, permit, p.generation, p.enabled, snapshot, save)
    }
    fun entryStillValid(id: String, entry: SaynexPolicy.Entry, generation: Long): Boolean =
        mediaAllowed(entry.audio, "$generation:$id")

    /** Called only by the Media3 loader or explicit offline/save action. */
    fun resolve(id: String): SaynexPolicy.Entry? {
        val p = permission.value
        if (!p.allows(id)) return null
        refresh(p)
        return catalog.value?.entry(id)?.takeIf { permission.value == p }
    }

    /** Recheck metadata if due before accepting a batch; per-file dispatch still validates exact current permits. */
    fun catalogForSave(): SaynexPolicy.Catalog? {
        val p = permission.value
        if (!p.enabled) return null
        refresh(p)
        return saveCatalog.value?.takeIf { permission.value == p }
    }

    fun textUrl(id: String): String? = catalog.value?.texts?.get(id)?.takeIf { permission.value.allows(id) }
    private fun textAllowed(request: Request): Boolean {
        val p = permission.value
        val id = SaynexPolicy.permitId(request.header(SaynexPolicy.PERMIT_HEADER), p.generation, p.enabled) ?: return false
        val current = source.value ?: return false
        return current.trackId == id && current.generation == p.generation && !current.local &&
            current.attempt == request.header(attemptHeader) && textUrl(id) == request.url.toString()
    }
    /** Text is independent of audio replacement; caller must explicitly open it for the currently selected track. */
    fun lyricText(current: Source, url: String): String? {
        val request = Request.Builder().url(url).header("Accept", "text/plain")
            .header(SaynexPolicy.PERMIT_HEADER, "${current.generation}:${current.trackId}")
            .header(attemptHeader, current.attempt).build()
        if (!textAllowed(request)) return null
        val bytes = request(textHttp, request, SaynexPolicy.MAX_TEXT, true)
        return if (textAllowed(request)) bytes?.let(SaynexPolicy::decodeText) else null
    }
    fun cancelText(attempt: String) { textCalls.filter { it.request().header(attemptHeader) == attempt }.forEach(Call::cancel) }

    /** Save only explicit downloadAllowed audio from the owner library; never fall back to a normal stream. */
    fun savePermit(id: String): SavePermit? {
        val p = permission.value
        val entry = resolve(id)?.takeIf { it.downloadAllowed } ?: return null
        return SavePermit(id, entry.audio, p.generation).takeIf(::recheckSave)
    }
    // Active response reads continue during a refresh, but a completed revocation cancels the call.
    fun saveAllowed(permit: SavePermit): Boolean = mediaAllowed(permit.audio, "${permit.generation}:${permit.id}", save = true)
    private fun freshSaveAllowed(permit: SavePermit): Boolean = mediaAllowed(permit.audio, "${permit.generation}:${permit.id}", save = true, freshSave = true)
    /** Blocking: call on IO before opening a response or before attempting atomic publication. */
    fun recheckSave(permit: SavePermit): Boolean {
        val p = permission.value
        if (!p.enabled || p.generation != permit.generation) return false
        refresh(p)
        return freshSaveAllowed(permit)
    }
    fun saveCall(permit: SavePermit): Call? = if (!recheckSave(permit)) null else saveHttp.newCall(
        Request.Builder().url(permit.audio).header("Accept", "audio/*")
            .header(SaynexPolicy.PERMIT_HEADER, "${permit.generation}:${permit.id}").build()).also { saveCalls += it }
    fun releaseSaveCall(call: Call) { saveCalls -= call }
    @Synchronized fun finishSave(permit: SavePermit, commit: () -> Boolean): Boolean = freshSaveAllowed(permit) && commit()

    private fun request(http: OkHttpClient, req: Request, limit: Int, text: Boolean): ByteArray? = runCatching {
        val tracked = if (text) textCalls else catalogCalls
        val call = http.newCall(req); tracked += call
        try { call.execute().use { r ->
            if (!r.isSuccessful || text && !SaynexPolicy.isTextMime(r.header("Content-Type"))) return@use null
            val body = r.body
            if (body.contentLength() > limit) return@use null
            body.byteStream().use { readBounded(it, limit) }
        } } finally { tracked -= call }
    }.getOrNull()
    private fun readBounded(input: InputStream, limit: Int): ByteArray? {
        val out = java.io.ByteArrayOutputStream(); val chunk = ByteArray(8192)
        while (true) {
            val n = input.read(chunk)
            if (n < 0) return out.toByteArray()
            if (n == 0) continue
            if (n > limit - out.size()) return null
            out.write(chunk, 0, n)
        }
    }
}
