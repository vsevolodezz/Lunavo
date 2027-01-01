package app.lunavo.android.data

import app.lunavo.android.api.*
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.*
import okhttp3.*
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer
import org.junit.Assert.*
import org.junit.Test

class DiscoveryContractTest {
    private val json = Json
    private fun fixture(block: (Request) -> Pair<Int,String>): YandexApi {
        val client = OkHttpClient.Builder().addInterceptor { c ->
            val r = c.request()
            val (code, body) = block(r)
            Response.Builder().request(r).protocol(Protocol.HTTP_1_1).code(code).message("fixture").body(body.toResponseBody()).build()
        }.build()
        return YandexApi(client, fixtureYmConfig()).apply { token = "fixture" }
    }
    private fun Request.contents() = Buffer().also { body!!.writeTo(it) }.readUtf8()

    @Test fun draftIsAnInvitationOnlyAndAcceptanceComesFromAnAuthenticatedRefresh() = runBlocking {
        var calls = 0
        val a = fixture {
            assertEquals("GET", it.method); assertEquals("/wave/rooms", it.url.encodedPath)
            200 to """{"result":[{"id":"r","status":"${if (calls++ == 0) "DRAFT" else "ENABLED"}","owner":{"uid":12,"status":"ACTIVE"},"wave":{"seeds":["user:123"]}}]}"""
        }
        val first = a.rooms("12", a.authEpoch).single(); assertTrue(first.draft); assertNull(first.seeds)
        var clipboard = ""; first.ownDraftInvite!!.copy(true, true) { clipboard = it }
        assertEquals("https://music.yandex.ru/multivibe/r", clipboard); assertEquals(1,calls)
        val second = a.rooms("12", a.authEpoch).single(); assertFalse(second.draft); assertNull(second.ownDraftInvite); assertNotNull(second.seeds)
        for (fields in listOf("", """, "owner":{"uid":13}""", """, "owner":{"uid":12},"members":[{"uid":12,"status":"INACTIVE_EXIT"}]""")) {
            val row = RoomInfo.parse(json.parseToJsonElement("""{"id":"r","status":"DRAFT"$fields}"""), "12")!!
            assertTrue(row.draft); assertNull(row.ownDraftInvite); assertNull(row.seeds); assertEquals(fields.isEmpty(), row.receiptAllowed)
        }
    }

    @Test fun retriesOnlyMissingLikesAndPreservesAlbumOrderUnavailableAndMembership() = runBlocking {
        val calls = mutableListOf<String>()
        val a = fixture { request ->
            calls += request.url.encodedPath
            if (calls.size == 1) {
                assertEquals("GET",request.method)
                200 to """{"result":{"library":{"tracks":[{"id":2,"albumId":20},{"id":1,"albumId":15},{"id":1,"albumId":10},{"id":3},{"id":4},{"id":5},{"id":1,"albumId":10},{"id":"broken,batch"}]}}}"""
            } else {
                val keys = (request.body as FormBody).value(0)
                if (calls.size == 2) {
                    assertEquals("2:20,1:15,1:10,3,4,5", keys)
                    200 to """{"result":[null,{"id":3,"available":false},{"id":2,"title":"Wrong edition","albums":[{"id":19}]},{"id":1,"title":"Both albums","albums":[{"id":15,"title":"First"},{"id":10,"title":"Other"}]},{"id":4,"title":"Hidden","available":false},{"id":99,"title":"Not liked"}]}"""
                } else {
                    assertEquals("2:20,5",keys)
                    200 to """{"result":[{"id":2,"title":"Right edition","albums":[{"id":20}]}]}"""
                }
            }
        }
        val result = a.likedCollection("12",a.authEpoch); assertEquals(8,result.refs.size)
        assertEquals(listOf("2:20","1:15","1:10","4","1:10"),result.tracks().map { it.fullId })
        assertEquals("Other", result.models["1:10"]!!.album)
        assertFalse(result.models["4"]!!.available); assertEquals(2 to 1,result.missingCounts())
        assertEquals(listOf("/users/12/likes/tracks","/tracks","/tracks"),calls)
        val updated = result.changed("1:10",result.models["1:10"]!!,false)
        assertTrue("1:15" in updated.refs); assertTrue("5" in updated.refs); assertFalse("1:10" in updated.refs)
    }

    @Test fun oneHundredFiftyLikesNeverDropsTheSevenUnresolvedOrClaimsTheyAreDenied() = runBlocking {
        val ids = (1..150).map(Int::toString); val requests = mutableListOf<List<String>>()
        val result = LikedCollection.hydrate(ids) { batch ->
            requests += batch
            buildJsonArray { for (id in batch.reversed().filter { it.toInt() <= 143 }) add(buildJsonObject { put("id",id);put("title","Fixture") }) }
        }
        assertEquals(ids, result.refs); assertEquals(ids.take(143),result.tracks().map { it.id }); assertEquals(7 to 0,result.missingCounts())
        assertEquals(listOf(100,50,7),requests.map { it.size }); assertEquals(ids.takeLast(7),requests.last())
    }

    @Test fun partialBatchFailureKeepsConfirmedRowsButTotalOutageDoesNotOverwriteSnapshot() = runBlocking {
        val ids = (1..102).map(Int::toString)
        val partial = LikedCollection.hydrate(ids) { batch ->
            if ("101" in batch) throw java.io.IOException("offline fixture")
            buildJsonArray { for (id in batch) add(buildJsonObject { put("id",id);put("title","Fixture") }) }
        }
        assertEquals(102,partial.refs.size); assertEquals(100,partial.tracks().size); assertEquals(2 to 0,partial.missingCounts())
        assertTrue(runCatching { LikedCollection.hydrate(ids) { throw java.io.IOException("offline") } }.isFailure)
        val sparse = LikedCollection.hydrate(listOf("7:21", "7:22")) {
            json.parseToJsonElement("""[{"id":7,"albumId":21,"title":"Explicit"},{"id":"7:22","albumId":23,"title":"Conflict"}]""").jsonArray
        }
        assertEquals(listOf("7:21"), sparse.tracks().map { it.fullId }); assertEquals(1 to 0, sparse.missingCounts())
    }

    @Test fun accountAndTrackPreferencesRequireServerIdentityAndRevision() = runBlocking {
        val bodies = listOf("""{"result":{"revision":0}}""", """{"result":{"revision":"11"}}""",
            """{"result":{"revision":false}}""", """{"result":{"revision":1,"success":false}}""",
            """{"result":{"revision":3},"error":{"name":"denied"}}""", """{"result":"ok"}""", "{}")
        for ((index,body) in bodies.withIndex()) {
            var calls=0
            val api = fixture { request ->
                calls++
                assertEquals("/users/12/likes/tracks/add-multiple",request.url.encodedPath)
                assertTrue(request.body!!.isOneShot()); assertEquals("track-ids=1%3A2",request.contents())
                200 to body
            }
            val epoch = api.authEpoch
            assertEquals(index < 2,runCatching { api.setLiked("12","1:2",true,epoch) }.isSuccess)
            api.token = "another-account"
            assertTrue(runCatching { api.setLiked("12","1:2",true,epoch) }.isFailure)
            assertTrue(runCatching { api.setLiked("12","1,2",true) }.isFailure)
            assertEquals(1,calls)
        }
        for ((body,allowed) in listOf("""{"result":{"account":{"uid":12}}}""" to true,
            """{"result":{}}""" to false, """{"result":{"account":{"uid":0}}}""" to false)) {
            val api = fixture { 200 to body }
            assertEquals(allowed,runCatching { api.accountStatus() }.isSuccess)
        }
    }

    @Test fun qualifiedHistoryHydrationUsesOnlyMatchingEditionsAndScopesDenial() = runBlocking {
        fun row(album: Int, model: String? = null) = """{"type":"track","data":{"itemId":{"trackId":5,"albumId":$album}${model?.let{",\"fullModel\":$it"}.orEmpty()}}}"""
        val blocked = row(10,"""{"id":5,"available":false,"albums":[{"id":10}]}""")
        val available = row(20,"""{"id":5,"title":"Fixture","albums":[{"id":99},{"id":20,"title":"Exact edition"}]}""")
        val wrong = row(30,"""{"id":5,"title":"Wrong edition","albums":[{"id":31}]}""")
        val calls=mutableListOf<String>()
        val api = fixture { request ->
            calls += request.url.encodedPath
            200 to when(request.url.encodedPath) {
                "/music-history" -> """{"result":{"historyTracks":[$blocked,$available,$wrong,$available]}}"""
                "/music-history/items" -> """{"result":{"items":[${row(31,"""{"id":5,"title":"Wrong edition","albums":[{"id":31}]}""")}]}}"""
                "/tracks" -> {
                    assertEquals("5:30",(request.body as FormBody).value(0))
                    """{"result":[{"id":5,"title":"Still wrong","albums":[{"id":31}]}]}"""
                }
                else -> error("unexpected fixture request")
            }
        }
        val result = api.cloudHistory("12",api.authEpoch)
        assertEquals(listOf("5:20","5:20"),result.map { it.fullId })
        assertEquals("Exact edition",result.first().album)
        assertEquals(listOf("/music-history","/music-history/items","/tracks"),calls)
    }

    @Test fun browsesServerListsAndMutatesOnlyArtistDislikes() = runBlocking {
        val paths = mutableListOf<String>()
        val a = fixture {
            paths += it.url.encodedPath
            200 to when(it.url.encodedPath) {
                "/tracks/1/similar" -> """{"result":{"similarTracks":[{"id":2,"title":"Fixture"}]}}"""
                "/artists/4/similar" -> """{"result":{"similarArtists":[{"id":3,"name":"Fixture"}]}}"""
                "/users/12/dislikes/artists" -> """{"result":[{"id":4,"name":"Fixture"}]}"""
                else -> { assertEquals("artist-ids=4",it.contents()); assertEquals("POST",it.method); """{"result":"ok"}""" }
            }
        }
        assertEquals(listOf("2"),a.similarTracks("1").map{it.id})
        assertEquals(listOf("3"),a.similarArtists("4").map{it.id})
        assertEquals(listOf("4"),a.excludedArtists("12",a.authEpoch).map{it.id})
        a.excludeArtist("12",a.authEpoch,"4",true)
        a.excludeArtist("12",a.authEpoch,"4",false)
        assertEquals(listOf("/users/12/dislikes/artists/add-multiple","/users/12/dislikes/artists/remove"),paths.takeLast(2))
    }

    @Test fun rejectsAmbiguousArtistMutationAndStaleOrInvalidTargets() = runBlocking {
        var requests = 0
        val a = fixture { requests++; 200 to """{"result":true}""" }
        assertTrue(runCatching { a.excludeArtist("12",a.authEpoch,"4",true) }.isFailure)
        val old = a.authEpoch; a.token = "new-fixture"
        assertTrue(runCatching { a.excludeArtist("12",old,"4",true) }.isFailure)
        assertTrue(runCatching { a.similarArtists("../other") }.isFailure)
        assertEquals(1,requests)
    }

    @Test fun readsCloudInOccurrenceOrderAndUsesOnlyConfirmedMetadata() = runBlocking {
        val r1 = """{"type":"track","data":{"itemId":{"trackId":1},"fullModel":{"id":1,"title":"First"}}}"""
        val r2 = """{"type":"track","data":{"itemId":{"trackId":2},"fullModel":{"id":9,"title":"Wrong"}}}"""
        val blocked = """{"type":"track","data":{"itemId":{"trackId":4},"fullModel":{"id":4,"title":"Unavailable","available":false}}}"""
        val calls = mutableListOf<String>()
        val a = fixture {
            calls += it.url.encodedPath
            if (it.url.encodedPath == "/music-history") {
                assertEquals("100",it.url.queryParameter("fullModelsCount"))
                assertEquals("no-cache, no-store",it.header("Cache-Control"))
                200 to """{"result":{"historyTabs":[{"items":[{"tracks":[$r1,$r2,$blocked,$r1]}]}]}}"""
            } else {
                assertEquals("track-ids=2&with-positions=True",it.contents())
                200 to """{"result":[{"id":2,"title":"Second"}]}"""
            }
        }
        assertEquals(listOf("1","2","1"), a.cloudHistory("12",a.authEpoch).map{it.id})
        assertEquals(listOf("/music-history","/tracks"),calls)
    }

    @Test fun qualifiedSparseRowsHydrateFromHistoryItemsWithoutGuessingAlbums() = runBlocking {
        var requests = 0
        val row = """{"type":"track","data":{"itemId":{"trackId":"5","albumId":"52"}}}"""
        val a = fixture {
            requests++
            if (it.url.encodedPath == "/music-history") 200 to """{"result":{"historyTracks":[$row]}}"""
            else {
                assertEquals("/music-history/items", it.url.encodedPath)
                assertEquals(json.parseToJsonElement("""{"items":[$row]}"""), json.parseToJsonElement(it.contents()))
                200 to """{"result":{"items":[{"type":"track","data":{"itemId":{"trackId":"5","albumId":"52"},"fullModel":{"id":"5","title":"Fixture","albums":[{"id":"52"}]}}}]}}"""
            }
        }
        assertEquals(listOf("5:52"), a.cloudHistory("12",a.authEpoch).map { it.fullId })
        assertEquals(2, requests)
    }

    @Test fun playIsScopedModernSingleWriteAndNeverReplayed() = runBlocking {
        var requests = 0
        val event = buildJsonObject { put("trackId","1"); put("playId","episode"); put("totalPlayedSeconds",29.5) }
        val a = fixture {
            requests++
            assertTrue(it.body!!.isOneShot()); assertEquals("POST",it.method); assertEquals("/plays",it.url.encodedPath); assertEquals("12",it.header("X-Yandex-Music-Multi-Auth-User-Id"))
            assertEquals("OAuth fixture",it.header("Authorization"));assertNotNull(it.url.queryParameter("clientNow"))
            assertEquals(event,json.parseToJsonElement(it.contents()).jsonObject["plays"]!!.jsonArray.single())
            if (requests == 1) 503 to "{}" else 200 to """{"result":{"error":"denied"}}"""
        }
        assertTrue(runCatching { a.reportPlay("12",a.authEpoch,event) }.isFailure); assertEquals(1,requests)
        assertTrue(runCatching { a.reportPlay("12",a.authEpoch,event) }.isFailure); assertEquals(2,requests)
        ListeningMetadata.requireAck("")
    }

    @Test fun cadenceUsesMeasuredTimeAndHalfwayIsNotAUniversalAcceptanceThreshold() {
        val c = ListenCadence(100.0)
        assertNull(c.checkpoint(29.99,false));assertEquals(30.0,c.checkpoint(30.0,false))
        assertNull(c.checkpoint(49.99,false));assertEquals(50.0,c.checkpoint(50.01,false))
        assertNull(c.checkpoint(50.01,false));assertEquals(50.0,c.checkpoint(50.01,true))
        val s = ListenCadence(18.0); assertEquals(9.0,s.checkpoint(9.0,false))
        assertNull(s.checkpoint(Double.NaN,true))
    }

    @Test fun inviteCopiesOnlyTheCanonicalLinkOfTheSingleCreateResponse() = runBlocking {
        var calls = 0
        val a = fixture {
            calls++; assertEquals("POST", it.method); assertEquals("/wave/rooms", it.url.encodedPath)
            assertTrue(it.body!!.isOneShot()); assertEquals("", it.contents())
            200 to """{"result":{"id":"aB-9._~!'()*:/?#%я","status":"DRAFT","url":"https://wrong.invalid/link"}}"""
        }
        val invite = a.createRoomInvite("12", a.authEpoch)
        var clipboard = "previous"
        assertEquals(RoomInvite.Copy.STALE, invite.copy(false, true) { fail("stale account") })
        assertEquals(RoomInvite.Copy.RETRY, invite.copy(true, false) { fail("background") })
        assertEquals(RoomInvite.Copy.RETRY, invite.copy(true, true) { throw SecurityException() })
        assertEquals("previous", clipboard)
        assertEquals(RoomInvite.Copy.COPIED, invite.copy(true, true) { clipboard = it })
        assertEquals("https://music.yandex.ru/multivibe/aB-9._~!'()*%3A%2F%3F%23%25%D1%8F", clipboard)
        assertEquals(1, calls) // no retry, enter, playback or share API
    }

    @Test fun rejectsUnknownResultsStaleResponsesAndAmbiguousWrites() = runBlocking {
        val responses = listOf("{}", "null", """{"id":"not-a-create"}""", """{"result":true}""",
            """{"result":{"id":12}}""", """{"result":{"url":"https://wrong.invalid"}}""",
            """{"error":{"name":"limit"},"result":{"id":"drop"}}""", """{"result":{"error":true,"id":"drop"}}""")
        responses.forEach { assertNull(RoomInvite.fromCreate(json.parseToJsonElement(it))) }
        for (id in listOf("", ".", "..", " x", "x\n", "x\u0000", "x\uFEFF", "x\uD800", "x".repeat(1025), "é".repeat(513))) {
            assertNull(RoomInvite.fromCreate(buildJsonObject { put("result", buildJsonObject { put("id", id) }) }))
        }
        lateinit var a: YandexApi
        var calls = 0
        a = fixture {
            calls++; if (calls == 1) 503 to "{}" else {
                a.token = "another-account"; 200 to """{"result":{"id":"drop"}}"""
            }
        }
        val epoch = a.authEpoch
        assertTrue(runCatching { a.createRoomInvite("12", epoch) }.isFailure); assertEquals(1, calls)
        assertTrue(runCatching { a.createRoomInvite("12", epoch) }.isFailure); assertEquals(2, calls)
        assertTrue(runCatching { a.createRoomInvite("12", epoch) }.isFailure); assertEquals(2, calls)
    }

    @Test fun checkingRoomDoesNotJoinOrStartPlaybackAndMembershipFailsClosed() = runBlocking {
        val raw = """{"id":"r","name":"Fixture","status":"ENABLED","owner":{"uid":12,"status":"ACTIVE"},"members":[{"uid":12,"status":"INACTIVE_EXIT"}],"wave":{"seeds":["user:123"]}}"""
        var calls = 0
        val a = fixture { calls++;assertEquals("GET",it.method);assertEquals("/wave/rooms/r",it.url.encodedPath);200 to """{"result":$raw}""" }
        assertNull(a.room("12",a.authEpoch,"r").seeds);assertEquals(1,calls)
        assertNotNull(RoomInfo.parse(json.parseToJsonElement(raw.replace("INACTIVE_EXIT","ACTIVE")),"12")!!.seeds)
        assertTrue(runCatching { a.room("12",a.authEpoch,"../danger") }.isFailure)
        assertEquals(1,calls)
    }

    @Test fun jointWaveAccessDependsOnOwnMembershipAndSeedsNotOtherListenersPresence() = runBlocking {
        fun row(status: String = "ENABLED", own: String = "ACTIVE", other: String? = null,
                seeds: String = """["user:123","user:456"]""") = """{
                "id":"r","status":"$status","owner":{"uid":12,"status":"ACTIVE"},
                "members":[{"uid":12,"status":"$own","online":false}${other?.let { ",$it" }.orEmpty()}],
                "wave":{"seeds":$seeds},"onlineCount":0,"activeListeners":[]}"""
        val others = listOf(null,
            """{"uid":13,"online":false}""",
            """{"uid":13,"status":"INACTIVE_SUBSCRIPTION","online":false}""",
            """{"uid":13,"status":"ACTIVE","online":false}""")
        val accepted = others.map { row(other = it) }
        val denied = listOf(row(status="DRAFT"), row(own="INACTIVE_EXIT"), row(seeds="[]"),
            row().replace("\"uid\":12,\"status\":\"ACTIVE\"", "\"uid\":14,\"status\":\"ACTIVE\""))
        var response = accepted.first()
        var calls = 0
        val api = fixture { request ->
            calls++
            assertEquals("GET", request.method)
            assertEquals("/wave/rooms/r", request.url.encodedPath)
            200 to """{"result":$response}"""
        }
        // Same metadata entry point used by the independent access check and explicit play action.
        for (raw in accepted) {
            response = raw
            val detail = api.room("12", api.authEpoch, "r")
            assertFalse(detail.draft)
            assertEquals(listOf("user:123", "user:456"), detail.seeds)
        }
        for (raw in denied) {
            response = raw
            assertNull(api.room("12",api.authEpoch,"r").seeds)
        }
        assertEquals(accepted.size + denied.size,calls) // no join, play, presence check, or synchronization
    }

    @Test fun legacyHistoryMigrationIsRestrictedToTheSignedInAccountAndExactOwnedFiles() {
        val dir = java.nio.file.Files.createTempDirectory("legacy-cloud-history").toFile()
        try {
            val files = listOf("cloud-history-12.json","cloud-history-12.json.part","cloud-history-13.json","library-12.json","saved-track","cloud-history-120.json")
            for (file in files) java.io.File(dir,file).writeText("fixture")
            discardLegacyCloudHistory(dir, "../12")
            assertEquals(files.toSet(), dir.list()!!.toSet())
            discardLegacyCloudHistory(dir, "12")
            assertEquals(files.drop(2).toSet(), dir.list()!!.toSet())
        } finally { dir.deleteRecursively() }
    }

    @Test fun logicalApiErrorsAndUnexpectedBodiesNeverMasqueradeAsEmptyServerLists() = runBlocking {
        val bodies = listOf("""{"result":{"similarArtists":[]},"error":{"name":"denied"}}""", "<html>gateway</html>")
        for (body in bodies) {
            val a = fixture { 200 to body }
            assertTrue(runCatching { a.similarArtists("1") }.isFailure)
        }
        val a = fixture { 200 to """{"result":5}""" }
        assertTrue(runCatching { a.excludedArtists("12",a.authEpoch) }.exceptionOrNull() is ApiException)
    }

    @Test fun malformedMembershipDoesNotFallBackToOwnerAndPrivateSessionUsesIncognito() = runBlocking {
        val raw = """{"id":"r","status":"ENABLED","owner":{"uid":12,"status":"ACTIVE"},"members":[null],"wave":{"seeds":["user:123"]}}"""
        assertNull(RoomInfo.parse(json.parseToJsonElement(raw),"12")!!.seeds)
        val a = fixture {
            assertEquals("/rotor/session/new", it.url.encodedPath)
            val payload = json.parseToJsonElement(it.contents()).jsonObject
            assertEquals(JsonPrimitive(true),payload["incognito"])
            assertFalse(payload.containsKey("queue"))
            200 to """{"result":{"radioSessionId":"fixture","batchId":"b","sequence":[]}}"""
        }
        a.rotorSessionNew(listOf("user:123"),emptyList(),privateRoom = true)
        assertFalse(validRotorSessionId("../other"))
        assertTrue(validRotorSessionId("fixture-session:3"))
    }

    @Test fun rotorFeedbackNeverRetriesAndRejectsAnOldAccountGeneration() = runBlocking {
        var requests = 0
        val a = fixture {
            requests++
            assertEquals("/rotor/session/fixture/feedback", it.url.encodedPath)
            assertTrue(it.body!!.isOneShot())
            val obj = json.parseToJsonElement(it.contents()).jsonObject
            assertEquals(JsonPrimitive("original-batch"), obj["batchId"])
            503 to "{}"
        }
        val epoch = a.authEpoch
        assertTrue(runCatching { a.rotorFeedback("fixture","trackFinished","original-batch","1",8.0,uid="12",epoch=epoch) }.isFailure)
        assertEquals(1,requests)
        a.token = "new-fixture"
        assertTrue(runCatching { a.rotorFeedback("fixture","trackFinished","original-batch","1",8.0,uid="12",epoch=epoch) }.isFailure)
        assertEquals(1,requests)
    }
}

class SearchBestMatchTest {
    @org.junit.Test fun bestOnlyResponseStillHasRenderableContent() {
        val best = app.lunavo.android.api.Best(artist = app.lunavo.android.api.Artist("1", "Исполнитель", ""))
        org.junit.Assert.assertFalse(app.lunavo.android.api.SearchResult(emptyList(),emptyList(),emptyList(),best).empty)
        org.junit.Assert.assertTrue(app.lunavo.android.api.SearchResult(emptyList(),emptyList(),emptyList()).empty)
    }
}

class CatalogSessionTest {
    @org.junit.Test fun sameSessionSurvivesRotationAndPreviousAccountsNeverLeakQueriesOrJobs() {
        val root = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Job())
        val cache = CatalogSession(root) { scope -> scope.coroutineContext[kotlinx.coroutines.Job]!! to mutableListOf<String>() }
        val a = cache.get("1", 1)
        a.second.add("Запрос предыдущего пользователя")
        org.junit.Assert.assertSame(a,cache.get("1",1))
        val b = cache.get("2",2)
        org.junit.Assert.assertTrue(a.first.isCancelled)
        org.junit.Assert.assertTrue(b.second.isEmpty())
        org.junit.Assert.assertNotSame(b,cache.get("2",3))
        org.junit.Assert.assertTrue(b.first.isCancelled)
        val renewed = cache.get("2",3)
        cache.clear()
        org.junit.Assert.assertTrue(renewed.first.isCancelled)
        org.junit.Assert.assertNotSame(renewed,cache.get("2",3))
        root.coroutineContext[kotlinx.coroutines.Job]?.cancel()
    }
}
