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
}
