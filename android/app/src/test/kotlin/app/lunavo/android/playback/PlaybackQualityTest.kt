package app.lunavo.android.playback

import android.content.SharedPreferences
import java.lang.reflect.Proxy
import org.junit.Assert.*
import org.junit.Test

class PlaybackQualityTest {
    @Test fun losslessDefaultAndLegacyAutoMigrationPreserveExplicitQuality() {
        for ((saved, expected) in listOf(null to "lossless", "auto" to "lossless", "AUTO" to "lossless",
            "lossless" to "lossless", "hq" to "hq", "nq" to "nq")) {
            var persisted = saved
            var edits = 0
            val editor = Proxy.newProxyInstance(SharedPreferences.Editor::class.java.classLoader,
                arrayOf(SharedPreferences.Editor::class.java)) { proxy, method, args ->
                when (method.name) {
                    "putString" -> { assertEquals("quality", args[0]); persisted = args[1] as String; proxy }
                    "apply" -> { edits++; null }
                    else -> error("Unexpected preference write")
                }
            } as SharedPreferences.Editor
            val prefs = Proxy.newProxyInstance(SharedPreferences::class.java.classLoader,
                arrayOf(SharedPreferences::class.java)) { _, method, args ->
                when (method.name) {
                    "getString" -> { assertEquals("quality", args[0]); persisted ?: args[1] }
                    "edit" -> editor
                    else -> error("Unexpected preference read")
                }
            } as SharedPreferences
            assertEquals(expected, PlaybackQuality.read(prefs, "quality"))
            assertEquals(if (saved != null && saved != expected) expected else saved, persisted)
            assertEquals(if (saved != null && saved != expected) 1 else 0, edits)
        }
        assertEquals(listOf("lossless", "hq", "nq"), PlaybackQuality.options)
    }

    @Test fun qualityFallbackRemainsBoundedAndNeverRetriesUnauthorized() {
        assertEquals("lossless", PlaybackQuality.selection("auto"))
        assertEquals("hq", PlaybackQuality.fallback("lossless", unauthorized = false))
        assertEquals("hq", PlaybackQuality.fallback("nq", unauthorized = false))
        assertNull(PlaybackQuality.fallback("hq", unauthorized = false))
        for (quality in PlaybackQuality.options) assertNull(PlaybackQuality.fallback(quality, unauthorized = true))
    }
}
