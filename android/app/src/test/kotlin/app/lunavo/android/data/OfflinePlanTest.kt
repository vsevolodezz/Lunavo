package app.lunavo.android.data

import app.lunavo.android.api.Track
import app.lunavo.android.saynex.SaynexPolicy
import org.junit.Assert.*
import app.lunavo.android.lyrics.LyricsMode
import kotlinx.serialization.json.Json
import org.junit.Test

class OfflinePlanTest {
    @Test fun savedOwnerReplacementKeepsReplacementLyricsRouteAndLegacyDefaultsNormal() {
        val old = Json.decodeFromString(Downloaded.serializer(), """{"track":{"id":"123"},"file":"123.mp3"}""")
        assertFalse(old.ownerReplacement)
        val owner = Downloaded(Track("123"), "123.mp3", ownerReplacement = true)
        val restored = Json.decodeFromString(Downloaded.serializer(), Json.encodeToString(Downloaded.serializer(), owner))
        assertTrue(restored.ownerReplacement)
        assertEquals(LyricsMode.Replacement, LyricsMode.forRecording(false, restored.ownerReplacement))
        assertEquals(LyricsMode.Normal, LyricsMode.forRecording(false, old.ownerReplacement))
        assertEquals(LyricsMode.Replacement, LyricsMode.forRecording(true, false))
    }

    @Test fun unavailableSaveControlsAreHiddenButSavedAndQueuedActionsRemain() {
        val catalog = SaynexPolicy.parseCatalog("""{"tracks":{"1":{"url":"fixture/a","downloadAllowed":true},"2":{"url":"fixture/b","downloadAllowed":false},"3":{"url":"fixture/c"},"4":{"url":"fixture/d","playbackAllowed":false,"downloadAllowed":true}}}""".toByteArray())!!
        fun plan(ids: List<String>, saved: Set<String> = emptySet(), pending: Set<String> = emptySet(), fresh: Boolean = true) =
            offlinePlan(ids.map { Track(it) }, saved, pending) { id -> fresh && catalog.media[id]?.downloadAllowed == true }
        assertEquals(OfflineControl.Hidden, offlineControl(plan(listOf("2", "3", "4", "5"))))
        assertEquals(OfflineControl.Hidden, offlineControl(plan(listOf("1"), fresh = false)))
        assertEquals(OfflineControl.Save, offlineControl(plan(listOf("1", "2"))))
        assertEquals(OfflineControl.Hidden, offlineControl(plan(listOf("1")), loaded = false))
        assertEquals(OfflineControl.Checking, offlineControl(plan(listOf("1")), checking = true))
        assertEquals(OfflineControl.Remove, offlineControl(plan(listOf("2"), saved = setOf("2"), fresh = false)))
        assertEquals(OfflineControl.Remove, offlineControl(plan(listOf("2"), saved = setOf("2"), fresh = false), checking = true))
        assertEquals(OfflineControl.Cancel, offlineControl(plan(listOf("2"), pending = setOf("2"), fresh = false)))
        assertFalse(showOfflineSettings(false, 0, 0))
        assertTrue(showOfflineSettings(true, 0, 0))
        assertTrue(showOfflineSettings(false, 1, 0))
        assertTrue(showOfflineSettings(false, 0, 1))
        assertEquals("", offlineStatusForUi("Нет разрешения на офлайн-скачивание"))
        assertEquals("Ждём Wi-Fi", offlineStatusForUi("Ждём Wi-Fi"))
    }

    @Test fun likedBatchSkipsDuplicatesUnavailableAndDenied() {
        val catalog = SaynexPolicy.parseCatalog("""{"tracks":{"1":{"url":"fixture/a","downloadAllowed":true},"2":{"url":"fixture/b","downloadAllowed":false},"3":{"url":"fixture/c"},"4":{"url":"fixture/d","downloadAllowed":true},"5":{"url":"fixture/e","playbackAllowed":false,"downloadAllowed":true}}}""".toByteArray())!!
        val tracks = listOf(Track("1"), Track("1"), Track("2"), Track("3"), Track("4", available=false), Track("5"), Track("6"), Track("7"))
        val plan = offlinePlan(tracks, setOf("6"), setOf("7")) { id -> catalog.media[id]?.downloadAllowed == true }
        assertEquals(listOf("1"), plan.eligible.map { it.id })
        assertEquals(setOf("6"), plan.saved); assertEquals(setOf("7"), plan.queued)
        assertEquals(3, plan.total); assertEquals(4, plan.skipped)
    }
}
