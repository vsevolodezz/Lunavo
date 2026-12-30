package app.lunavo.android.ui

import androidx.compose.ui.geometry.Size
import java.awt.image.BufferedImage
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import javax.imageio.ImageIO
import org.junit.Assert.*
import org.junit.Test

class FullArtworkGeometryTest {
    @Test fun tinyFallbackAndHdArtworkBothFillTheSameFrame() {
        for ((width, height) in listOf(247 to 247, 200 to 400, 400 to 200, 408 to 408, 1500 to 1500)) {
            val source = BufferedImage(width, height, BufferedImage.TYPE_INT_RGB)
            source.setRGB(width / 2, height / 2, 0xFF00FF)
            val encoded = ByteArrayOutputStream().also { ImageIO.write(source, "png", it) }.toByteArray()
            val decoded = ImageIO.read(ByteArrayInputStream(encoded))
            val size = Size(decoded.width.toFloat(), decoded.height.toFloat())
            val frame = Size(408f, 408f)
            val scale = fullArtworkContentScale.computeScaleFactor(size, frame)
            assertTrue("source $size must cover width", size.width * scale.scaleX >= frame.width - .01f)
            assertTrue("source $size must cover height", size.height * scale.scaleY >= frame.height - .01f)
            assertEquals(scale.scaleX, scale.scaleY, .001f)
            if (width == 247) assertEquals(408f / 247f, scale.scaleX, .001f)
        }
    }
}
