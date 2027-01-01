package app.lunavo.android.ui

import android.app.Application
import android.graphics.Bitmap
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.lunavo.android.data.Settings
import java.io.File
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Real Compose dialog, fake playlist callback, no provider account or app network. */
@RunWith(RobolectricTestRunner::class)
@Config(application = Application::class, sdk = [35], qualifiers = "w375dp-h667dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class DialogRenderTest {
    @get:Rule val rule = createComposeRule()

    private fun create(dark: Boolean, label: String) {
        var submitted: String? = null
        rule.setContent {
            val context = LocalContext.current
            LunavoTheme("",dark, remember { Settings(context) },1) {
                CreatePlaylistDialog(onDismiss = {}) { name, _ -> submitted = name }
            }
        }
        val cancel = rule.onNodeWithText("Отмена")
        val confirm = rule.onNodeWithText("Создать")
        cancel.assertIsDisplayed()
        confirm.assertIsDisplayed().assertIsNotEnabled()
        rule.onNode(hasSetTextAction()).performScrollTo().performTextInput("В дорогу")
        confirm.assertIsEnabled()
        val out = File(System.getProperty("lunavo.screens")).apply { mkdirs() }
        val node = rule.onNode(isDialog())
        val bmp = node.captureToImage().asAndroidBitmap()
        File(out,"create-$label.png").outputStream().use { assertTrue(bmp.compress(Bitmap.CompressFormat.PNG,100,it)) }
        confirm.performClick()
        rule.runOnIdle { assertEquals("В дорогу",submitted) }
    }
    @Test fun createLight() = create(false,"light")
    @Test fun createDark() = create(true,"dark")
    @Config(qualifiers = "w627dp-h296dp-land-mdpi")
    @Test fun createCompact() = create(true,"compact")

    @Test fun deleteLargeText() {
        org.robolectric.RuntimeEnvironment.setFontScale(1.8f)
        var deleted = false
        rule.setContent {
            val ctx = LocalContext.current
                LunavoTheme("",true, remember { Settings(ctx) },1) {
                    DeletePlaylistDialog(app.lunavo.android.api.Playlist("1","1000","Длинное название плейлиста",23,"",""),
                        onDismiss = {}) { _ -> deleted = true }
                }
        }
        rule.onNodeWithText("Отмена").assertIsDisplayed()
        val confirm = rule.onNodeWithText("Удалить").assertIsDisplayed()
        val out = File(System.getProperty("lunavo.screens")).apply { mkdirs() }
        val bmp = rule.onNode(isDialog()).captureToImage().asAndroidBitmap()
        File(out,"delete-large.png").outputStream().use { assertTrue(bmp.compress(Bitmap.CompressFormat.PNG,100,it)) }
        confirm.performClick()
        rule.runOnIdle { assertTrue(deleted) }
    }
}
