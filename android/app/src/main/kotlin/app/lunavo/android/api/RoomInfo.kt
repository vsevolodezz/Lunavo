package app.lunavo.android.api

import kotlinx.serialization.json.*

internal fun validRotorSessionId(value: String): Boolean =
    value.length in 1..512 && value != "." && value != ".." && value.all { it.isLetterOrDigit() || it in "_-.+:=~" }

internal data class RoomInfo(val id: String, val name: String, val seeds: List<String>?,
    val draft: Boolean, val ownDraftInvite: RoomInvite?, val receiptAllowed: Boolean) {
    companion object {
        internal fun validId(s: String) = s.length in 1..160 && s != "." && s != ".." && s.all { it.isLetterOrDigit() || it in "_-." }
        fun parse(value: JsonElement, uid: String): RoomInfo? {
            val obj = value as? JsonObject ?: return null
            fun JsonObject.str(k: String) = (get(k) as? JsonPrimitive)?.contentOrNull
            val draft = obj.str("status") == "DRAFT"
            val id = obj.str("id") ?: return null
            val draftLink = if (draft && (obj["id"] as? JsonPrimitive)?.isString == true) RoomInvite.forRoomId(id) else null
            if (!validId(id) && draftLink == null) return null
            val members = obj["members"]
            val all = (members as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
            fun matching(member: JsonObject) = member.str("uid") == uid
            val malformed = (members != null && members !is JsonNull && members !is JsonArray) ||
                (members is JsonArray && (all.size != members.size || all.any { !catalogId(it.str("uid").orEmpty()) }))
            val user = all.filter(::matching).ifEmpty { listOfNotNull((obj["owner"] as? JsonObject)?.takeIf(::matching)) }
            val active = !malformed && catalogId(uid) && user.isNotEmpty() && user.all { it.str("status") == "ACTIVE" }
            val wave = obj["wave"] as? JsonObject
            val seeds = (wave?.get("seeds") as? JsonArray)?.map { (it as? JsonPrimitive)?.contentOrNull.orEmpty() }
                ?.takeIf { it.isNotEmpty() && it.size <= 100 && it.all { s -> s.length in 1..1024 && s.none { ch -> ch.isWhitespace() || ch.isISOControl() || ch == ',' } } }
            val name = obj.str("name")?.trim()?.takeIf { it.isNotBlank() && it != id && it.none(Char::isISOControl) }
                ?.take(160) ?: "Совместная волна"
            val owner = obj["owner"] as? JsonObject
            val receiptAllowed = draft && !malformed && catalogId(uid) &&
                (obj["owner"] == null || obj["owner"] is JsonNull || owner?.str("uid") == uid) &&
                owner?.str("status") in setOf(null, "ACTIVE") && user.all { it.str("status") in setOf(null, "ACTIVE") }
            return RoomInfo(id, name, seeds.takeIf { active && obj.str("status") == "ENABLED" }, draft,
                draftLink.takeIf { receiptAllowed && owner?.str("uid") == uid }, receiptAllowed)
        }
    }
}
