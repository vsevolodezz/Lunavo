package app.lunavo.android.data

import java.io.File
import java.io.IOException
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Test

class SnapshotFileTest {
    @Test fun failedReplacementDoesNotTruncateExistingLibrary() {
        val dir = Files.createTempDirectory("lunavo-snapshot").toFile()
        try {
            val file = File(dir, "library-1.json")
            writeSnapshot(file, "старый список")
            assertThrows(IOException::class.java) {
                writeSnapshot(file) { it.write(1); throw IOException("short write") }
            }
            assertEquals("старый список", readSnapshot(file))
            assertFalse(File(file.path + ".part").exists())
            writeSnapshot(file, "новый список")
            assertEquals("новый список", readSnapshot(file))
        } finally { dir.deleteRecursively() }
    }
}
