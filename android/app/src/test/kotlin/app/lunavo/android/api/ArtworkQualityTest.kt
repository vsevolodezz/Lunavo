package app.lunavo.android.api

import org.junit.Assert.*
import org.junit.Test

class ArtworkQualityTest {
    private val fixture = "https://avatars.yandex.net/get-music-content/123/synthetic/"

    @Test fun physicalPixelsChooseHdTierWithoutOverfetchingThumbnails() {
        assertEquals(1000, fullArtworkSide(408))
        assertEquals(1000, fullArtworkSide(350 * 2))
        assertEquals(1200, fullArtworkSide(360 * 3))
        assertEquals(1500, fullArtworkSide(408 * 4))
        assertEquals(1500, fullArtworkSide(4096))
        val track = Track(id = "synthetic", coverUri = fixture + "200x200")
        assertEquals(fixture + "200x200", track.cover(200))
        assertEquals(fixture + "1500x1500", fullArtworkUrls(track.coverUri, 1500).first())
    }

    @Test fun knownCdnTemplateConcreteAndOriginalUseSameVariantRules() {
        for (suffix in listOf("%%", "200x200", "orig")) {
            for (prefix in listOf(fixture, fixture.removePrefix("https:"), fixture.removePrefix("https://"))) {
                assertEquals(fixture + "1000x1000?test=1", coverUrl(prefix + suffix + "?test=1", 1000))
            }
        }
        assertEquals("https://avatars.mds.yandex.net/get-music-content/123/synthetic/1200x1200",
            coverUrl("avatars.mds.yandex.net/get-music-content/123/synthetic/%%", 1200))
        assertEquals("", coverUrl("", 1000))
    }

    @Test fun higherVariantsFallBackToOriginalAndKnownSizes() {
        val urls = fullArtworkUrls(fixture + "200x200", 1500)
        assertEquals(fixture + "1500x1500", urls.first())
        assertTrue(urls.contains(fixture + "orig"))
        assertTrue(urls.contains(fixture + "1000x1000"))
        assertTrue(urls.contains(fixture + "200x200"))
        assertEquals(urls.distinct(), urls)
        assertEquals(listOf<String>(), fullArtworkUrls("", 1000))
    }

    @Test fun unknownConcreteUrlsAreUnmodifiedAndFullMemoryKeysAreIsolated() {
        val external = "https://avatars.yandex.net.example.invalid/fixture/200x200?test=1"
        assertEquals(listOf(external), fullArtworkUrls(external, 1000))
        val thumb = coverUrl(fixture + "%%", 200)
        val hd = coverUrl(fixture + "%%", 1000)
        assertNotEquals(thumb, hd)
        assertNotEquals(thumb, fullArtworkMemoryKey(thumb, 1000))
        assertNotEquals(fullArtworkMemoryKey(hd, 1000), fullArtworkMemoryKey(hd, 1500))
        assertNotEquals(fullArtworkMemoryKey(hd, 1000), fullArtworkMemoryKey(hd.replace("synthetic", "another"), 1000))
    }
}
