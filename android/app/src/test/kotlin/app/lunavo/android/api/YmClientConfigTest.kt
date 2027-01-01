package app.lunavo.android.api

import app.lunavo.android.BuildConfig
import java.util.Base64
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.runBlocking
import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.Assert.*
import org.junit.Test

/** Non-credential fixture exclusively for local synthetic HTTP tests. */
internal fun fixtureYmConfig() = YmClientConfig(
    clientId = "fixture-id",
    clientSecret = "fixture-only",
    clientHeader = "fixture-android",
    signingClientHeader = "fixture-desktop",
    streamSigningKey = "fixture-stream",
    lyricsSigningKey = "fixture-lyrics",
)

class YmClientConfigTest {
    private fun response(request: Request, body: String) = Response.Builder().request(request)
        .protocol(Protocol.HTTP_1_1).code(200).message("Fixture").body(body.toResponseBody()).build()

    private fun signature(key: String, message: String): String =
        Base64.getEncoder().encodeToString(Mac.getInstance("HmacSHA256").apply {
            init(SecretKeySpec(key.toByteArray(), "HmacSHA256"))
        }.doFinal(message.toByteArray()))

    @Test fun buildConfigurationMapsEachNamedFieldWithoutLoggingValues() {
        val c = YmClientConfig.fromBuildConfig()
        // Boolean comparisons only: failure reports must not print build credentials.
        assertTrue("CLIENT_ID field mapping", c.clientId == BuildConfig.LUNAVO_YM_CLIENT_ID)
        assertTrue("CLIENT_SECRET field mapping", c.clientSecret == BuildConfig.LUNAVO_YM_CLIENT_SECRET)
        assertTrue("CLIENT field mapping", c.clientHeader == BuildConfig.LUNAVO_YM_CLIENT)
        assertTrue("SIGN_CLIENT field mapping", c.signingClientHeader == BuildConfig.LUNAVO_YM_SIGN_CLIENT)
        assertTrue("SIGN_KEY field mapping", c.streamSigningKey == BuildConfig.LUNAVO_YM_SIGN_KEY)
        assertTrue("LYRICS_SIGN_KEY field mapping", c.lyricsSigningKey == BuildConfig.LUNAVO_YM_LYRICS_SIGN_KEY)
        val fields = listOf(c.clientId, c.clientSecret, c.clientHeader, c.signingClientHeader, c.streamSigningKey, c.lyricsSigningKey)
        assertTrue("Build configuration must be wholly configured or wholly empty", c.configured || fields.all(String::isEmpty))
    }

    @Test fun absentOrPartialConfigurationFailsLocallyBeforeAnyHTTPOrSigning() = runBlocking {
        val noNetwork = OkHttpClient.Builder().addInterceptor { error("must not send a request") }.build()
        for (c in listOf(
            YmClientConfig("", "", "", "", "", ""),
            YmClientConfig("fixture-id", "fixture-only", "fixture-android", "fixture-desktop", "fixture-stream", ""),
            YmClientConfig("fixture-id", "fixture-only", "fixture-android", "fixture-desktop", "fixture-stream", "bad\ninput"),
        )) {
            val api = YandexApi(noNetwork, c)
            assertFalse(c.configured)
            val attempts = listOf<suspend () -> Any?>(
                { api.requestDeviceCode("Fixture") },
                { api.pollDeviceToken("fixture-code") },
                { api.accountStatus() },
                { api.streamInfo("123", "nq") },
                { api.lyricsLrc("123") },
                { api.playlistDelete("12", "1000") },
            )
            for (attempt in attempts) {
                val failure = runCatching { attempt() }.exceptionOrNull() as? ApiException
                assertEquals("missing-client-config", failure?.code)
            }
        }
    }

    @Test fun deviceOAuthUsesInjectedIdentityRatherThanSourceLiterals() = runBlocking {
        val c = fixtureYmConfig()
        val client = OkHttpClient.Builder().addInterceptor { chain ->
            val req = chain.request()
            val form = okio.Buffer().also { req.body!!.writeTo(it) }.readUtf8()
            val fields = form.split('&').associate { field ->
                fun decode(value: String) = java.net.URLDecoder.decode(value, "UTF-8")
                decode(field.substringBefore('=')) to decode(field.substringAfter('='))
            }
            assertEquals("POST", req.method)
            assertEquals(c.clientId, fields["client_id"])
            when (req.url.encodedPath) {
                "/device/code" -> response(req, """{"device_code":"test-device","user_code":"test-user"}""")
                "/token" -> {
                    assertEquals(c.clientSecret, fields["client_secret"])
                    assertEquals("test-device", fields["code"])
                    response(req, """{"access_token":"test-access"}""")
                }
                else -> error("Unexpected synthetic request path")
            }
        }.build()
        val api = YandexApi(client, c)
        val code = api.requestDeviceCode("Fixture")
        assertEquals("test-device", code.deviceCode)
        assertEquals("test-access", api.pollDeviceToken(code.deviceCode))
    }

    @Test fun streamAndLyricSignaturesUseTheirSeparateInjectedKeys() = runBlocking {
        val c = fixtureYmConfig()
        val client = OkHttpClient.Builder().addInterceptor { chain ->
            val req = chain.request()
            val url = req.url
            when (url.encodedPath) {
                "/get-file-info" -> {
                    assertEquals(c.signingClientHeader, req.header("X-Yandex-Music-Client"))
                    val message = url.queryParameter("ts").orEmpty() + url.queryParameter("trackId").orEmpty() +
                        url.queryParameter("quality").orEmpty() + url.queryParameter("codecs").orEmpty().replace(",", "") +
                        url.queryParameter("transports").orEmpty()
                    assertEquals(signature(c.streamSigningKey, message).dropLast(1), url.queryParameter("sign"))
                    response(req, """{"result":{"downloadInfo":{"codec":"mp3","bitrate":192,"url":"https://fixture.invalid/audio"}}}""")
                }
                "/tracks/123/lyrics" -> {
                    assertEquals(c.clientHeader, req.header("X-Yandex-Music-Client"))
                    assertEquals(signature(c.lyricsSigningKey, "123" + url.queryParameter("timeStamp").orEmpty()), url.queryParameter("sign"))
                    response(req, """{"result":{}}""")
                }
                else -> error("Unexpected synthetic request path")
            }
        }.build()
        val api = YandexApi(client, c)
        val info = api.streamInfo("123", "nq")
        assertEquals("https://fixture.invalid/audio", info.url) // metadata only; never fetch the URL
        assertNull(api.lyricsLrc("123"))
    }
}
