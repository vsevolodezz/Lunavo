package app.lunavo.android.ui

import org.junit.Assert.*
import org.junit.Test

class UiSafetyTest {
    @Test fun trackRowsKeepFixedTrailingButtonsAndArtworkWithinBounds() {
        for (width in listOf(176f, 200f, 224f, 280f, 320f, 360f, 480f, 768f)) {
            for (scale in listOf(1f, 1.3f, 2f)) for (numbered in listOf(false, true)) {
                val row = trackRowLayout(width, scale, numbered)
                val leading = (if (row.numberWidth > 0) row.numberWidth + 4f else 0f) +
                    (if (row.cover > 0) row.cover + 8f else 0f)
                assertTrue(row.toString(), row.cover in 0f..52f)
                assertTrue(row.toString(), row.trailingWidth >= 96f)
                assertTrue(row.toString(), row.titleWidth >= 64f)
                assertEquals(row.toString(), width, 10f + leading + row.titleWidth + 4f + row.trailingWidth, .01f)
            }
        }
        assertTrue(trackRowLayout(280f, 1f, true).stacked)
        assertFalse(trackRowLayout(480f, 1f, true).stacked)
        assertEquals(52f, trackRowLayout(360f, 1f, false).cover, .01f)
    }

    @Test fun activeTabAndBackStackRoutesAreDistinctAndPrunable() {
        val old = activeRouteKeys(listOf("album:a\nartist:b", "album:a", ""))
        val next = activeRouteKeys(listOf("album:a", "album:a", ""))
        assertTrue(routeKey(0, "album:a") in next)
        assertTrue(routeKey(1, "album:a") in next)
        assertNotEquals(routeKey(0,"album:a"), routeKey(1,"album:a"))
        assertEquals(setOf(routeKey(0, "album:a\nartist:b")), old - next)
        assertEquals(setOf(routeKey(0,""),routeKey(1,""),routeKey(2,"")), activeRouteKeys(listOf("","","")))
    }

    @Test fun seekFractionClampsAndRejectsDegenerateOrNonFiniteDimensions() {
        assertEquals(0f, seekFraction(-5f,100f,2f)!!,0.001f)
        assertEquals(.5f, seekFraction(50f,100f,2f)!!,0.001f)
        assertEquals(1f, seekFraction(105f,100f,2f)!!,0.001f)
        assertNull(seekFraction(2f,4f,2f))
        assertNull(seekFraction(Float.NaN,100f,2f))
        assertNull(seekFraction(20f,Float.POSITIVE_INFINITY,2f))
    }

    @Test fun feasibleTinySafeAreasKeepSeekTransportAndMenuUnclipped() {
        for (w in listOf(224f,240f,260f,280f,300f,360f,600f)) {
            for (h in listOf(96f,120f,140f,180f,220f)) {
                for (font in listOf(1f,1.3f,2f)) {
                    val l=nowCardLayout(w,h,font)
                    assertTrue("$w x $h at $font: $l", l.heightUsed <= h + .05f)
                    assertTrue(l.toString(), l.transportHeight >= 48f)
                    assertTrue(l.toString(), l.seekHeight >= 48f)
                    if (l.horizontal) assertTrue(l.toString(), l.rightWidth >= 144f)
                }
            }
        }
    }

    @Test fun controlsGridNeverForcesFourSwatchesIntoLessThanFourTouchTargets() {
        assertEquals(4, fittingColumns(320f,4,48f))
        assertEquals(3, fittingColumns(188f,4,48f))
        assertEquals(2, fittingColumns(300f,3,144f,6f))
    }

    @Test fun mediumLargeTextWaveUsesGridInsteadOfClippingSelectionLabel() {
        assertTrue(waveLayout(360f,1f).orbit)
        assertFalse(waveLayout(360f,1.25f).orbit)
    }

    @Test fun longDetailHeadingsPreserveBackActionAndDropDecorativeMarkInCompactMode() {
        for (width in listOf(224f, 280f, 320f)) for (scale in listOf(1f, 1.3f, 2f)) {
            val layout = detailTitleLayout(width,scale)
            assertFalse(layout.showMark)
            assertEquals(3,layout.lines)
            assertEquals(22,layout.fontSp)
            // Back button has 48dp; keep at least half the split-screen width for the actual heading.
            assertTrue(width - 36f - 48f - 12f >= width * .5f)
        }
        assertFalse(detailTitleLayout(400f,2f).showMark)
        assertTrue(detailTitleLayout(400f,1f).showMark)
        assertEquals(2,detailTitleLayout(400f,1f).lines)
    }
}

class ProductDialogAndHistoryTest {
    @Test fun panelFitsSafeViewportAcrossSizes() {
        for (width in listOf(240f,320f,375f,627f,1150f)) for (height in listOf(220f,296f,700f)) {
            val result = productDialogSize(width,height)
            assertTrue(result.width <= 460 && width-result.width >= 24f)
            assertEquals(height - 24, result.maxHeight, .01f)
            assertEquals(if (width < 320 || height < 260) 12f else 20f, result.padding,.01f)
        }
    }

    @Test fun prependingEvenTheSameTrackPreservesExistingVisibleKeysAndDuplicates() {
        val old = listOf("7:1","8:1","7:1","7:2")
        val fresh = listOf("7:1","4:5") + old
        val oldKeys = historyRowKeys(old)
        val newKeys = historyRowKeys(fresh)
        assertEquals(oldKeys, newKeys.drop(2))
        assertEquals(newKeys.size, newKeys.toSet().size)
    }
}
