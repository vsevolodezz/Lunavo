package app.lunavo.android.playback
import org.junit.Assert.*
import androidx.media3.common.Player
import org.junit.Test

class QueueSafetyTest {
    @Test fun filteredQueueKeepsTheSelectedOccurrence() {
        val tracks = listOf("same", "blocked", "same")
        fun row(i: Int) = playableRow(i, tracks.size) { tracks[it] != "blocked" }
        assertEquals(1, row(2))
        assertEquals(0, row(0))
        assertNull(row(1))
        assertNull(row(-1))
        assertNull(row(3))
    }
    @Test fun delayedTapCannotOperateOnChangedOrRemovedTrack() {
        assertTrue(queueActionMatches(1,3,0,"123:2","123:2",true))
        assertFalse(queueActionMatches(1,3,0,"123:2","456:3",true))
        assertFalse(queueActionMatches(3,3,0,"123:2",null,true))
        assertFalse(queueActionMatches(1,3,1,"123:2","123:2",true))
        assertTrue(queueActionMatches(1,3,1,"123:2","123:2",false))
    }
    @Test fun equalSongOccurrencesAndResolverRetriesRemainDistinct() {
        assertFalse(queueActionMatches(1,3,0,"same-song-uuid-1","same-song-uuid-2",true))
        assertTrue(queueActionMatches(1,3,0,"same-song-uuid-1","same-song-uuid-1",true))
        assertTrue(seekActionMatches(1,1,"attempt-A","attempt-A"))
        assertFalse(seekActionMatches(1,2,"attempt-A","attempt-B"))
        assertFalse(seekActionMatches(1,1,"attempt-A","attempt-B"))
        assertFalse(seekActionMatches(1,1,"",null))
    }

    @Test fun springSwipeCannotSkipAnExtraTrackOrAChangedNeighbour() {
        assertTrue(swipeActionMatches("occ-A", "occ-B", "occ-A", "occ-B"))
        assertFalse(swipeActionMatches("occ-A", "occ-B", "occ-B", "occ-C")) // auto advance during spring
        assertFalse(swipeActionMatches("occ-A", "occ-C", "occ-B", "occ-C")) // during finger drag
        assertFalse(swipeActionMatches("occ-A", "occ-B", "occ-A", "occ-C")) // shuffle/remove
        assertFalse(swipeActionMatches("occ-A", "occ-B", "occ-A", null))
        assertFalse(swipeActionMatches("occ-A", "occ-B", null, "occ-B"))
        assertFalse(swipeActionMatches("occ-A", "occ-A", "occ-A", "occ-A")) // repeat-one preview
        assertTrue(swipeActionMatches("same-song-occ1", "same-song-occ2", "same-song-occ1", "same-song-occ2"))
        assertFalse(swipeActionMatches("", "occ-B", "", "occ-B"))
    }
    @Test fun radioNeverWrapsPlaylistRepeatAllAndExplicitRepeatOneStillWorks() {
        assertEquals(Player.REPEAT_MODE_OFF,safeRepeatMode(Player.REPEAT_MODE_ALL,true))
        assertEquals(Player.REPEAT_MODE_ALL,safeRepeatMode(Player.REPEAT_MODE_ALL,false))
        assertEquals(Player.REPEAT_MODE_ONE,safeRepeatMode(Player.REPEAT_MODE_ONE,true))
        assertEquals(Player.REPEAT_MODE_ONE,nextRepeatMode(Player.REPEAT_MODE_OFF,true))
        assertEquals(Player.REPEAT_MODE_OFF,nextRepeatMode(Player.REPEAT_MODE_ONE,true))
        assertEquals(Player.REPEAT_MODE_ALL,nextRepeatMode(Player.REPEAT_MODE_OFF,false))
        assertEquals(Player.REPEAT_MODE_ONE,nextRepeatMode(Player.REPEAT_MODE_ALL,false))
    }
}
