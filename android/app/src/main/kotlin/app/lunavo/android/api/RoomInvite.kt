package app.lunavo.android.api

import kotlinx.serialization.json.*

/** Yandex Music's Collection → Multivibes create/copy flow (web v4.1880.2).
 * Creation returns a room, not an invitation URL. The public invite is /multivibe/:roomId.
 * Do not paste arbitrary URL fields, room names or the collection page itself.
 */
internal class RoomInvite private constructor(val roomId: String, private val url: String) {
    enum class Copy { COPIED, RETRY, STALE }

    fun copy(current: Boolean, foreground: Boolean, write: (String) -> Unit): Copy {
        if (!current) return Copy.STALE
        if (!foreground) return Copy.RETRY
        return try { write(url); Copy.COPIED } catch (_: RuntimeException) { Copy.RETRY }
    }

    companion object {
        private const val HEX = "0123456789ABCDEF"

        fun fromCreate(response: JsonElement): RoomInvite? {
            val envelope = response as? JsonObject ?: return null
            fun JsonObject.hasError() = get("error")?.let { it !is JsonNull && it != JsonPrimitive(false) } == true
            if (envelope.hasError()) return null
            val room = (envelope["result"] as? JsonObject)?.takeUnless { it.hasError() } ?: return null
            val id = (room["id"] as? JsonPrimitive)?.takeIf { it.isString }?.content ?: return null
            return forRoomId(id)
        }

        /** Only called with a confirmed creation or an authenticated current-owner DRAFT. */
        internal fun forRoomId(id: String): RoomInvite? {
            if (id.length !in 1..1024 || id == "." || id == ".." ||
                id.any { it.isWhitespace() || it.isISOControl() || it == '\uFEFF' } ||
                !Charsets.UTF_8.newEncoder().canEncode(id)) return null
            val bytes = id.toByteArray(Charsets.UTF_8)
            if (bytes.size > 1024) return null
            // Match the web client's encodeURIComponent for a single opaque path segment.
            val segment = buildString {
                for (b in bytes) {
                    val n = b.toInt() and 255; val c = n.toChar()
                    if (c in 'a'..'z' || c in 'A'..'Z' || c in '0'..'9' || c in "-_.!~*'()") append(c)
                    else { append('%'); append(HEX[n ushr 4]); append(HEX[n and 15]) }
                }
            }
            return RoomInvite(id, "https://music.yandex.ru/multivibe/$segment")
        }
    }
}
