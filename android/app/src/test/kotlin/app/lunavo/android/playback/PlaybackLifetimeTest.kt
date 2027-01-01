package app.lunavo.android.playback

import java.io.IOException
import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Test

class PlaybackLifetimeTest {
    @Test fun closeCancelsPendingResolversAndRejectsLateRequests() = runBlocking {
        val lifetime = PlaybackLifetime()
        val pending = CoroutineScope(lifetime.resolverJob + Dispatchers.Unconfined).launch { awaitCancellation() }
        assertTrue(lifetime.active)
        lifetime.requireActive()
        assertTrue(lifetime.close())
        pending.join()
        assertTrue(pending.isCancelled)
        assertFalse(lifetime.active)
        assertThrows(IOException::class.java) { lifetime.requireActive() }
        assertFalse(lifetime.close()) // onDestroy after onTaskRemoved must not release twice.
        Unit
    }

    @Test fun reopeningStartsASeparateLifetimeAfterFullClose() {
        val old = PlaybackLifetime()
        old.close()
        val reopened = PlaybackLifetime()
        assertTrue(reopened.active)
        reopened.requireActive()
        assertFalse(old.active)
        reopened.close()
    }
    @Test fun clearQueueOnLogoutOrAccountSwitchNotOnQuietValidation() {
        val owner = PlaybackOwner(null)
        assertFalse(owner.update("1", false))
        assertFalse(owner.update(null, false))
        assertFalse(owner.update("1", false))
        assertTrue(owner.update("2", false))
        assertTrue(owner.update(null, true))
        assertFalse(owner.update(null, true))
    }
}
