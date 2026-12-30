package app.lunavo.android.ui

import org.junit.Assert.*
import org.junit.Test

class WaveLayoutTest {
    @Test fun diagonalSatellitesFitAndDoNotObscureCenter() {
        for (width in listOf(284f, 304f, 324f, 356f, 390f, 600f, 1024f)) {
            val l = waveLayout(width)
            assertTrue("layout for $width", l.orbit)
            assertTrue(l.width <= width)
            assertTrue(l.height <= 340f)
            assertTrue(l.offset + l.satelliteW / 2f <= l.width / 2f)
            assertTrue(l.offset + l.satelliteH / 2f <= l.height / 2f)
            assertTrue(l.offset - l.satelliteH / 2f >= l.core / 2f)
            assertTrue(l.core >= 72f)
        }
    }

    @Test fun narrowAndLargeTypeSwitchToGrid() {
        assertFalse(waveLayout(220f).orbit)
        assertFalse(waveLayout(320f, 2f).orbit)
        assertFalse(waveLayout(0f).orbit)
    }
}
