package app.lunavo.android.lyrics

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.*
import org.junit.Test

class CommunityLyricsTest {
    private val title = "Тест & + (Live)"
    private val artist = "Тест / QA"
    private val album = "A#1"

    @Test fun exactLookupAndGeniusLinksEncodeInputAsData() {
        for (provider in listOf("Kugou", "Unison")) {
            val url = communityUrl(provider, title, artist, album, 61.6f).toHttpUrl()
            val keys = if (provider == "Kugou") listOf("s", "a", "al", "d") else listOf("song", "artist", "album", "duration")
            assertEquals(listOf(title, artist, album, "62"), keys.map(url::queryParameter))
            assertNull(url.fragment)
        }
        val url = geniusSearchUrl(title, artist)!!.toHttpUrl()
        assertEquals("genius.com", url.host)
        assertEquals("$artist $title", url.queryParameter("q"))
        assertNull(geniusSearchUrl("", artist))
    }

    private fun kugou(text: String) = parseKugou(buildJsonObject { put("provider", "kugou"); put("lyrics", text) },
        title, artist, album, 62f)

    @Test fun kugouRejectsWrongVersionsAndOutOfBoundsTiming() {
        val body = "[ti:$title]\n[ar:$artist]\n[al:$album]\n[00:02.30]fixture alpha\n[00:04.25]fixture beta"
        val hit = kugou(body)
        assertEquals("Kugou", hit?.source)
        assertEquals(listOf(2.3f, 4.25f), hit!!.lines.map { it.start })
        assertNull(kugou(body.replace("(Live)", "(Demo)")))
        assertNull(kugou(body.replace("04.25", "65.25")))
        assertNull(kugou("not LRC"))
    }

    private fun unison(name: String = "Sample curator", format: String = "lrc", id: String = "fixture_ID-1",
                       recording: String = title, length: Int = 62, credit: Boolean = true): Lyrics? {
        val data = buildJsonObject {
            put("videoId", id); put("song", recording); put("artist", artist); put("album", album); put("duration", length)
            put("format", format); put("lyrics", if (format == "lrc") "[00:02.00]fixture alpha" else "fixture text")
            if (credit) put("submitter", buildJsonObject { put("keyId", "sample-key"); put("displayName", name) })
        }
        return parseUnison(buildJsonObject { put("success", true); put("data", data) }, title, artist, album, 62f)
    }

    @Test fun unisonRequiresCompleteCreditsAndAValidRecordingAndFreshEligibleCache() {
        assertTrue(UNISON_ELIGIBLE)
        assertNull(unison(credit = false)); assertNull(unison(name = " ")); assertNull(unison(id = "../bad"))
        assertNull(unison(format = "ttml")); assertNull(unison(recording = "Other")); assertNull(unison(length = 90))
        val hit = unison()!!.copy(cacheRecording = "recording-a")
        assertFalse(hit.canReadCache(1, "recording-a", eligible = false))
        assertFalse(hit.copy(credit = null).canReadCache(1, "recording-a"))
        assertFalse(hit.canReadCache(24 * 3600_000L, "recording-a"))
        assertFalse(hit.canReadCache(1, "recording-b"))
        assertFalse(hit.canReadCache(1, "recording-a", force = true))
        assertFalse(hit.canReadCache(-1, "recording-a"))
        val cached = Json.decodeFromString(Lyrics.serializer(), Json.encodeToString(Lyrics.serializer(), hit.copy(lines = addGaps(hit.lines))))
        assertTrue(cached.canReadCache(1, "recording-a"))
        assertEquals("Sample curator", cached.credit?.name)
        assertEquals("https://unison.betterlyrics.org/song/fixture_ID-1", cached.credit?.songUrl)
        assertEquals("https://unison.betterlyrics.org/curator/sample-key", cached.credit?.curatorUrl)
        assertEquals("fixture text", unison(format = "plain")?.plainText)
    }
}
