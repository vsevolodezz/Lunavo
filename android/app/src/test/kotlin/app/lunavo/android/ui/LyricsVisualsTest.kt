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
            assertTrue(msg, lyricContrast(v.sung, worst) >= 7.5f)
            assertTrue(msg, lyricContrast(v.upcoming, worst) >= 5.75f)
            assertTrue(msg, lyricContrast(v.past, worst) >= 4.5f)
            assertTrue(msg, lyricContrast(v.bar, worst) >= 3f)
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
                assertTrue(msg, lyricContrast(v.past, bg) >= 4.5f)
            }
        }
    }
}
