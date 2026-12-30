package app.lunavo.android.playback

import java.io.IOException
import kotlinx.coroutines.SupervisorJob

/** One service lifetime; close is called on the main thread, reads may come from Media3 loaders. */
internal class PlaybackLifetime {
    val resolverJob = SupervisorJob()
    val active: Boolean get() = resolverJob.isActive

    fun close(): Boolean {
        if (!active) return false
        resolverJob.cancel()
        return true
    }

    fun requireActive() {
        if (!active) throw IOException("Воспроизведение завершено")
    }
}
