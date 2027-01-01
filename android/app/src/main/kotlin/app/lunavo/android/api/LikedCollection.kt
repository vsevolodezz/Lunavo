package app.lunavo.android.api

import java.io.IOException
import kotlinx.serialization.Serializable
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.*

/** References are authoritative, including duplicate occurrences and unresolved slots. The empty
 * string is a local marker for a malformed slot: never sent to the server or shown in the UI. */
@Serializable
internal data class LikedCollection(
    val refs: List<String> = emptyList(),
    val models: Map<String, Track> = emptyMap(),
    val hiddenDenied: Set<String> = emptySet(),
) {
    fun tracks() = refs.mapNotNull(models::get)
    fun missingCounts() = refs.count { it !in models && it !in hiddenDenied } to refs.count { it in hiddenDenied }
    fun keyFor(track: Track): String = when {
        track.fullId in refs -> track.fullId
        track.id in refs -> track.id
        else -> track.fullId
    }
    fun changed(key: String, track: Track, liked: Boolean): LikedCollection = if (liked) {
        if (key in refs) this else copy(refs = listOf(key) + refs, models = models + (key to track))
    } else copy(refs = refs.filterNot { it == key }, models = models - key, hiddenDenied = hiddenDenied - key)

    companion object {
        private val json = Json { ignoreUnknownKeys = true; coerceInputValues = true }
        private fun atom(s: String) = s.length in 1..160 && s.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' || it == '_' } && s != "null"
        internal fun validReference(value: String): Boolean = value.split(':').let { it.size <= 2 && it.all(::atom) }
        private fun id(obj: JsonObject, key: String) = (obj[key] as? JsonPrimitive)?.takeIf { it.isString || it.longOrNull != null }?.contentOrNull
        private fun ref(row: JsonElement): String {
            val obj = row as? JsonObject ?: return ""
            val id = id(obj,"id") ?: return ""
            val base = id.substringBefore(':'); val embedded = id.substringAfter(':', "")
            val hasAlbum = obj["albumId"]?.let { it !is JsonNull } == true
            val album = if (hasAlbum) id(obj,"albumId") ?: return "" else null
            if (!atom(base) || (':' in id && !atom(embedded)) || (album != null && !atom(album)) ||
                (album != null && embedded.isNotEmpty() && embedded != album)) return ""
            val chosen = album ?: embedded
            return if (chosen.isEmpty()) base else "$base:$chosen"
        }
        fun references(result: JsonElement): List<String> {
            val library = (result as? JsonObject)?.get("library") as? JsonObject
            val tracks = library?.get("tracks") as? JsonArray ?: throw IOException("Не удалось прочитать список любимых треков")
            return tracks.map(::ref)
        }
        fun fromLegacy(tracks: List<Track>) = LikedCollection(tracks.map { it.fullId }, tracks.associateBy { it.fullId })

        /** Exactly one extra logical lookup per unresolved ID, at most two batches of 50 per refresh.
         * Never downgrade an album-qualified reference to a bare lookup or use an unrelated row. */
        suspend fun hydrate(refs: List<String>, fetch: suspend (List<String>) -> JsonArray): LikedCollection {
            val models = mutableMapOf<String,Track>(); val denied = mutableSetOf<String>()
            suspend fun load(batch: List<String>) {
                val byBase = batch.groupBy { it.substringBefore(':') }
                for (value in fetch(batch)) {
                    val obj = value as? JsonObject ?: continue
                    val rawId = id(obj,"id") ?: continue
                    val base = rawId.substringBefore(':'); val embedded = rawId.substringAfter(':', "")
                    if (':' in rawId && !atom(embedded)) continue
                    val explicitAlbum = if (obj["albumId"]?.let { it !is JsonNull } == true)
                        id(obj, "albumId")?.takeIf(::atom) ?: continue else ""
                    if (explicitAlbum.isNotEmpty() && embedded.isNotEmpty() && explicitAlbum != embedded) continue
                    val scopedAlbum = embedded.ifEmpty { explicitAlbum }
                    val keys = byBase[base] ?: continue
                    if (obj["available"]?.let { it != JsonPrimitive(true) && it != JsonPrimitive(false) } == true) continue
                    val blocked = obj["available"] == JsonPrimitive(false)
                    val rawAlbums = (obj["albums"] as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
                    val dto = try { json.decodeFromJsonElement(TrackDto.serializer(), value) }
                        catch (_: SerializationException) { null } catch (_: IllegalArgumentException) { null }
                    for (key in keys) {
                        val album = key.substringAfter(':', "")
                        if (album.isNotEmpty() && (if (scopedAlbum.isNotEmpty()) scopedAlbum != album else rawAlbums.none { id(it,"id") == album })) continue
                        val chosen = album.ifEmpty { scopedAlbum }
                        val model = dto?.takeIf { it.title.isNotBlank() }?.let {
                            val al = it.albums.firstOrNull { a -> a.id == chosen }
                            val t = it.toTrack(); if (chosen.isEmpty()) t.copy(id=base) else t.copy(id=base, albumId=chosen,
                                album=al?.title.orEmpty(), coverUri=it.coverUri.ifEmpty { al?.coverUri.orEmpty() })
                        }
                        // A positive availability flag must not revive an expressly denied edition.
                        if (blocked) {
                            denied += key
                            if (model != null) models[key] = model else if (models[key]?.available == true) models.remove(key)
                        } else if (key !in denied && model != null) models.putIfAbsent(key, model)
                    }
                }
            }
            val ids = refs.filter(String::isNotEmpty).distinct()
            var hadResponse = false
            var failure: IOException? = null
            suspend fun tryBatch(batch: List<String>): Boolean = try {
                load(batch); hadResponse = true; true
            } catch (e: IOException) {
                if (e is ApiException && e.status in setOf(401, 403)) throw e
                failure = e; false
            }
            // Stop the primary sweep after a transport failure rather than stalling on every batch.
            // Keep successful earlier rows; a wholly failed fetch must not replace the offline copy.
            for (batch in ids.chunked(100)) if (!tryBatch(batch)) break
            for (batch in ids.filter { it !in models && it !in denied }.take(100).chunked(50)) tryBatch(batch)
            if (!hadResponse) failure?.let { throw it }
            return LikedCollection(refs, models, denied - models.keys)
        }
    }
}
