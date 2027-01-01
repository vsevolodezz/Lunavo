package app.lunavo.android.data

import app.lunavo.android.api.Track
import app.lunavo.android.api.RotorBatch

/** Rotor may return one song on several albums. Exclude its canonical track ID locally,
 * while retaining album-qualified IDs for the API queue and bounding recent history. */
internal class WaveHistory(private val limit: Int = 60) {
    private val recent = linkedMapOf<String, String>()

    fun clear() = recent.clear()

    /** The cloud list is newest first. Keep current-session occurrences as the newer fallback. */
    fun mergeCloud(ids: List<String>) {
        val session = recent.values.toList()
        recent.clear()
        for (full in ids.take(limit).asReversed() + session) {
            val id = full.substringBefore(':')
            if (!app.lunavo.android.api.catalogId(id)) continue
            recent.remove(id); recent[id] = full
        }
        while (recent.size > limit) recent.remove(recent.keys.first())
    }

    fun remember(tracks: List<Track>) {
        for (track in tracks) {
            val id = canonical(track)
            if (id.isEmpty()) continue
            recent.remove(id)
            recent[id] = track.fullId
        }
        while (recent.size > limit) recent.remove(recent.keys.first())
    }

    fun select(tracks: List<Track>, queued: List<Track>): List<Track> {
        val seen = recent.keys.toMutableSet()
        queued.mapTo(seen, ::canonical)
        return tracks.filter { it.available && canonical(it).isNotEmpty() && seen.add(canonical(it)) }
    }

    fun requestQueue(queued: List<Track>, rejected: List<Track>): List<String> =
        (recent.values + (queued + rejected).filter { canonical(it).isNotEmpty() }.map { it.fullId })
            .asReversed().distinct().take(limit).asReversed()

    /** Return a playable batch or stop after three attempts; a stale response cannot change history. */
    suspend fun fetchUnique(
        initialSession: String,
        active: () -> Boolean,
        queued: () -> List<Track>,
        request: suspend (String, List<String>) -> RotorBatch,
    ): RotorBatch? {
        var sid = initialSession
        val rejected = ArrayList<Track>()
        repeat(3) {
            if (!active()) return null
            val batch = request(sid, requestQueue(queued(), rejected))
            if (!active()) return null
            val resolvedSid = batch.sessionId.ifEmpty { sid }
            val fresh = select(batch.tracks, queued())
            if (!batch.unknownSession && resolvedSid.isNotEmpty() && fresh.isNotEmpty()) {
                return RotorBatch(resolvedSid, batch.batchId, fresh, false)
            }
            rejected += batch.tracks
            sid = ""
        }
        return null
    }

    private fun canonical(track: Track): String = track.id.substringBefore(':').trim()
}
