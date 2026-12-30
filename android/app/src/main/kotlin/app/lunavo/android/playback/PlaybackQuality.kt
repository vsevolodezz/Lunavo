package app.lunavo.android.playback

import android.content.SharedPreferences

internal object PlaybackQuality {
    const val DEFAULT = "lossless"
    val options = listOf(DEFAULT, "hq", "nq")

    fun selection(saved: String?): String = saved?.takeIf { it in options } ?: DEFAULT

    fun read(prefs: SharedPreferences, key: String): String {
        val saved = prefs.getString(key, null)
        return selection(saved).also { normalized ->
            if (saved != null && saved != normalized) prefs.edit().putString(key, normalized).apply()
        }
    }

    fun fallback(requested: String, unauthorized: Boolean): String? =
        if (requested == "hq" || unauthorized) null else "hq"
}
