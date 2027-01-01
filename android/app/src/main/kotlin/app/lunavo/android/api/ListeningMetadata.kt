package app.lunavo.android.api

import java.io.IOException
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.*

internal fun catalogId(value: String): Boolean =
    value.length in 1..32 && value.all { it in '0'..'9' } && value.any { it != '0' }

internal data class HistorySlot(val id: String, val albumId: String, val model: Track?, val denied: Boolean) {
    val key: Pair<String, String> get() = id to albumId
    val reference: String get() = if (albumId.isEmpty()) id else "$id:$albumId"
}

internal object ListeningMetadata {
    private val json = Json { ignoreUnknownKeys = true; coerceInputValues = true }
    private fun array(value: JsonElement?): JsonArray = value as? JsonArray ?: throw IOException("Некорректный ответ Яндекс Музыки")
    fun list(value: JsonElement, key: String): JsonArray = array((value as? JsonObject)?.get(key))
    fun track(value: JsonElement): Track? = try {
        json.decodeFromJsonElement(TrackDto.serializer(), value).toTrack().takeIf {
            catalogId(it.id) && it.title.isNotBlank()
        }
    } catch (_: SerializationException) { null } catch (_: IllegalArgumentException) { null }
    fun artist(value: JsonElement): Artist? = try {
        json.decodeFromJsonElement(ArtistDto.serializer(), value).toArtist().takeIf {
            catalogId(it.id) && it.name.isNotBlank()
        }
    } catch (_: SerializationException) { null } catch (_: IllegalArgumentException) { null }

    /** A model for a qualified history occurrence must actually identify that album.
     * An explicit unavailable model is also scoped to that exact identity. */
    fun historyModel(value: JsonElement?, id: String, albumId: String): Pair<Track?, Boolean> {
        val raw = value as? JsonObject ?: return null to false
        fun string(obj: JsonObject, key: String) = (obj[key] as? JsonPrimitive)?.contentOrNull
        val rawId = string(raw, "id") ?: return null to false
        if (rawId.substringBefore(':') != id) return null to false
        val embedded = rawId.substringAfter(':', "")
        val explicit = string(raw, "albumId").orEmpty()
        if ((':' in rawId && !catalogId(embedded)) || (explicit.isNotEmpty() && !catalogId(explicit)) ||
            (embedded.isNotEmpty() && explicit.isNotEmpty() && embedded != explicit)) return null to false
        val scopedAlbum = embedded.ifEmpty { explicit }
        val albums = (raw["albums"] as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
        if (albumId.isNotEmpty() && (if (scopedAlbum.isNotEmpty()) scopedAlbum != albumId else albums.none { string(it,"id") == albumId }))
            return null to false
        if (raw["available"]?.let { it != JsonPrimitive(true) && it != JsonPrimitive(false) } == true) return null to false
        if (raw["available"] == JsonPrimitive(false)) return null to true
        val dto = try { json.decodeFromJsonElement(TrackDto.serializer(), raw) }
            catch (_: SerializationException) { return null to false } catch (_: IllegalArgumentException) { return null to false }
        if (dto.title.isBlank()) return null to false
        val wanted = albumId.ifEmpty { scopedAlbum }
        val model = dto.toTrack().copy(id=id)
        if (wanted.isEmpty()) return model to false
        val album = dto.albums.firstOrNull { it.id == wanted }
        return model.copy(albumId=wanted, album=album?.title.orEmpty(), coverUri=dto.coverUri.ifEmpty { album?.coverUri.orEmpty() }) to false
    }

    fun history(value: JsonElement): List<HistorySlot> {
        val root = value as? JsonObject ?: throw IOException("Нет истории")
        val tabs = root["historyTabs"]?.takeUnless { it is JsonNull }?.let(::array)
        val rows = mutableListOf<JsonElement>()
        fun add(values: JsonArray) { rows.addAll(values.take(500 - rows.size)) }
        tabs?.forEach { tab ->
            if (rows.size >= 500) return@forEach
            val obj = tab as? JsonObject ?: throw IOException("Некорректная история")
            val direct = obj["tracks"]?.takeUnless { it is JsonNull }?.let(::array)
            if (!direct.isNullOrEmpty()) add(direct)
            else obj["items"]?.takeUnless { it is JsonNull }?.let(::array)?.forEach { item ->
                val group = item as? JsonObject ?: throw IOException("Некорректная история")
                group["tracks"]?.takeUnless { it is JsonNull }?.let { add(array(it)) }
            }
        }
        if (rows.isEmpty() && (root.containsKey("historyTracks") || tabs == null)) add(array(root["historyTracks"]))
        var trackEntries = 0
        val parsed = rows.mapNotNull { item ->
            val obj = item as? JsonObject
            if (obj == null) { trackEntries++; return@mapNotNull null }
            if ((obj["type"] as? JsonPrimitive)?.content?.let { it != "track" } == true) return@mapNotNull null
            trackEntries++
            val data = obj["data"] as? JsonObject ?: return@mapNotNull null
            val model = data["fullModel"]?.let(::track)
            val explicitId = (data["itemId"] as? JsonObject)?.get("trackId")
            val id = if (explicitId != null) (explicitId as? JsonPrimitive)?.content else model?.id
            if (id == null || !catalogId(id)) return@mapNotNull null
            val albumId = ((data["itemId"] as? JsonObject)?.get("albumId") as? JsonPrimitive)?.content?.takeIf(::catalogId).orEmpty()
            val rawModel = data["fullModel"] as? JsonObject
            val (matching, denied) = historyModel(rawModel, id, albumId)
            HistorySlot(id, albumId, matching, denied)
        }
        if (parsed.isEmpty() && trackEntries > 0) throw IOException("Не удалось прочитать историю")
        return parsed
    }

    /** Track like/dislike mutations use the server library revision, never an arbitrary result. */
    fun requireTrackPreferenceAck(body: String) {
        val root = try { json.parseToJsonElement(body) as? JsonObject } catch (_: SerializationException) { null }
            ?: throw IOException("Не удалось подтвердить изменение отметки")
        val result = (root["result"] ?: root) as? JsonObject ?: throw IOException("Не удалось подтвердить изменение отметки")
        val revision = (result["revision"] as? JsonPrimitive)?.contentOrNull
        if (revision.isNullOrEmpty() || revision.any { it !in '0'..'9' } || revision.toULongOrNull() == null)
            throw IOException("Не удалось подтвердить изменение отметки")
        requireAck(body)
    }

    fun requireAck(body: String) {
        if (body.isBlank()) return
        val root = try { json.parseToJsonElement(body) } catch (_: SerializationException) { throw IOException("Неверный ответ Яндекса") }
        val result = (root as? JsonObject)?.get("result")
        fun failed(value: JsonElement?): Boolean = when (value) {
            is JsonObject -> value["error"]?.let { it !is JsonNull && it != JsonPrimitive(false) } == true ||
                value["success"] == JsonPrimitive(false) || value["ok"] == JsonPrimitive(false)
            is JsonPrimitive -> value.content.lowercase() in setOf("false", "error", "failed", "failure", "denied")
            else -> false
        }
        if (failed(root) || failed(result)) throw IOException("Яндекс не принял событие")
    }
}
