package app.lunavo.android.data

import app.lunavo.android.api.ApiException
import app.lunavo.android.api.YandexApi
import app.lunavo.android.api.fixtureYmConfig
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.*
import org.junit.Test

class PlaylistApiTest {
    private val ordinary = """{"result":{"uid":12,"kind":1000,"revision":7,"collective":false}}"""
    @Test fun deletePostsExactOwnPlaylistEndpointWithoutAnyRemoteTraffic() = runBlocking {
        var requests = 0
        val client = OkHttpClient.Builder().addInterceptor { chain ->
            val req = chain.request()
            requests++
            assertEquals(if (requests == 1) "GET" else "POST", req.method)
            assertEquals("/users/12/playlists/1000" + if (requests == 1) "" else "/delete", req.url.encodedPath)
            assertEquals("OAuth fixture-only", req.header("Authorization"))
            Response.Builder().request(req).protocol(Protocol.HTTP_1_1).code(200).message("OK")
                .body((if (requests == 1) ordinary else """{"result":"ok"}""").toResponseBody()).build()
        }.build()
        val api = YandexApi(client, fixtureYmConfig()).apply { token = "fixture-only" }
        api.playlistDelete("12", "1000")
        assertEquals(2, requests)
    }

    @Test fun malformedOrApiFailureCannotBeMistakenForSuccessfulDeletion() = runBlocking {
        for ((code, body) in listOf(
            200 to "<html>unexpected response</html>",
            200 to """{"error":{"name":"denied","message":"not allowed"}}""",
            200 to """{"result":false}""",
            200 to "{}",
            403 to """{"error":"forbidden"}""",
        )) {
            val client = OkHttpClient.Builder().addInterceptor { chain ->
                Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1).code(if (chain.request().method == "GET") 200 else code).message("fixture")
                    .body((if (chain.request().method == "GET") ordinary else body).toResponseBody()).build()
            }.build()
            val failure = runCatching { YandexApi(client, fixtureYmConfig()).apply { token = "fixture-only" }.playlistDelete("12", "1000") }.exceptionOrNull()
            assertTrue("Unexpected outcome for $code $body", failure is ApiException)
        }
    }

    @Test fun invalidIdsAndLikedPlaylistNeverSendARequest() = runBlocking {
        val client = OkHttpClient.Builder().addInterceptor { error("must not send request") }.build()
        val api = YandexApi(client, fixtureYmConfig())
        for ((uid, kind) in listOf("0" to "1000", "12" to "3", "12" to "03", "12" to "..")) {
            assertTrue(runCatching { api.playlistDelete(uid, kind) }.exceptionOrNull() is IllegalArgumentException)
        }
    }

    @Test fun noDeleteForChangedOwnershipOrCollaborativeList() = runBlocking {
        for (detail in listOf("""{"uid":13,"kind":1000}""", """{"uid":12,"kind":1000,"collective":true}""",
            """{"uid":12,"kind":1000,"coauthors":[42]}""", """{"uid":12,"kind":1000,"coauthors":"unknown"}""")) {
            val client = OkHttpClient.Builder().addInterceptor { c ->
                assertEquals("GET", c.request().method)
                Response.Builder().request(c.request()).protocol(Protocol.HTTP_1_1).code(200).message("fixture")
                    .body("""{"result":$detail}""".toResponseBody()).build()
            }.build()
            val api = YandexApi(client, fixtureYmConfig()).apply { token = "fixture" }
            assertTrue(runCatching { api.playlistDelete("12","1000") }.exceptionOrNull() is java.io.IOException)
        }
    }

    @Test fun mutationNeverReplaysOnTransientServerError() = runBlocking {
        var requests = 0
        val client = OkHttpClient.Builder().addInterceptor { c ->
            requests++
            assertTrue(c.request().body!!.isOneShot())
            Response.Builder().request(c.request()).protocol(Protocol.HTTP_1_1).code(503).message("fixture")
                .body("{}".toResponseBody()).build()
        }.build()
        assertTrue(runCatching { YandexApi(client, fixtureYmConfig()).playlistCreate("12","fixture") }.isFailure)
        assertEquals(1,requests)
    }
}
