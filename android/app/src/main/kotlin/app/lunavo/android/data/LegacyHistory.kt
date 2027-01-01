package app.lunavo.android.data

import app.lunavo.android.api.catalogId
import java.io.File

/**
 * Remove only the obsolete history snapshot from this very app version for the signed-in user.
 * Ordinary saved tracks, library snapshots, other accounts and app preferences are not history.
 */
internal fun discardLegacyCloudHistory(dir: File, uid: String) {
    if (!catalogId(uid)) return
    for (suffix in listOf(".json", ".json.part")) {
        try { File(dir, "cloud-history-$uid$suffix").takeIf(File::isFile)?.delete() }
        catch (_: SecurityException) { /* storage may be inaccessible; no legacy reads remain */ }
    }
}
