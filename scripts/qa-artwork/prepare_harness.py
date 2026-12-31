#!/usr/bin/env python3
"""Create a temporary debug-only copy for actual NowPlaying screenshot QA.
Never add this harness to a signed release or start real services/login."""
import pathlib, shutil,sys
src=pathlib.Path(sys.argv[1]).resolve();dest=pathlib.Path(sys.argv[2]).resolve()
assert (src/'app/build.gradle.kts').is_file() and not dest.exists()
shutil.copytree(src,dest,ignore=shutil.ignore_patterns('build','.gradle','.kotlin','local.properties'))
def edit(rel,old,new):
 p=dest/rel;t=p.read_text();assert t.count(old)==1,(p,old);p.write_text(t.replace(old,new))
edit('app/build.gradle.kts','applicationId = "app.lunavo.android"','applicationId = "app.lunavo.android.artworkqa"')
manifest='app/src/main/AndroidManifest.xml'
edit(manifest,'<manifest xmlns:android="http://schemas.android.com/apk/res/android">','<manifest xmlns:android="http://schemas.android.com/apk/res/android" xmlns:tools="http://schemas.android.com/tools">')
edit(manifest,'<uses-permission android:name="android.permission.INTERNET" />','<uses-permission android:name="android.permission.INTERNET" tools:node="remove" />')
edit(manifest,'<activity\n            android:name=".MainActivity"','<activity android:name=".ArtworkQaActivity" android:exported="true" />\n        <activity\n            android:name=".MainActivity"')
main=dest/'app/src/main/kotlin/app/lunavo/android'
app=main/'App.kt';t=app.read_text();begin=t.index('    override fun onCreate() {');end=t.index('    private fun onNetwork()',begin);t=t[:begin]+'''    override fun onCreate() {
        super.onCreate()
        getSharedPreferences("fck-censor-v3", android.content.Context.MODE_PRIVATE).edit().putBoolean("enabled", false).apply()
    }

'''+t[end:];old='ImageLoader.Builder(context).crossfade(true).build()';assert t.count(old)==1;t=t.replace(old,'ImageLoader.Builder(context).components { add(ArtworkFixtureFetcher.Factory()) }.crossfade(false).build()');app.write_text(t)
# Only the disposable QA copy can return these fixtures. The INTERNET permission is absent.
lyrics=main/'lyrics/LyricsStore.kt';t=lyrics.read_text();marker='        if (track.id != query.trackId || current == query && !force) return';assert t.count(marker)==1
t=t.replace(marker,marker+"""
        if (track.id == "synthetic-sync" || track.id == "synthetic-plain") {
            val rows = listOf("Первая тестовая строка", "Проверка второго ряда", "Спокойное начертание", "Длинная тестовая строка для проверки корректного переноса",
                "Строка для прокрутки", "Продолжение примера", "Строка перед краем", "Восьмая строка", "Девятая строка", "Конец примера")
            val result = if (track.id == "synthetic-plain") Lyrics(source = "QA", kind = "plain", plainText = rows.joinToString("\\n"))
                else Lyrics(source = "QA", kind = "line", lines = rows.mapIndexed { i, text ->
                    val t = i * 5f
                    val parts = text.split(' ')
                    val tokens = parts.mapIndexed { j, part -> if (j == parts.lastIndex) part else part + " " }
                    val step = 5f / tokens.size
                    LyricLine(t, t + 5f, tokens.mapIndexed { j, token -> LyricWord(token, t + step*j, t + step*(j+1)) })
                })
            _state.value = LyricsState.Found(query, result)
            return
        }
""");lyrics.write_text(t)
# Set only the QA copy's reported playhead to a middle lyric for past/current/upcoming comparison.
edit('app/src/main/kotlin/app/lunavo/android/playback/PlayerConnection.kt',
     'package app.lunavo.android.playback',
     'package app.lunavo.android.playback\n\nimport app.lunavo.android.ArtworkQaActivity')
edit('app/src/main/kotlin/app/lunavo/android/playback/PlayerConnection.kt',
     'val positionMs: Long get() = controller?.currentPosition ?: 0',
     'val positionMs: Long get() = ArtworkQaActivity.fixturePositionMs')
(main/'ArtworkQaActivity.kt').write_text('''package app.lunavo.android

import android.graphics.Bitmap
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import coil3.ImageLoader
import coil3.Uri
import coil3.asImage
import coil3.decode.DataSource
import coil3.fetch.Fetcher
import coil3.fetch.FetchResult
import coil3.fetch.ImageFetchResult
import coil3.request.Options
import app.lunavo.android.api.Track
import app.lunavo.android.playback.PlayerState
import app.lunavo.android.ui.LunavoTheme
import app.lunavo.android.ui.NowPlaying

/** Synthetic 247px square; no Internet, no songs, tokens or real cover data. */
class ArtworkFixtureFetcher : Fetcher {
    override suspend fun fetch(): FetchResult {
        val pixels = Bitmap.createBitmap(247, 247, Bitmap.Config.ARGB_8888)
        pixels.eraseColor(Color.rgb(250, 18, 110))
        return ImageFetchResult(pixels.asImage(), false, DataSource.MEMORY)
    }
    class Factory : Fetcher.Factory<Uri> {
        override fun create(data: Uri, options: Options, imageLoader: ImageLoader): Fetcher? =
            if (data.scheme == "https" && data.authority == "fixture.invalid") ArtworkFixtureFetcher() else null
    }
}

class ArtworkQaActivity : ComponentActivity() {
    companion object { var fixturePositionMs: Long = 0L }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as App
        val mode = intent.getStringExtra("fixture").orEmpty().takeIf { it == "sync" || it == "plain" }.orEmpty()
        fixturePositionMs = if (mode == "sync") 17200L else 0L
        val track = Track(id = "synthetic" + if (mode.isEmpty()) "" else "-$mode", title = "Синтетическая обложка", artists = "Проверка качества", coverUri = "fixture.invalid/art/247x247", durationMs = 217000L)
        val state = PlayerState(track = track, durationMs = track.durationMs, playing = false, hasPrevious = true, hasNext = true, attemptIdentity = "visual-only")
        setContent {
            var tab by remember { mutableStateOf(if (mode.isEmpty()) "" else "lyrics") }
            LunavoTheme("", true, app.settings, 1) {
                CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onSurface) {
                    NowPlaying(true, Offset.Zero, state, app, 1, tab, { tab = it }, {}, {})
                }
            }
        }
    }
}
''')
print('Prepared isolated debug-only artwork QA copy')
