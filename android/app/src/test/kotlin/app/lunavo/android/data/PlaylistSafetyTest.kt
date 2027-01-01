package app.lunavo.android.data

import app.lunavo.android.api.Playlist
import org.junit.Assert.*
import org.junit.Test

class PlaylistSafetyTest {
    private fun playlist(uid: String, kind: String = "1000") = Playlist(uid, kind, "Тест", 2, "", "")
    private val own = playlist("12")
    private val foreign = playlist("99")
    private val liked = playlist("12", "3")

    @Test fun ownLivePlaylistOnlyAndNoSystemLikedList() {
        val known = listOf(own, foreign, liked)
        fun allowed(p: Playlist, names: List<Playlist> = known, deleted: Set<String> = emptySet()) =
            playlistMutationAllowed("12", "12", "12", 4, 4, names, deleted, p)
        assertTrue(allowed(own))
        assertFalse(allowed(foreign))
        assertFalse(allowed(liked))
        assertFalse(allowed(playlist("12", "-3")))
        assertFalse(allowed(own, names = listOf(foreign, liked)))
        assertFalse(allowed(own, deleted = setOf(own.id)))
        assertFalse(editablePlaylist("12", playlist("12", "03")))
    }

    @Test fun delayedMutationCannotApplyToNewAccountOrSameAccountNewEpoch() {
        fun allowed(owner: String?, auth: String?, epoch: Long) =
            playlistMutationAllowed(owner, auth, "12", epoch, 4, listOf(own), emptySet(), own)
        assertTrue(allowed("12", "12", 4))
        assertFalse(allowed("12", "99", 4))
        assertFalse(allowed("99", "99", 5))
        assertFalse(allowed("12", "12", 5))
        assertFalse(allowed(null, null, 5))
    }

    @Test fun nameValidationTrimsWithoutChangingUnicodeOrAllowingBlankControlOrOversize() {
        assertEquals("В дорогу 🎵", validPlaylistName("  В дорогу 🎵  "))
        assertNull(validPlaylistName(" "))
        assertNull(validPlaylistName("Строка\nдругая"))
        assertNull(validPlaylistName("x".repeat(PLAYLIST_NAME_LIMIT + 1)))
        assertEquals("x".repeat(PLAYLIST_NAME_LIMIT), validPlaylistName("x".repeat(PLAYLIST_NAME_LIMIT)))
    }
}

class NameParityTest {
    @Test fun limitCountsUnicodeCodePointsNotUtf16Units() {
        val name = "🎵".repeat(100)
        assertEquals(100,playlistNameLength(" $name "))
        assertEquals(name,validPlaylistName(" $name "))
        assertNull(validPlaylistName(name + "a"))
    }
}
