package app.lunavo.android.data

import app.lunavo.android.api.RotorBatch
import app.lunavo.android.api.Track
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class WaveHistoryTest {
    @Test fun filtersCanonicalIdsAcrossAlbumsHistoryQueueAndWithinBatch() {
        val history = WaveHistory()
        history.remember(listOf(Track("A", "1")))
        val queue = listOf(Track("B", "2"))
        val candidates = listOf(Track("A", "7"), Track("B", "8"), Track("C", "3"),
            Track("C", "4"), Track("D", available = false), Track("", "5"), Track("E"))
        assertEquals(listOf("C:3", "E"), history.select(candidates, queue).map { it.fullId })
        assertEquals(listOf("A:1", "B:2"), history.requestQueue(queue, emptyList()))
        // Filtering radio recommendations must not mutate the queue or consume the history.
        assertEquals(listOf("B:2"), queue.map { it.fullId })
        assertEquals(listOf("C:3"), history.select(listOf(Track("C","3")), emptyList()).map { it.fullId })
    }

    @Test fun fullIdsAreSentAndHistoryIsBoundedAndResettable() {
        val history = WaveHistory(3)
        history.remember(listOf(Track("A","1"), Track("B","2"), Track("C","3"), Track("D","4")))
        assertEquals(listOf("B:2","C:3","D:4"), history.requestQueue(emptyList(), emptyList()))
        assertEquals(listOf("A"), history.select(listOf(Track("A"),Track("D","8")), emptyList()).map { it.id })
        history.clear()
        assertEquals(listOf("D"), history.select(listOf(Track("D","8")), emptyList()).map { it.id })
    }

    @Test fun duplicateOnlyAndExpiredSessionRenewWithoutReplayingExistingTracks() = runBlocking {
        val history = WaveHistory()
        val previous = listOf(Track("A","1"), Track("B","2"))
        history.remember(previous)
        val requests = mutableListOf<Pair<String,List<String>>>()
        val batch = history.fetchUnique("old", { true }, { previous }) { sid, queue ->
            requests += sid to queue
            when (requests.size) {
                1 -> RotorBatch("", "duplicate", listOf(Track("A","9")), false)
                2 -> RotorBatch("", "", emptyList(), true)
                else -> RotorBatch("fresh", "result", listOf(Track("B","8"),Track("C","3")), false)
            }
        }
        assertEquals(listOf("old","",""), requests.map { it.first })
        assertTrue("A:9" in requests[1].second)
        assertEquals("fresh", batch?.sessionId)
        assertEquals(listOf("C:3"), batch?.tracks?.map { it.fullId })
        assertEquals(listOf("A","B"), previous.map { it.id }) // previous remains available
    }

    @Test fun allDuplicateResponsesAreBoundedAndNeverEscapeToPlayer() = runBlocking {
        val history = WaveHistory()
        history.remember(listOf(Track("A","1")))
        var count = 0
        val batch = history.fetchUnique("", { true }, { emptyList() }) { _, _ ->
            count++
            RotorBatch("same", "x", listOf(Track("A","2")), false)
        }
        assertNull(batch)
        assertEquals(3, count)
    }

    @Test fun staleAccountOrSessionAndQueueChangesAreCheckedAfterResponse() = runBlocking {
        val history = WaveHistory()
        var active = true
        var calls = 0
        val stale = history.fetchUnique("", { active }, { emptyList() }) { _, _ ->
            calls++
            active = false // user switches account or starts another station during await
            RotorBatch("stale","x",listOf(Track("A")),false)
        }
        assertNull(stale)
        assertEquals(1,calls)
        assertTrue(history.select(listOf(Track("A")),emptyList()).isNotEmpty())
        var queue = emptyList<Track>()
        val batch = history.fetchUnique("", { true }, { queue }) { _, _ ->
            queue = listOf(Track("B","2"))
            RotorBatch("new","x",listOf(Track("B","9"),Track("C")),false)
        }
        assertEquals(listOf("C"),batch?.tracks?.map { it.id })
    }
}
