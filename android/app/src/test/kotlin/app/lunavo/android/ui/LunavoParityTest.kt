package app.lunavo.android.ui

import org.junit.Assert.*
import org.junit.Test

class LunavoParityTest {
    @Test fun feedbackStaysAboveDockNotOverPlayback() {
        assertEquals(72f, lunavoDockHeight(1f), .01f)
        assertEquals(100f, lunavoDockHeight(2f), .01f)
        assertTrue(homeFeedbackInset(2f, true, false, false) >= lunavoDockHeight(2f) + 60f)
        assertEquals(8f, homeFeedbackInset(1f, true, false, true), .01f)
        assertEquals(148f, homeFeedbackInset(1f, true, true, false), .01f)
    }

    @Test fun queueHeaderAndStandaloneRouteKeepActualQueuePosition() {
        assertEquals(0, queueScrollStart(-1, 0, true))
        assertEquals(0, queueScrollStart(-1, 0, false))
        assertEquals(4, queueScrollStart(5, 10, false))
        assertEquals(5, queueScrollStart(5, 10, true))
        assertEquals(2, queueScrollStart(99, 2, true))
    }

    @Test fun fullTitleLeavesRoomForReadableArtistAndFooter() {
        for (font in listOf(1f, 1.5f, 2f)) {
            val l = nowCardLayout(388f, 682f, font)
            assertFalse(l.compactInfo)
            assertTrue(l.infoHeight >= 54f * font)
            assertTrue(l.heightUsed <= 682f)
        }
    }

    @Test fun focusWaitsForIntroAndNeverAdvancesEarlyWhenPaused() {
        val starts = listOf(4f, 9f, 17f)
        fun active(t: Float, playing: Boolean) = focusLyricIndex(starts.size, t, playing, starts::get)
        assertEquals(-1, focusLyricIndex(0, 0f, true) { error("empty") })
        assertEquals(-1, active(0f, true))
        assertEquals(0, active(3.8f, true))
        assertEquals(0, active(8.9f, false))
        assertEquals(1, active(8.9f, true))
        assertEquals(2, active(20f, false))
    }

    @Test fun fullTransportAndReplacementKeepTargetsInsideTheStage() {
        assertFalse(expandedTransport(260f))
        assertTrue(expandedTransport(264f))
        assertFalse(expandedTransport(300f, hasExtra = true))
        for (fs in listOf(1f, 1.5f, 2f)) for ((w,h) in listOf(304f to 380f, 390f to 704f, 900f to 520f)) {
            val ordinary = nowCardLayout(w,h,fs)
            val replaced = nowCardLayout(w,h,fs,replacement = true)
            assertTrue(replaced.heightUsed <= h + .01f)
            if (!ordinary.compactInfo && !replaced.compactInfo) assertTrue(replaced.infoHeight >= ordinary.infoHeight + 20f * fs)
        }
    }
}
