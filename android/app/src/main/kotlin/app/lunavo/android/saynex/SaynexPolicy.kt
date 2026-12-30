package app.lunavo.android.saynex

import java.net.URI
import java.nio.ByteBuffer
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** Catalog metadata for the owner-authorized file library. Keep literal descriptors; resolve a selected member only. */
internal object SaynexPolicy {
    const val ROOT = "https://s3.spb.sprinthost.ru/s3-1030490/"
    const val MANIFEST = ROOT + "list_v2.json"
    const val MAX_MANIFEST = 16 * 1024 * 1024
    const val MAX_TEXT = 1024 * 1024
    const val MAX_AUDIO = 128L * 1024 * 1024
    const val PERMIT_HEADER = "X-Lunavo-Internal-Permit"
    private const val TEXT_ROOT = ROOT + "lyrics/"
    private const val TEXT_HOST_PATH = "s3.spb.sprinthost.ru/s3-1030490/lyrics/"
    private val idPattern = Regex("[0-9]{1,24}")
    private val pathPart = Regex("[A-Za-z0-9._~-]+")
    private val queryPattern = Regex("(?:[A-Za-z0-9._~=&+/:?@-]|%[0-9A-Fa-f]{2})+")
    private val textQueryPattern = Regex("v=[A-Za-z0-9._~-]{1,64}")
    private val blockedMedia = setOf("m3u8", "m3u", "pls", "xspf", "asx")
    private val textExtensions = setOf("txt", "lrc")
    private val textTypes = setOf("text/plain", "text/lrc", "application/x-lrc", "application/lrc")

    fun validId(id: String) = idPattern.matches(id)
    private fun safePathPart(part: String) = pathPart.matches(part) && part != "." && part != ".."

    /** Exact scheme, host, bucket, safe key. Text additionally restricted to the known lyrics directory. */
    fun objectUrl(raw: String?, text: Boolean = false): String? {
        val key = raw?.takeIf { it.isNotEmpty() && it.length <= 8192 && it.none { c -> c.code !in 33..126 } } ?: return null
        val url = when {
            key.startsWith("https://") -> key
            text && key.startsWith(TEXT_HOST_PATH) -> "https://$key"
            else -> ROOT + key
        }
        if (!url.startsWith(if (text) TEXT_ROOT else ROOT)) return null
        val uri = runCatching { URI(url) }.getOrNull() ?: return null
        if (uri.scheme != "https" || uri.host != "s3.spb.sprinthost.ru" ||
            uri.port != -1 || uri.rawUserInfo != null || uri.rawFragment != null) return null
        val objectKey = uri.rawPath.removePrefix("/s3-1030490/")
        if (objectKey == uri.rawPath || !objectKey.split('/').all(::safePathPart)) return null
        val query = uri.rawQuery
        if (query != null && !(if (text) textQueryPattern else queryPattern).matches(query)) return null
        val ext = objectKey.substringAfterLast('/').substringAfterLast('.', "").lowercase()
        if (text && ext !in textExtensions || !text && ext in blockedMedia) return null
        if (!text && (url.startsWith(TEXT_ROOT) || url.substringBefore('?') == MANIFEST)) return null
        return url
    }

    /** Literal same-library template with one final placeholder, without expressions or arbitrary substitutions. */
    fun validTemplate(pattern: String?): Boolean {
        if (pattern == null || pattern.length > 8192 || !pattern.startsWith(ROOT) || pattern.startsWith(TEXT_ROOT)) return false
        val parts = pattern.removePrefix(ROOT).split('/')
        return parts.lastOrNull() == "%%" && parts.dropLast(1).all(::safePathPart)
    }

    data class Member(val id: String, val literal: String? = null, val template: String? = null,
                      val version: String? = null, val downloadAllowed: Boolean = false) {
        fun audioFor(requested: String): String? {
            if (id != requested || !validId(id)) return null
            if (literal != null) return objectUrl(literal)
            if (!validTemplate(template) || version != null && !validId(version)) return null
            return objectUrl(template!!.removeSuffix("%%") + id + (version?.let { "?v=$it" } ?: ""))
        }
    }
    data class Entry(val audio: String, val downloadAllowed: Boolean)
    data class Catalog(val media: Map<String, Member>, val texts: Map<String, String>) {
        fun entry(id: String): Entry? = media[id]?.let { m -> m.audioFor(id)?.let { Entry(it, m.downloadAllowed) } }
    }

    fun permitId(permit: String?, generation: Long, enabled: Boolean): String? {
        if (!enabled) return null
        val fields = permit?.split(':', limit = 2) ?: return null
        return fields.getOrNull(1)?.takeIf { fields[0].toLongOrNull() == generation && validId(it) }
    }
    fun mediaPermit(url: String, permit: String?, generation: Long, enabled: Boolean, catalog: Catalog?, save: Boolean = false): Boolean {
        val id = permitId(permit, generation, enabled) ?: return false
        val entry = catalog?.entry(id) ?: return false
        return entry.audio == url && (!save || entry.downloadAllowed)
    }
    fun mime(value: String?) = value?.substringBefore(';')?.trim()?.lowercase()
    fun isTextMime(value: String?) = mime(value) in textTypes
    fun audioExtension(value: String?): String? = when (mime(value)) {
        "audio/mpeg" -> "mp3"
        "audio/mp4", "audio/x-m4a" -> "m4a"
        "audio/flac", "audio/x-flac" -> "flac"
        "audio/aac" -> "aac"
        "audio/wav", "audio/x-wav" -> "wav"
        "audio/aiff", "audio/x-aiff" -> "aiff"
        "audio/x-caf" -> "caf"
        else -> null
    }
    fun audioHeader(ext: String, bytes: ByteArray): Boolean {
        fun magic(offset: Int, signature: String) = bytes.size >= offset + signature.length &&
            signature.indices.all { bytes[offset + it].toInt() and 255 == signature[it].code }
        fun sync() = bytes.size >= 2 && bytes[0].toInt() and 255 == 255 && bytes[1].toInt() and 224 == 224
        return when (ext) {
            "mp3" -> magic(0, "ID3") || sync()
            "aac" -> sync()
            "flac" -> magic(0, "fLaC")
            "m4a" -> magic(4, "ftyp")
            "wav" -> magic(0, "RIFF") && magic(8, "WAVE")
            "aiff" -> magic(0, "FORM") && (magic(8, "AIFF") || magic(8, "AIFC"))
            "caf" -> magic(0, "caff")
            else -> false
        }
    }
    fun decodeText(bytes: ByteArray): String? {
        if (bytes.isEmpty() || bytes.size > MAX_TEXT) return null
        val raw = runCatching {
            StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(bytes)).toString()
        }.getOrNull() ?: return null
        return raw.takeIf { text -> text.isNotBlank() && text.none { it.code < 32 && it !in "\r\n\t" || it.code in 127..159 } }
    }

    private fun JsonElement?.obj(): JsonObject? = this as? JsonObject
    private fun JsonElement?.str(): String? = (this as? JsonPrimitive)?.takeIf { it.isString }?.content
    private fun JsonElement?.number(): String? = (this as? JsonPrimitive)?.takeUnless { it.isString }?.content?.takeIf(::validId)
    private fun JsonElement?.array(): List<JsonElement> = (this as? JsonArray).orEmpty()
    private fun JsonElement?.get(key: String) = obj()?.get(key)
    private fun granted(record: JsonElement?, key: String) = record.get(key) == JsonPrimitive(true)
    private fun denied(record: JsonElement?, key: String): Boolean =
        record.get(key)?.let { it != JsonPrimitive(true) } == true ||
            record.get("__fckCensor").get(key)?.let { it != JsonPrimitive(true) } == true
    private fun audio(record: JsonElement?) = objectUrl(record.str() ?: record.get("url").str() ?: record.get("key").str())

    fun parseCatalog(bytes: ByteArray): Catalog? {
        if (bytes.isEmpty() || bytes.size > MAX_MANIFEST) return null
        val manifest = runCatching { Json.parseToJsonElement(bytes.toString(Charsets.UTF_8)).obj() }.getOrNull() ?: return null
        val direct = manifest["tracks"].obj()
        val sources = manifest["sources"] as? JsonArray
        if (direct == null && (sources == null || sources.size > 64)) return null
        var budget = 100_000
        val media = LinkedHashMap<String, Member>()
        val texts = LinkedHashMap<String, String>()
        val deniedMedia = HashSet<String>()
        val deniedDownloads = HashSet<String>()
        val deniedTexts = HashSet<String>()
        fun rights(id: String, vararg records: JsonElement?) {
            if (records.any { denied(it, "playbackAllowed") }) deniedMedia += id
            if (records.any { denied(it, "downloadAllowed") }) deniedDownloads += id
            if (records.any { denied(it, "lyricsAllowed") }) deniedTexts += id
        }
        fun addText(id: String, record: JsonElement?, metadata: Boolean) {
            val raw = if (metadata) record.get("__fckCensor").get("lyrics").str() else record.get("lyrics").str()
            objectUrl(raw, true)?.let { texts.putIfAbsent(id, it) }
        }
        fun directRecords(records: JsonObject?, metadata: JsonObject?, source: JsonElement?, storage: JsonElement?) {
            for ((id, record) in records.orEmpty()) {
                if (!validId(id)) continue
                rights(id, record, metadata?.get(id), source, storage)
                addText(id, record, false)
                val url = audio(record) ?: continue
                media.putIfAbsent(id, Member(id, literal = url, downloadAllowed = granted(record, "downloadAllowed") || granted(storage, "downloadAllowed")))
            }
        }
        // Metadata text follows source order independently of audio storage precedence.
        if (direct != null) {
            if (direct.size > budget) return null
            directRecords(direct, null, manifest, null)
        } else {
            for (source in sources.orEmpty()) {
                val meta = source.get("tracks").obj()
                if (meta != null) {
                    budget -= meta.size; if (budget < 0) return null
                    for ((id, record) in meta) if (validId(id)) { rights(id, record, source); addText(id, record, true) }
                }
                val storages = source.get("tracksStorages").array()
                if (storages.size > 64) return null
                for (storage in storages) {
                    val records = storage.get("tracks").obj().orEmpty()
                    budget -= records.size; if (budget < 0) return null
                    for ((id, record) in records) if (validId(id)) {
                        rights(id, record, meta?.get(id), source, storage); addText(id, record, false)
                    }
                }
            }
            for (source in sources.orEmpty().asReversed()) {
                val meta = source.get("tracks").obj()
                for (storage in source.get("tracksStorages").array()) {
                    val records = storage.get("tracks").obj()
                    val members = storage.get("trackIds").array()
                    budget -= members.size; if (budget < 0) return null
                    directRecords(records, meta, source, storage)
                    val template = storage.get("urlTemplate").str()
                    for (member in members) {
                        val id = (if (member is JsonObject) member["id"].number() else member.number()) ?: continue
                        rights(id, member, meta?.get(id), source, storage)
                        val rawVersion = member.get("v")
                        val version = rawVersion.number()
                        if (!validTemplate(template) || rawVersion != null && version == null) continue
                        media.putIfAbsent(id, Member(id, template = template, version = version,
                            downloadAllowed = granted(member, "downloadAllowed") || granted(storage, "downloadAllowed")))
                    }
                }
            }
        }
        deniedMedia.forEach { media.remove(it) }
        deniedDownloads.forEach { id -> media[id]?.let { media[id] = it.copy(downloadAllowed = false) } }
        deniedTexts.forEach { texts.remove(it) }
        return Catalog(media.toMap(), texts.toMap())
    }
}
