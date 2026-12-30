package app.lunavo.android.saynex

import android.content.SharedPreferences
import java.lang.reflect.Proxy
import org.junit.Assert.*
import org.junit.Test

class SaynexPolicyTest {
    private val root = SaynexPolicy.ROOT
    private fun catalog(json: String) = SaynexPolicy.parseCatalog(json.toByteArray())!!

    @Test fun firstUseDefaultsOnWithoutOverwritingSavedChoice() {
        for (saved in listOf(null, false, true)) {
            val prefs = Proxy.newProxyInstance(
                SharedPreferences::class.java.classLoader, arrayOf(SharedPreferences::class.java)
            ) { _, method, args ->
                // Read-only preference fake: fail if loading unexpectedly writes a preference.
                assertEquals("getBoolean", method.name)
                assertEquals("enabled", args[0])
                saved ?: args[1]
            } as SharedPreferences
            val permission = SaynexStore.Permission.fromPreferences(prefs)
            assertEquals(saved ?: true, permission.enabled)
            assertEquals(0L, permission.generation)
            assertEquals(saved ?: true, permission.allows("123"))
            assertFalse(permission.allows("invalid"))
        }
    }

    @Test fun onlyPublishedNumericMembersAndLiteralPlaceholder() {
        val data = catalog("""{"sources":[{"tracksStorages":[{"urlTemplate":"${root}synthetic/%%","trackIds":[123,{"id":456,"v":78},"111",{"id":555,"v":"bad"},false]}]}]}""")
        assertEquals(setOf("123", "456"), data.media.keys)
        assertEquals(root+"synthetic/123",data.entry("123")?.audio)
        assertEquals(root+"synthetic/456?v=78",data.entry("456")?.audio)
        assertNull(data.entry("999"))
        assertNull(data.media["123"]?.audioFor("999"))
        for (invalid in listOf("https://other.invalid/%%",root+"../%%",root+"%%/suffix",root+"x-%%",root+"%%?a=1",root+"%%/%%",root+"a/%2e/%%"))
            assertFalse(invalid, SaynexPolicy.validTemplate(invalid))
    }

    @Test fun explicitDenialWinsAndDownloadNeedsPositiveGrant() {
        val data = catalog("""{"sources":[{"tracks":{"123":{"__fckCensor":{"playbackAllowed":false}},"456":{"downloadAllowed":false}},
            "tracksStorages":[{"urlTemplate":"${root}synthetic/%%","downloadAllowed":true,"trackIds":[123,456,789]}]},
            {"tracksStorages":[{"tracks":{"123":"fixture/id123","789":"fixture/other","111":{"url":"fixture/download","downloadAllowed":true},"222":"fixture/default"}}]}]}""")
        assertNull(data.entry("123")); assertFalse(data.entry("456")!!.downloadAllowed)
        assertFalse(data.entry("789")!!.downloadAllowed) // first selected storage had no grant
        assertTrue(data.entry("111")!!.downloadAllowed); assertFalse(data.entry("222")!!.downloadAllowed)
    }

    @Test fun independentTextMapAndExactPath() {
        val data = catalog("""{"sources":[{"tracks":{"123":{"__fckCensor":{"lyrics":"s3.spb.sprinthost.ru/s3-1030490/lyrics/text.txt?v=01"}},"456":{"__fckCensor":{"lyrics":"${root}lyrics/blocked.lrc","lyricsAllowed":false}},"789":{"__fckCensor":{"lyrics":"${root}other/text.txt"}}}}]}""")
        assertTrue(data.media.isEmpty()); assertEquals(mapOf("123" to root+"lyrics/text.txt?v=01"),data.texts)
        assertNull(SaynexPolicy.objectUrl(root+"lyrics/a.txt?key=x",true))
        assertNull(SaynexPolicy.objectUrl(root+"lyrics/%2e%2e/a.txt",true))
        assertNull(SaynexPolicy.objectUrl("https://example.invalid/lyrics/a.txt",true))
        assertNull(SaynexPolicy.objectUrl(root+"lyrics/a.txt"))
    }

    @Test fun dispatchPermitChecksExactMemberUrlRevocationAndDownload() {
        val data = catalog("""{"tracks":{"123":{"url":"fixture/audio","downloadAllowed":true},"456":"fixture/audio2"}}""")
        val url = root+"fixture/audio"
        assertTrue(SaynexPolicy.mediaPermit(url,"3:123",3,true,data))
        assertTrue(SaynexPolicy.mediaPermit(url,"3:123",3,true,data,save=true))
        // The old playback snapshot can remain valid during a pending refresh, but a null
        // fresh save snapshot must never authorize a new audio request or file publication.
        assertFalse(SaynexPolicy.mediaPermit(url,"3:123",3,true,null,save=true))
        val revoked = catalog("""{"tracks":{"123":{"url":"fixture/audio","downloadAllowed":false}}}""")
        assertFalse(SaynexPolicy.mediaPermit(url,"3:123",3,true,revoked,save=true))
        assertFalse(SaynexPolicy.mediaPermit(url,"3:123",4,true,data))
        assertFalse(SaynexPolicy.mediaPermit(url,"3:123",3,false,data))
        assertFalse(SaynexPolicy.mediaPermit(url,"3:123",3,true,null))
        assertFalse(SaynexPolicy.mediaPermit(url,"3:456",3,true,data))
        assertFalse(SaynexPolicy.mediaPermit(root+"fixture/audio2","3:456",3,true,data,save=true))
        assertFalse(SaynexPolicy.mediaPermit("https://elsewhere.invalid/file","3:123",3,true,data))
    }

    @Test fun explicitDirectPathsOnly() {
        assertEquals(root+"demo/opaque",SaynexPolicy.objectUrl("demo/opaque"))
        assertEquals(root+"demo/a.m4a?signature=mock",SaynexPolicy.objectUrl(root+"demo/a.m4a?signature=mock"))
        for (invalid in listOf("https://elsewhere.invalid/a.m4a",root+"../other.mp3",root+"%2e%2e/other.mp3",root+"demo.m3u8",root+"demo.M3U?signature=mock",SaynexPolicy.MANIFEST)) assertNull(SaynexPolicy.objectUrl(invalid))
    }

    @Test fun textAndAudioValidation() {
        assertTrue(SaynexPolicy.isTextMime("text/plain; charset=utf-8")); assertFalse(SaynexPolicy.isTextMime("audio/mpeg"))
        assertNull(SaynexPolicy.decodeText(byteArrayOf(0xff.toByte(),1)))
        assertNull(SaynexPolicy.decodeText(byteArrayOf(65,0,66)))
        assertEquals("Fixture text",SaynexPolicy.decodeText("Fixture text".toByteArray()))
        assertEquals("flac",SaynexPolicy.audioExtension("audio/flac")); assertNull(SaynexPolicy.audioExtension("text/html"))
        assertTrue(SaynexPolicy.audioHeader("flac","fLaCfixture".toByteArray()))
        assertFalse(SaynexPolicy.audioHeader("mp3","<html>not audio".toByteArray()))
    }
}
