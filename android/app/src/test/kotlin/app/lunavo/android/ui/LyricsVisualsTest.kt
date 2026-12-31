package app.lunavo.android.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import org.junit.Assert.*
import org.junit.Test

class LyricsVisualsTest {
    @Test fun rolesStayDistinctAndReadableOnAnyCoverAndMaterialVariant() {
        val seeds = listOf(0xff6750a4, 0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffff00,
            0xff00ffff, 0xffff00ff, 0xff000000, 0xffffffff, 0xff777777, 0xfffe8b43, 0xff2e455a)
        for ((variant, _) in SCHEME_VARIANTS) for (dark in listOf(false, true)) for (seed in seeds) {
            val colors = schemeFor(seed.toInt(), dark, variant).colors
            val v = lyricsVisuals(colors, dark)
            val worstCover = if (dark) Color.White else Color.Black
            val worst = colors.surface.copy(alpha = v.veil).compositeOver(worstCover)
            val msg = "$variant dark=$dark seed=${seed.toString(16)}"
            assertTrue(msg, v.veil in (if (dark) .78f else .72f)..1f)
            assertTrue(msg, lyricContrast(v.active, worst) >= 8.0f)
            assertTrue(msg, lyricContrast(v.currentWord, worst) >= 7f)
            assertTrue(msg, lyricContrast(v.upcoming, worst) >= 5.75f)
            assertTrue(msg, lyricContrast(v.past, worst) >= 4.5f)
            assertTrue(msg, lyricContrast(v.bar, worst) >= 3f)
            assertNotEquals(msg, v.active, v.currentWord)
            assertNotEquals(msg, v.upcoming, v.currentWord)
            assertTrue(msg, lyricContrast(v.currentWord, worst) > lyricContrast(v.upcoming, worst) + .75f)
            assertTrue(msg, lyricContrast(v.active, worst) > lyricContrast(v.upcoming, worst) + 1f)
            assertTrue(msg, lyricContrast(v.upcoming, worst) > lyricContrast(v.past, worst) + 1f)
            assertEquals(1f, v.active.alpha, 0f)
            assertEquals(1f, v.past.alpha, 0f)
            assertEquals(1f, v.upcoming.alpha, 0f)
            // Test colored and extreme cover pixels throughout the top-to-bottom veil.
            for (cover in seeds) for (opacity in listOf(v.veil, .98f, 1f).filter { it >= v.veil }) {
                val bg = colors.surface.copy(alpha = opacity).compositeOver(Color(cover.toInt()))
                assertTrue(msg, lyricContrast(v.active, bg) >= 7f)
                assertTrue(msg, lyricContrast(v.upcoming, bg) >= 5.75f)
                assertTrue(msg, lyricContrast(v.currentWord, bg) >= 7f)
                assertTrue(msg, lyricContrast(v.past, bg) >= 4.5f)
            }
        }
    }

    @Test fun defaultVioletWordKeepsTheActualAccentRatherThanGrey() {
        val scheme = schemeFor(app.lunavo.android.data.BRAND_ARGB, true, "content")
        val v = lyricsVisuals(scheme.colors, true)
        val bg = scheme.colors.surface.copy(alpha = v.veil).compositeOver(Color.White)
        assertEquals(scheme.colors.primary, v.currentWord)
        assertTrue(lyricContrast(v.currentWord, bg) >= 7.25f)
        assertTrue(v.veil < .95f)
        println("Default violet: veil=${v.veil}, current=${v.currentWord}, complete=${v.active}, upcoming=${v.upcoming}; actual solid background contrast=${lyricContrast(v.currentWord, scheme.colors.surface)}")
    }

    @Test fun wordProgressWithRealTimingsAndSeeks() {
        val starts = floatArrayOf(1f, 1.8f, 4f)
        val ends = floatArrayOf(1.7f, 3.2f, 4.5f)
        fun at(t: Float) = starts.indices.map { lyricWordPhase(t, starts[it], ends[it]) }
        val u = LyricWordPhase.Upcoming
        val c = LyricWordPhase.Current
        val d = LyricWordPhase.Completed
        assertEquals(listOf(u,u,u), at(.95f))
        assertEquals(listOf(c,u,u), at(1f))
        assertEquals(listOf(d,u,u), at(1.7f))
        assertEquals(listOf(d,c,u), at(2.5f))
        assertEquals(listOf(d,d,c), at(4f))
        assertEquals(listOf(d,d,d), at(4.5f))
        assertEquals(listOf(c,u,u), at(1.1f)) // paused or backward seek
    }
}
