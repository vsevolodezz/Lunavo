package app.lunavo.android.data

import android.content.Context
import android.util.Log
import java.io.FileNotFoundException
import android.net.ConnectivityManager
import app.lunavo.android.api.Track
import app.lunavo.android.saynex.SaynexPolicy
import app.lunavo.android.saynex.SaynexStore
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.Call

@Serializable
class Downloaded(val track: Track, val file: String, val codec: String = "", val bitrate: Int = 0, val size: Long = 0, val ownerReplacement: Boolean = false)

@Serializable
private class DownloadIndex(val done: List<Downloaded> = emptyList(), val pending: List<Track> = emptyList(), val ownerQueue: Boolean = false)

/** Counting only distinct requested tracks; unavailable or unpermitted records are never queued. */
internal data class OfflinePlan(val saved: Set<String>, val queued: Set<String>, val eligible: List<Track>, val skipped: Int) {
    val total: Int get() = saved.size + queued.size + eligible.size
}
internal fun offlinePlan(tracks: List<Track>, done: Set<String>, pending: Set<String>, allowed: (String) -> Boolean): OfflinePlan {
    val unique = tracks.distinctBy { it.id }
    val saved = unique.mapNotNull { it.id.takeIf(done::contains) }.toSet()
    val queued = unique.mapNotNull { it.id.takeIf { id -> id !in saved && id in pending } }.toSet()
    val eligible = unique.filter { it.available && it.id !in saved && it.id !in queued && allowed(it.id) }
    return OfflinePlan(saved, queued, eligible, unique.size - saved.size - queued.size - eligible.size)
}

/** No disabled save affordances: authorized new saves, actual queued work and existing files only. */
internal enum class OfflineControl { Hidden, Save, Cancel, Remove, Checking }
internal fun offlineControl(plan: OfflinePlan, loaded: Boolean = true, checking: Boolean = false): OfflineControl = when {
    plan.queued.isNotEmpty() -> OfflineControl.Cancel
    loaded && checking && plan.eligible.isNotEmpty() -> OfflineControl.Checking
    loaded && plan.eligible.isNotEmpty() -> OfflineControl.Save
    plan.saved.isNotEmpty() -> OfflineControl.Remove
    else -> OfflineControl.Hidden
}
internal fun showOfflineSettings(hasAuthorizedDownloads: Boolean, savedCount: Int, pendingCount: Int): Boolean =
    hasAuthorizedDownloads || savedCount > 0 || pendingCount > 0

internal fun offlineStatusForUi(status: String): String = when (status) {
    "Проверяем доступные записи…", "Скачивание…", "Нет сети", "Ждём Wi-Fi", "Список сохранённых недоступен", "Не удалось сохранить список загрузок" -> status
    else -> ""
}

/** Private offline files. Prior downloads are preserved; new files require explicit downloadAllowed in the owner catalog. */
private const val TAG = "LunavoDownloads"
class Downloads internal constructor(
    private val scope: CoroutineScope,
    private val settings: Settings,
    context: Context,
    private val saynex: SaynexStore,
) {
    private val dir = File(context.filesDir, "tracks").apply { mkdirs() }
    private val indexFile = File(context.filesDir, "downloads.json")
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)
    private val json = Json { ignoreUnknownKeys = true }
    private val disk = Dispatchers.IO.limitedParallelism(1)
    private val _done = MutableStateFlow<Map<String, Downloaded>>(emptyMap())
    val done = _done.asStateFlow()
    private val _pending = MutableStateFlow<List<Track>>(emptyList())
    val pending = _pending.asStateFlow()
    private val _status = MutableStateFlow("")
    val status = _status.asStateFlow()
    private val _failed = MutableStateFlow<Set<String>>(emptySet())
    val failed = _failed.asStateFlow()
    private val _checking = MutableStateFlow(false)
    val checking = _checking.asStateFlow()
    internal val ownerPermission get() = saynex.permission
    internal val ownerCatalog get() = saynex.saveCatalog
    val list = TrackList()
    private var job: Job? = null
    @Volatile private var activeCall: Call? = null
    @Volatile private var activeId: String? = null
    private val fileName = Regex("[0-9]{1,24}\\.[A-Za-z0-9]{1,8}")
    private fun savedFile(name: String): File? = name.takeIf(fileName::matches)?.let { File(dir, it) }

    private var indexReadable = true

    init {
        try {
            val index = json.decodeFromString(DownloadIndex.serializer(), readSnapshot(indexFile))
            publish(index.done.filter { it.file.substringBeforeLast('.') == it.track.id && savedFile(it.file)?.isFile == true }.associateBy { it.track.id })
            // Old stream-download requests cannot silently become owner-library saves.
            if (index.ownerQueue && saynex.permission.value.enabled) _pending.value = index.pending.filter { SaynexPolicy.validId(it.id) }
        } catch (_: FileNotFoundException) {
            // No saved index on a fresh install.
        } catch (e: Exception) {
            indexReadable = false
            _status.value = "Список сохранённых недоступен"
            Log.w(TAG, "Не перезаписываем нечитаемый индекс", e)
        }
        scope.launch {
            saynex.permission.collect { p ->
                if (!p.enabled) { activeCall?.cancel(); _pending.value = emptyList(); save() }
                else kick()
            }
        }
        kick()
    }

    fun fileOf(id: String): File? = _done.value[id]?.let { savedFile(it.file) }?.takeIf { it.isFile }
    fun ownerReplacement(id: String): Boolean = _done.value[id]?.ownerReplacement == true && fileOf(id) != null

    fun enqueue(tracks: List<Track>) {
        if (!indexReadable) return
        val authorization = saynex.permission.value
        if (!authorization.enabled) { _status.value = "Нет доступных записей для скачивания"; return }
        val candidates = tracks.toList()
        if (candidates.isEmpty() || _checking.value) return
        _checking.value = true
        scope.launch {
            try {
                _status.value = "Проверяем доступные записи…"
                val catalog = withContext(Dispatchers.IO) { saynex.catalogForSave() }
                if (saynex.permission.value != authorization) return@launch
                if (catalog == null) { _status.value = "Список пока недоступен"; return@launch }
                val plan = offlinePlan(candidates, _done.value.keys, _pending.value.map { it.id }.toSet()) { id ->
                    // Metadata-only eligibility, never expand/fetch an entire list of audio URLs.
                    catalog.media[id]?.downloadAllowed == true
                }
                if (plan.eligible.isEmpty()) { _status.value = "Нет новых доступных записей"; return@launch }
                _failed.value -= plan.eligible.map { it.id }.toSet()
                _pending.value += plan.eligible
                save(); kick()
            } finally { _checking.value = false }
        }
    }
    fun remove(ids: Collection<String>) {
        val gone = ids.toSet()
        if (activeId?.let { it in gone } == true) activeCall?.cancel()
        _pending.value = _pending.value.filterNot { it.id in gone }
        _failed.value -= gone
        val removed = _done.value.filterKeys { it in gone }
        publish(_done.value - gone); save()
        scope.launch(disk) { removed.values.forEach { savedFile(it.file)?.delete() } }
    }
    fun clear() = remove(_done.value.keys + _pending.value.map { it.id } + _failed.value)

    fun kick() {
        if (job?.isActive == true || _pending.value.isEmpty()) return
        job = scope.launch {
            while (true) {
                val track = _pending.value.firstOrNull() ?: break
                if (!saynex.permission.value.enabled) break
                if (connectivity.activeNetwork == null) { _status.value = "Нет сети"; return@launch }
                if (settings.downloadOnWifiOnly.value && connectivity.isActiveNetworkMetered) { _status.value = "Ждём Wi-Fi"; return@launch }
                _status.value = "Скачивание…"
                var savedSuccessfully = false
                try {
                    activeId = track.id
                    val result = withContext(Dispatchers.IO) { download(track) }
                    if (result != null) {
                        val (permit, entry, part) = result
                        try {
                            // Wait for due metadata on IO. finishSave makes the final fresh check
                            // under the same lock that changes authorization; no stale commit.
                            val freshGrant = withContext(Dispatchers.IO) { saynex.recheckSave(permit) }
                            val saved = freshGrant && saynex.finishSave(permit) {
                                if (_pending.value.none { it.id == track.id }) false
                                else {
                                    val file = savedFile(entry.file)
                                    if (file != null && !file.exists() && part.renameTo(file)) {
                                        publish(_done.value + (track.id to entry)); true
                                    } else false
                                }
                            }
                            savedSuccessfully = saved
                            _status.value = if (saved) "Сохранено" else "Скачивание отменено: разрешение изменилось"
                        } finally { part.delete() }
                    } else _status.value = "Нет разрешения на офлайн-скачивание"
                } catch (_: IOException) {
                    _status.value = "Скачивание прервано. Проверьте сеть и разрешение."
                } finally { activeCall = null; activeId = null }
                if (savedSuccessfully) _failed.value -= track.id
                else if (saynex.permission.value.enabled && _pending.value.any { it.id == track.id }) _failed.value += track.id
                _pending.value = _pending.value.filterNot { it.id == track.id }; save()
            }
        }
    }

    private data class PendingFile(val permit: SaynexStore.SavePermit, val entry: Downloaded, val part: File)
    private suspend fun download(track: Track): PendingFile? {
        val permit = saynex.savePermit(track.id) ?: return null
        if (_pending.value.none { it.id == track.id }) return null
        val call = saynex.saveCall(permit) ?: return null
        activeCall = call
        val part = try { File.createTempFile("owner-", ".part", dir) } catch (e: IOException) {
            saynex.releaseSaveCall(call); throw e
        }
        var keep = false
        try {
            call.execute().use { response ->
                if (response.code != 200) throw IOException("HTTP ${response.code}")
                val ext = SaynexPolicy.audioExtension(response.header("Content-Type")) ?: throw IOException("Не аудиофайл")
                val body = response.body
                val length = body.contentLength()
                if (length == 0L || length > SaynexPolicy.MAX_AUDIO) throw IOException("Недопустимый размер файла")
                var total = 0L
                body.byteStream().use { source ->
                    part.outputStream().use { out ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            currentCoroutineContext().ensureActive()
                            if (!saynex.saveAllowed(permit) || _pending.value.none { it.id == track.id }) throw IOException("Скачивание отменено")
                            val n = source.read(buffer)
                            if (n < 0) break
                            total += n
                            if (total > SaynexPolicy.MAX_AUDIO) throw IOException("Файл слишком большой")
                            out.write(buffer, 0, n)
                        }
                    }
                }
                if (total <= 0 || length >= 0 && total != length || !part.inputStream().use { SaynexPolicy.audioHeader(ext, it.readNBytes(16)) })
                    throw IOException("Неполный или недопустимый аудиофайл")
                val name = "${track.id}.$ext"
                keep = true
                return PendingFile(permit, Downloaded(track, name, ext, 0, total, ownerReplacement = true), part)
            }
        } finally { saynex.releaseSaveCall(call); if (!keep) part.delete() }
    }
    private fun publish(done: Map<String, Downloaded>) {
        _done.value = done; list.tracks.value = done.values.map { it.track }.reversed()
    }
    private fun save() {
        if (!indexReadable) return
        val index = DownloadIndex(_done.value.values.toList(), _pending.value, true)
        scope.launch(disk) {
            try { writeSnapshot(indexFile, json.encodeToString(DownloadIndex.serializer(), index)) }
            catch (e: IOException) {
                Log.w(TAG, "Не удалось сохранить индекс загрузок", e)
                _status.value = "Не удалось сохранить список загрузок"
            }
        }
    }
}
