package app.lunavo.android.ui

import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.ContentScale
import org.junit.Assert.*
import org.junit.Test

/** Regression for the centered 247px fallback inside the measured 408px artwork frame.
 * Uses production NowCardLayout and the same Compose ContentScale object the hero draws with. */
class MeasuredFullArtworkCardTest {
    private fun innerSide(card: NowCardLayout, density: Float = 1f): Float =
        (card.cover - 2f * minOf(5f, card.cover / 5f)) * density

    @Test fun smallSquarePreviewFillsTheActualHeroInsteadOfStayingNativeSize() {
        val layout = nowCardLayout(426f, 850f)
        assertFalse(layout.horizontal)
        assertEquals(418f, layout.cover, .01f)
        val frame = innerSide(layout)
        assertEquals(408f, frame, .01f)

        val source = Size(247f, 247f)
        val target = Size(frame, frame)
        val old = ContentScale.Inside.computeScaleFactor(source, target)
        assertEquals(247f, source.width * old.scaleX, .01f)
        val fixed = fullArtworkContentScale.computeScaleFactor(source, target)
        assertEquals(408f, source.width * fixed.scaleX, .01f)
        assertEquals(408f, source.height * fixed.scaleY, .01f)
        assertTrue(fixed.scaleX > 1f)
    }

    @Test fun actualHeroIsCoveredAcrossDensityAndAspectRatios() {
        val frames = listOf(
            innerSide(nowCardLayout(360f, 700f), 3f),
            innerSide(nowCardLayout(426f, 850f), 1f),
            innerSide(nowCardLayout(700f, 320f), 2f),
        )
        val sources = listOf(Size(247f, 247f), Size(320f, 200f), Size(1500f, 1500f))
        for (frame in frames) for (source in sources) {
            assertTrue(frame > 0f)
            val scale = fullArtworkContentScale.computeScaleFactor(source, Size(frame, frame))
            val drawnWidth = source.width * scale.scaleX
            val drawnHeight = source.height * scale.scaleY
            assertEquals(scale.scaleX, scale.scaleY, .0001f) // no stretching/distortion
            assertTrue(drawnWidth >= frame - .01f && drawnHeight >= frame - .01f)
            assertEquals(frame, minOf(drawnWidth, drawnHeight), .01f) // one edge fills exactly, other may be cropped
        }
    }
}
