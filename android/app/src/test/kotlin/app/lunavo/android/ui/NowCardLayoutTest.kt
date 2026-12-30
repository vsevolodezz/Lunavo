package app.lunavo.android.ui

import org.junit.Assert.*
import org.junit.Test

class NowCardLayoutTest {
    private fun assertFits(w: Float, h: Float, font: Float = 1f): NowCardLayout {
        val l = nowCardLayout(w,h,font)
        val message = "${w}x${h}, scale=$font: $l"
        assertTrue(message, l.heightUsed <= h + .01f)
        assertTrue(message, l.width <= w + .01f)
        assertTrue(message, l.cover >= 0f && l.cover <= 440f)
        assertTrue(message, l.cover <= l.leftWidth)
        assertTrue(message, l.infoHeight >= 48f)
        assertTrue(message, l.seekHeight >= 48f)
        assertTrue(message, l.transportHeight >= 48f)
        assertTrue(message, l.actionSlots >= 1)
        if (l.horizontal) {
            assertTrue(message, l.leftWidth + l.rightWidth <= w + .01f)
            assertTrue(message, l.leftUsed <= h + .01f)
            assertTrue(message, l.rightUsed <= h + .01f)
        }
        if (l.volume == CardVolume.Inline) assertTrue(message, l.rightWidth >= INLINE_VOLUME_MIN_WIDTH)
        assertEquals(message, l.seekHeight + l.transportHeight + 2f * l.footer.vertical + l.footer.gap, l.footerHeight, .01f)
        assertTrue(message, l.footer.vertical in 0f..8f && l.footer.gap in 0f..4f)
        return l
    }
    @Test fun portraitFitsSmallAndLargeSafeAreas() {
        for (pair in listOf(280f to 320f, 304f to 380f, 328f to 425f, 360f to 530f, 390f to 704f, 768f to 1000f)) {
            val l = assertFits(pair.first,pair.second)
            assertFalse(l.horizontal)
            assertTrue(l.cover > 0f)
        }
    }

    @Test fun landscapeKeepsTouchTargetsAndControlsInBounds() {
        for (pair in listOf(320f to 180f, 472f to 156f, 600f to 220f, 640f to 180f, 800f to 280f, 1024f to 590f)) {
            val l = assertFits(pair.first,pair.second)
            assertTrue(l.horizontal)
            assertTrue(l.cover > 0f)
        }
    }

    @Test fun largeFontScaleReservesInfoAndTimeRows() {
        assertFits(320f,320f,2f)
        assertFits(600f,220f,2f)
        assertFits(390f,650f,2f)
    }

    @Test fun compactSplitWindowPreservesActionAndPlaybackTargets() {
        assertTrue(assertFits(280f,185f).actionsOnInfo)
        assertTrue(assertFits(280f,200f,2f).actionsOnInfo)
        assertFits(600f,140f)
        assertFits(440f,120f)
    }

    @Test fun regularPortraitFooterHasBalancedInsetsAndGivesUpArtworkFirst() {
        for (font in listOf(1f, 1.3f, 2f)) {
            val layout = assertFits(360f, 580f, font)
            assertEquals(8f, layout.footer.vertical, .01f)
            assertEquals(4f, layout.footer.gap, .01f)
            assertTrue(layout.seekHeight >= 48f + 20f * font)
            assertTrue(layout.cover > 0f)
        }
    }

    @Test fun panelFitsThreeOrFourTouchTargetsInNarrowWindows() {
        for (extra in listOf(false, true)) {
            val minimum = if (extra) 192 else 144
            for (width in minimum..520) for (height in listOf(48f, 56f, 64f)) {
                val inset = footerHorizontalInset(width.toFloat(), extra)
                val inner = width - 2f * inset
                val play = transportButtonSize(inner, height, extra)
                assertTrue(play in 48f..height)
                assertTrue(play + (if (extra) 144f else 96f) <= inner + .01f)
                assertTrue(play - 8f < play)
            }
        }
    }

    @Test fun narrowHeightShrinksPanelDecorationButNeverTouchTargets() {
        for (height in 96..116) {
            val footer = footerSpacing(height.toFloat(), 48f, 48f)
            assertTrue(96f + footer.total <= height + .01f)
            assertTrue(footer.vertical >= 0f && footer.gap >= 0f)
        }
        assertEquals(0f, footerSpacing(96f, 48f, 48f).total, .01f)
    }

    @Test fun perimeterMovesClockwiseAndWrapsWithoutJumping() {
        fun approx(actual: Pair<Float,Float>, expected: Pair<Float,Float>) {
            assertEquals(expected.first,actual.first,.001f)
            assertEquals(expected.second,actual.second,.001f)
        }
        approx(coverPerimeterPoint(100f,20f,0f),20f to 0f)
        approx(coverPerimeterPoint(100f,20f,.25f),100f to 20f)
        approx(coverPerimeterPoint(100f,20f,.5f),80f to 100f)
        approx(coverPerimeterPoint(100f,20f,.75f),0f to 80f)
        approx(coverPerimeterPoint(100f,20f,1f),20f to 0f)
        approx(coverPerimeterPoint(100f,20f,-.25f),0f to 80f)
        for (step in 0..1000) {
            val (x,y) = coverPerimeterPoint(100f,20f,step/1000f)
            assertTrue(x in -.001f..100.001f && y in -.001f..100.001f)
        }
    }
}
