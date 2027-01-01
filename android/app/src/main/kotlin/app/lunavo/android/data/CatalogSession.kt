package app.lunavo.android.data

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel

/** Main-thread catalog cache: survives rotation, never crosses a sign-in boundary. */
internal class CatalogSession<T : Any>(private val parent: CoroutineScope, private val create: (CoroutineScope) -> T) {
    private var key: Pair<String, Long>? = null
    private var scope: CoroutineScope? = null
    private var value: T? = null

    fun get(uid: String, epoch: Long): T {
        val wanted = uid to epoch
        value?.takeIf { key == wanted }?.let { return it }
        clear()
        val child = CoroutineScope(parent.coroutineContext + SupervisorJob(parent.coroutineContext[Job]))
        scope = child
        key = wanted
        return create(child).also { value = it }
    }

    fun clear() { scope?.cancel(); scope = null; key = null; value = null }
}
