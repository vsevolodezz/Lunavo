package app.lunavo.android.data

import java.io.File
import java.io.FileOutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption

internal fun readSnapshot(file: File): String = file.readText()

/** Calls for one path are serialized. A short write never replaces the last good snapshot. */
internal fun writeSnapshot(file: File, write: (FileOutputStream) -> Unit) {
    val part = File(file.path + ".part")
    try {
        part.outputStream().use { out -> write(out); out.fd.sync() }
        Files.move(part.toPath(), file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
    } finally { part.delete() }
}

internal fun writeSnapshot(file: File, data: String) =
    writeSnapshot(file) { it.write(data.toByteArray(Charsets.UTF_8)) }
