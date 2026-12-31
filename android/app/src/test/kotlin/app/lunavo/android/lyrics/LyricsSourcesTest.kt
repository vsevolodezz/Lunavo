package app.lunavo.android.lyrics

import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import java.util.concurrent.CancellationException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test

class LyricsSourcesTest {
    @Test
    fun lrcIsParsedAndSorted() {
        val pairs = linesFromLrc("[00:12.50]вторая строка\n[00:05.00][01:10.00]первая и повтор\n[ar:кто-то]\nбез метки")
        assertEquals(listOf(5f, 12.5f, 70f), pairs.map { it.first })
        assertEquals("первая и повтор", pairs.first().second)
    }

    @Test
    fun wordsAreInterpolatedInsideTheLine() {
        val lines = buildFromTimedLines(listOf(10f to "раз два три", 14f to "", 20f to "конец"), duration = 30f)
        assertEquals(2, lines.size) // пустая строка — не текст
        val first = lines[0]
        assertEquals(listOf("раз ", "два ", "три"), first.words.map { it.text })
        assertEquals(10f, first.words.first().start, 0.001f)
        assertTrue(first.end <= 13.95f + 0.001f)
        assertTrue(first.words.zipWithNext().all { (a, b) -> a.end <= b.start + 0.001f })
    }

    @Test
    fun hyphenatedRepeatsKeepTheirOwnTiming() {
        // «белым-белым мелом»: части через дефис — отдельные слова со своим временем, текст склеивается без пробелов
        val words = groupSyllables(
            listOf(Syllable("бе", 0f, 0.2f), Syllable("лым-", 0.2f, 0.5f), Syllable("бе", 0.5f, 0.7f), Syllable("лым ", 0.7f, 1f), Syllable("мелом", 1f, 1.5f)),
        )
        assertEquals(listOf("белым-", "белым ", "мелом"), words.map { it.text })
        assertEquals(listOf(0f, 0.5f, 1f), words.map { it.start })
        assertEquals(listOf(0.5f, 1f, 1.5f), words.map { it.end })
    }

    @Test
    fun creditsAreNotLyrics() {
        val lines = buildFromTimedLines(listOf(0f to "作词 : 某人", 1f to "Lyrics: someone", 5f to "настоящая строка"), duration = 10f)
        assertEquals(1, lines.size)
    }

    @Test
    fun neteaseStubsAreRecognised() {
        assertTrue(isPlaceholder(listOf("纯音乐，请欣赏")))
        assertTrue(isPlaceholder(listOf("暂无歌词")))
        assertTrue(isPlaceholder(emptyList()))
        assertFalse(isPlaceholder(listOf("Белый снег, серый лёд", "На растрескавшейся земле")))
        assertFalse(isPlaceholder(listOf("Hello darkness, my old friend")))
    }

    @Test
    fun gapsAppearWhereNobodySings() {
        val lines = addGaps(listOf(LyricLine(8f, 10f), LyricLine(11f, 12f), LyricLine(20f, 22f)))
        assertEquals(listOf(true, false, false, true, false), lines.map { it.gap })
    }

    private fun mockedSources(requests: MutableList<String>, lrclibHit: Boolean = false, neteaseHit: Boolean = false,
                              cancellation: LyricsCancellation? = null, kugouCode: Int = 404, kugouBody: String = "{}",
                              unisonCode: Int = 404, unisonBody: String = "{}", unisonEligible: Boolean = UNISON_ELIGIBLE,
                              cancelAt: String? = null): LyricsSources {
        val http = OkHttpClient.Builder().addInterceptor { chain ->
            val req = chain.request(); val key = req.url.host + req.url.encodedPath
            requests += key
            if (cancelAt == null || cancelAt == key) cancellation?.cancel()
            val json = when (key) {
                "api.betterlyrics.org/kugou/getLyrics" -> kugouBody
                "unison.betterlyrics.org/lyrics" -> unisonBody
                "lrclib.net/api/get" -> if (lrclibHit) """{"syncedLyrics":"[00:01.00]synthetic line"}""" else "{}"
                "lrclib.net/api/search" -> "[]"
                "music.163.com/api/cloudsearch/pc" -> if (neteaseHit)
                    """{"result":{"songs":[{"id":123,"name":"Fixture","ar":[{"name":"Example"}],"dt":60000}]}}""" else """{"result":{"songs":[]}}"""
                "interface3.music.163.com/eapi/song/lyric/v1" -> """{"lrc":{"lyric":"[00:01.00]synthetic line"}}"""
                else -> error("Unexpected test provider: $key")
            }
            Response.Builder().request(req).protocol(Protocol.HTTP_1_1).code(when (req.url.host) {
                "api.betterlyrics.org" -> kugouCode
                "unison.betterlyrics.org" -> unisonCode
                else -> 200
            }).message("OK")
                .body(json.toResponseBody()).build()
        }.build()
        return LyricsSources(http, { null to Long.MAX_VALUE }, { _, _ -> }, unisonEligible)
    }

    @Test fun standaloneProviderButtonIsNotLyricsButShortOrMixedTextIs() {
        assertTrue(isUiLyricsPlaceholder(listOf("  \uFEFFУДАЛИТЬ\u00a0текст ", "удалить текст")))
        assertFalse(isUiLyricsPlaceholder(listOf("Да")))
        assertFalse(isUiLyricsPlaceholder(listOf("Удалить текст", "Ещё одна синтетическая строка")))
        assertFalse(isUiLyricsPlaceholder(listOf("Хочу удалить текст сегодня")))
        assertTrue(buildFromTimedLines(linesFromLrc("[00:01.00]Удалить текст"), 60f).isEmpty())
        assertEquals(2, buildFromTimedLines(linesFromLrc("[00:01.00]Удалить текст\n[00:04.00]Да"), 60f).size)
        val invalid = Lyrics("Яндекс", "line", listOf(LyricLine(1f, 3f, listOf(LyricWord("Удалить ", 1f, 2f), LyricWord("текст", 2f, 3f)))))
        assertFalse(invalid.hasText())
        assertFalse(Lyrics("Unison", "plain", plainText = "Удалить текст").hasText())
        assertTrue(Lyrics("Unison", "plain", plainText = "Да").hasText())
    }

    @Test fun placeholderFallsThroughToNextProviderWithoutChangingOrdering() {
        val requests = mutableListOf<String>()
        val body = """{"provider":"kugou","lyrics":"[00:01.00]fixture alpha"}"""
        val normal = mockedSources(requests, kugouCode = 200, kugouBody = body)
            .fetch("Fixture", "Example", "", 60f, LyricsMode.Normal) { "[00:01.00]Удалить текст" }
        assertEquals("Kugou", normal.lyrics?.source)
        assertEquals("api.betterlyrics.org/kugou/getLyrics", requests.last())
        requests.clear()
        val replacement = mockedSources(requests, lrclibHit = true)
            .fetch("Fixture", "Example", "", 60f, LyricsMode.Replacement, direct = { "Удалить текст" }) {
                error("Yandex forbidden on replacement")
            }
        assertEquals("LRCLIB", replacement.lyrics?.source)
        assertEquals(listOf("lrclib.net/api/get"), requests)
    }

    @Test fun replacementDirectTextPreventsOtherProviderCalls() {
        val requests = mutableListOf<String>()
        val sources = mockedSources(requests)
        val result = sources.fetch("Fixture", "Example", "", 60f, LyricsMode.Replacement, direct = { "synthetic plain text" }) {
            error("Yandex forbidden on replacement")
        }
        assertEquals("synthetic plain text", result.lyrics?.plainText)
        assertTrue(requests.isEmpty())
    }

    @Test fun replacementFallsBackToLrclibThenNeteaseWithoutYandex() {
        val requests = mutableListOf<String>()
        var result = mockedSources(requests, lrclibHit = true).fetch("Fixture", "Example", "", 60f, LyricsMode.Replacement) {
            error("Yandex forbidden on replacement")
        }
        assertEquals("LRCLIB", result.lyrics?.source)
        assertEquals(listOf("lrclib.net/api/get"), requests)
        requests.clear()
        result = mockedSources(requests, neteaseHit = true).fetch("Fixture", "Example", "", 60f, LyricsMode.Replacement) {
            error("Yandex forbidden on replacement")
        }
        assertEquals("NetEase", result.lyrics?.source)
        assertEquals(listOf("lrclib.net/api/get", "lrclib.net/api/search", "music.163.com/api/cloudsearch/pc", "interface3.music.163.com/eapi/song/lyric/v1"), requests)
    }

    @Test fun replacementMissNeverCallsYandexButNormalMissDoes() {
        val requests = mutableListOf<String>()
        val sources = mockedSources(requests)
        assertNull(sources.fetch("Fixture", "Example", "", 60f, LyricsMode.Replacement) {
            error("Yandex forbidden on replacement")
        }.lyrics)
        var called = false
        val result = sources.fetch("Fixture", "Example", "", 60f, LyricsMode.Normal) { called = true; "[00:01.00]synthetic line" }
        assertTrue(called)
        assertEquals("Яндекс", result.lyrics?.source)
    }

    @Test fun kugouPrecedesUnisonForBothModesButNeverMakesAMissFromAnOutage() {
        val body = """{"provider":"kugou","lyrics":"[00:01.00]fixture alpha"}"""
        for (mode in LyricsMode.entries) {
            val requests = mutableListOf<String>()
            val hit = mockedSources(requests, kugouCode = 200, kugouBody = body)
                .fetch("Fixture", "Example", "", 60f, mode) { assertEquals(LyricsMode.Normal, mode); null }
            assertEquals("Kugou", hit.lyrics?.source)
            assertEquals("api.betterlyrics.org/kugou/getLyrics", requests.last())
            assertFalse(requests.any { "unison" in it })
        }
        for ((code, bodyText) in listOf(429 to "retry", 503 to "busy", 200 to "malformed", 200 to "a".repeat(COMMUNITY_MAX_BYTES + 1))) {
            val requests = mutableListOf<String>()
            val miss = mockedSources(requests, kugouCode = code, kugouBody = bodyText)
                .fetch("Fixture", "Example", "", 60f, LyricsMode.Replacement) { error("Yandex forbidden") }
            assertNull(miss.lyrics)
            assertTrue(miss.details.any { it.startsWith("kugou:") })
            assertEquals(1, requests.count { "api.betterlyrics" in it })
        }
    }

    @Test fun unisonIsLastFallbackAndCreditsAreRequired() {
        val body = """{"success":true,"data":{"videoId":"fixture_ID","song":"Fixture","artist":"Example","album":"QA","duration":60,"format":"lrc","lyrics":"[00:02.30]fixture beta","submitter":{"keyId":"fixture-key","displayName":"Fixture curator"}}}"""
        for (mode in LyricsMode.entries) {
            val requests = mutableListOf<String>()
            val hit = mockedSources(requests, unisonCode = 200, unisonBody = body)
                .fetch("Fixture", "Example", "QA", 60f, mode) { assertEquals(LyricsMode.Normal, mode); null }
            assertEquals("Unison", hit.lyrics?.source)
            assertEquals("Fixture curator", hit.lyrics?.credit?.name)
            assertEquals(listOf("api.betterlyrics.org/kugou/getLyrics", "unison.betterlyrics.org/lyrics"), requests.takeLast(2))
        }
        val requests = mutableListOf<String>()
        val disabled = mockedSources(requests, unisonCode = 200, unisonBody = body, unisonEligible = false)
            .fetch("Fixture", "Example", "QA", 60f, LyricsMode.Replacement) { error("Yandex forbidden") }
        assertNull(disabled.lyrics)
        assertFalse(requests.any { "unison" in it })
        val noCredit = mockedSources(mutableListOf(), unisonCode = 200, unisonBody = body.replace("Fixture curator", ""))
            .fetch("Fixture", "Example", "QA", 60f, LyricsMode.Replacement) { error("Yandex forbidden") }
        assertNull(noCredit.lyrics)
        for ((code, bodyText) in listOf(429 to "retry", 503 to "busy", 200 to """{"success":false}""")) {
            val outage = mockedSources(mutableListOf(), unisonCode = code, unisonBody = bodyText)
                .fetch("Fixture", "Example", "QA", 60f, LyricsMode.Replacement) { error("Yandex forbidden") }
            assertNull(outage.lyrics)
            assertTrue(outage.details.any { it.startsWith("unison:") })
        }
        val removed = mockedSources(mutableListOf(), unisonCode = 404)
            .fetch("Fixture", "Example", "QA", 60f, LyricsMode.Replacement) { error("Yandex forbidden") }
        assertNull(removed.lyrics)
        assertTrue(removed.details.isEmpty())
    }

    @Test fun cancellationDuringCommunityLookupCannotContinueOrPublish() {
        for (provider in listOf("api.betterlyrics.org/kugou/getLyrics", "unison.betterlyrics.org/lyrics")) {
            val requests = mutableListOf<String>()
            val cancellation = LyricsCancellation()
            try {
                mockedSources(requests, cancellation = cancellation, cancelAt = provider)
                    .fetch("Fixture", "Example", "QA", 60f, LyricsMode.Replacement, cancellation = cancellation) {
                        error("Yandex forbidden")
                    }
                error("Expected cancellation")
            } catch (_: CancellationException) {
                assertEquals(provider, requests.last())
            }
        }
    }

    @Test fun cancelStopsProviderChain() {
        val requests = mutableListOf<String>()
        val cancellation = LyricsCancellation()
        try {
            mockedSources(requests, cancellation = cancellation).fetch("Fixture", "Example", "", 60f,
                LyricsMode.Replacement, cancellation = cancellation) { error("Yandex forbidden") }
            error("Expected cancellation")
        } catch (_: CancellationException) {
            assertEquals(listOf("lrclib.net/api/get"), requests)
        }
    }

    /** Живая проверка источников: `LUNAVO_LYRICS_LIVE=1 ./gradlew :app:testDebugUnitTest`. */
    @Test
    fun liveSourcesFindAKnownSong() {
        assumeTrue(System.getenv("LUNAVO_LYRICS_LIVE") == "1")
        var token: Pair<String?, Long>? = null
        val sources = LyricsSources(OkHttpClient(), { token }, { value, expires -> token = value to expires })
        for ((title, artist, duration) in listOf(Triple("Creep", "Radiohead", 238f), Triple("Группа крови", "Кино", 286f))) {
            val result = sources.fetch(title, artist, "", duration) { null }
            println("$artist — $title: ${result.lyrics?.source} ${result.lyrics?.kind} строк ${result.lyrics?.lines?.size} ошибки ${result.details}")
            println("   " + result.lyrics?.lines?.take(3)?.joinToString(" | ") { line -> line.words.joinToString("") { it.text } })
            assertNotNull(result.lyrics)
        }
    }
}
