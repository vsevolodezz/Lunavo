package app.lunavo.android.api

import app.lunavo.android.BuildConfig

/** Build-supplied mobile API client configuration. Values do not belong in source control. */
internal class YmClientConfig(
    val clientId: String,
    val clientSecret: String,
    val clientHeader: String,
    val signingClientHeader: String,
    val streamSigningKey: String,
    val lyricsSigningKey: String,
) {
    val configured: Boolean
        get() = listOf(clientId, clientSecret, clientHeader, signingClientHeader, streamSigningKey, lyricsSigningKey)
            .all { value -> value.isNotBlank() && value.none(Char::isISOControl) }

    fun requireConfigured() {
        if (!configured) throw ApiException(0, "missing-client-config", "В этой сборке не настроено подключение к API музыки")
    }

    companion object {
        fun fromBuildConfig() = YmClientConfig(
            clientId = BuildConfig.LUNAVO_YM_CLIENT_ID,
            clientSecret = BuildConfig.LUNAVO_YM_CLIENT_SECRET,
            clientHeader = BuildConfig.LUNAVO_YM_CLIENT,
            signingClientHeader = BuildConfig.LUNAVO_YM_SIGN_CLIENT,
            streamSigningKey = BuildConfig.LUNAVO_YM_SIGN_KEY,
            lyricsSigningKey = BuildConfig.LUNAVO_YM_LYRICS_SIGN_KEY,
        )
    }
}
