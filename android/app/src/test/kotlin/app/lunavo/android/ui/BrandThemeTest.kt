package app.lunavo.android.ui

import androidx.compose.ui.graphics.toArgb
import app.lunavo.android.data.BRAND_ARGB
import app.lunavo.android.data.DEFAULT_ACCENT_FROM_COVER
import app.lunavo.android.data.DEFAULT_SCHEME_VARIANT
import app.lunavo.android.data.DEFAULT_THEME_SEED
import app.lunavo.android.data.themeSeed
import com.materialkolor.hct.Hct
import com.materialkolor.score.Score
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import org.junit.Assert.*
import org.junit.Test

class BrandThemeTest {
    @Test fun exactPurpleFixedDefaultAndExplicitExistingChoices() {
        assertEquals("#9C4DFF", DEFAULT_THEME_SEED)
        assertFalse(DEFAULT_ACCENT_FROM_COVER)
        assertEquals(0xFF9C4DFF.toInt(), themeSeed(DEFAULT_THEME_SEED, DEFAULT_ACCENT_FROM_COVER, 0xFFFFCC00.toInt()))
        assertEquals(BRAND_ARGB, themeSeed("invalid", false, null))
        assertEquals(0xFFFFCC00.toInt(), themeSeed("#FFCC00", false, null))
        assertEquals(0xFFFF6D00.toInt(), themeSeed(DEFAULT_THEME_SEED, true, 0xFFFF6D00.toInt()))
        assertEquals(BRAND_ARGB, themeSeed(DEFAULT_THEME_SEED, true, null))
        assertEquals(BRAND_ARGB, Score.score(emptyMap(), 1, BRAND_ARGB, true).first())
    }

    @Test fun brandRolePaletteReadableAndPurpleInBothAppearances() {
        val wanted = Hct.fromInt(BRAND_ARGB).hue
        for (dark in listOf(false, true)) {
            val scheme = schemeFor(BRAND_ARGB, dark, DEFAULT_SCHEME_VARIANT).colors
            fun hueDistance(a: Double, b: Double): Double = min(abs(a - b), 360.0 - abs(a - b))
            assertTrue(hueDistance(Hct.fromInt(scheme.primary.toArgb()).hue, wanted) < 25.0)
            assertTrue(contrast(scheme.primary.toArgb(), scheme.onPrimary.toArgb()) >= 4.5)
            assertTrue(contrast(scheme.surface.toArgb(), scheme.onSurface.toArgb()) >= 4.5)
        }
    }

    private fun contrast(a: Int, b: Int): Double {
        fun luminance(v: Int): Double {
            fun channel(shift: Int): Double {
                val n = ((v ushr shift) and 255) / 255.0
                return if (n <= .04045) n / 12.92 else ((n + .055) / 1.055).pow(2.4)
            }
            return .2126 * channel(16) + .7152 * channel(8) + .0722 * channel(0)
        }
        val l1 = luminance(a); val l2 = luminance(b)
        return (max(l1,l2) + .05) / (min(l1,l2) + .05)
    }
}
