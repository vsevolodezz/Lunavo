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
    @Test fun deletePostsExactOwnPlaylistEndpointWithoutAnyRemoteTraffic() = runBlocking {
        var requests = 0
        val client = OkHttpClient.Builder().addInterceptor { chain ->
            val req = chain.request()
            requests++
            assertEquals("POST", req.method)
            assertEquals("/users/12/playlists/1000/delete", req.url.encodedPath)
            assertEquals("OAuth fixture-only", req.header("Authorization"))
            Response.Builder().request(req).protocol(Protocol.HTTP_1_1).code(200).message("OK")
                .body("{}".toResponseBody()).build()
        }.build()
        val api = YandexApi(client, fixtureYmConfig()).apply { token = "fixture-only" }
        api.playlistDelete("12", "1000")
        assertEquals(1, requests)
    }

    @Test fun malformedOrApiFailureCannotBeMistakenForSuccessfulDeletion() = runBlocking {
        for ((code, body) in listOf(
            200 to "<html>unexpected response</html>",
            200 to """{"error":{"name":"denied","message":"not allowed"}}""",
            403 to """{"error":"forbidden"}""",
        )) {
            val client = OkHttpClient.Builder().addInterceptor { chain ->
                Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1).code(code).message("fixture")
                    .body(body.toResponseBody()).build()
            }.build()
            val failure = runCatching { YandexApi(client, fixtureYmConfig()).playlistDelete("12", "1000") }.exceptionOrNull()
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
}
