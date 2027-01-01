package app.lunavo.android.api

import java.io.IOException
import java.security.SecureRandom
import java.time.Instant
import java.time.temporal.ChronoUnit
import java.util.Base64
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlin.random.Random
import kotlinx.coroutines.delay
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put
import okhttp3.Call
import okhttp3.Callback
import okhttp3.FormBody
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response

/** Ошибка API: [status] — код HTTP, [code] — имя ошибки из ответа ('authorization_pending', 'session-expired'…). */
class ApiException(val status: Int, val code: String, message: String) : IOException(message) {
    /** Плейлист изменили, пока мы держали его ревизию: 412, 409 или 400 wrong-revision. */
    val staleRevision: Boolean
        get() = status == 412 || status == 409 || (status == 400 && ("revision" in code || "revision" in message.orEmpty()))

    val unauthorized: Boolean get() = status == 401 || status == 403
}

/**
 * Клиент API Яндекс Музыки.
 *
 * Яндекс отвечает 429 «Concurrency limit exceeded», если с одним токеном одновременно идёт слишком
 * много запросов, поэтому разом уходит не больше [MAX_CONCURRENT], а 429 и 5xx повторяются
 * с нарастающей паузой.
 */
class YandexApi internal constructor(private val http: OkHttpClient, private val config: YmClientConfig) {
    constructor(http: OkHttpClient) : this(http, YmClientConfig.fromBuildConfig())

    @Volatile
    var token: String? = null
        set(value) {
            if (value != field) authEpoch++
            field = value
        }

    @Volatile internal var authEpoch = 0L
        private set
    private val writes = http.newBuilder().retryOnConnectionFailure(false).followRedirects(false).followSslRedirects(false).build()

    private fun Request.once(): Request {
        val original = body ?: return this
        // Disallow replay even if a server answers 503 with Retry-After: 0.
        val singleUse = object : okhttp3.RequestBody() {
            override fun contentType() = original.contentType()
            override fun contentLength() = original.contentLength()
            override fun isOneShot() = true
            override fun writeTo(sink: okio.BufferedSink) = original.writeTo(sink)
        }
        return newBuilder().method(method, singleUse).build()
    }

    internal fun active(epoch: Long) = token != null && epoch == authEpoch
    private fun checkAccount(uid: String, epoch: Long) {
        if (!catalogId(uid) || !active(epoch)) throw IOException("Аккаунт изменился")
    }

    private val gate = Semaphore(MAX_CONCURRENT)
    private val json = Json {
        ignoreUnknownKeys = true
        coerceInputValues = true
    }

    // --- вход: OAuth Device Flow (код на ya.ru/device) --------------------------

    suspend fun requestDeviceCode(deviceName: String): DeviceCode = oauth(
        "device/code",
        mapOf("client_id" to config.clientId, "device_id" to randomId(), "device_name" to deviceName),
        DeviceCode.serializer(),
    )

    /** null — пользователь ещё не подтвердил вход. */
    suspend fun pollDeviceToken(deviceCode: String): String? = try {
        oauth(
            "token",
            mapOf(
                "grant_type" to "device_code",
                "code" to deviceCode,
                "client_id" to config.clientId,
                "client_secret" to config.clientSecret,
            ),
            OAuthToken.serializer(),
        ).accessToken
    } catch (e: ApiException) {
        if (e.code == "authorization_pending") null else throw e
    }

    // --- аккаунт и библиотека -----------------------------------------------------

    suspend fun accountStatus(): AccountStatusDto = call(AccountStatusDto.serializer(), request("/account/status")).also {
        if (!catalogId(it.account.uid)) throw IOException("Не удалось подтвердить аккаунт")
    }

    /** Fetch collection metadata only; the likes list determines membership and display order. */
    internal suspend fun likedCollection(uid: String, epoch: Long): LikedCollection {
        checkAccount(uid, epoch)
        val refs = LikedCollection.references(call(JsonElement.serializer(), request("/users/$uid/likes/tracks")))
        val liked = LikedCollection.hydrate(refs) { chunk ->
            checkAccount(uid, epoch)
            val form = mapOf("track-ids" to chunk.joinToString(","), "with-positions" to "True")
            call(JsonArray.serializer(), request("/tracks", form = form)).also { checkAccount(uid, epoch) }
        }
        checkAccount(uid, epoch)
        return liked
    }

    suspend fun tracks(ids: List<String>): List<Track> {
        if (ids.isEmpty()) return emptyList()
        val form = mapOf("track-ids" to ids.joinToString(","), "with-positions" to "True")
        return call(ListSerializer(TrackDto.serializer()), request("/tracks", form = form)).map { it.toTrack() }
    }

    suspend fun setLiked(uid: String, fullId: String, liked: Boolean, epoch: Long = authEpoch) {
        val action = if (liked) "add-multiple" else "remove"
        trackPreference(uid, epoch, "likes/tracks/$action", fullId)
    }

    suspend fun setDisliked(uid: String, fullId: String, epoch: Long = authEpoch) =
        trackPreference(uid, epoch, "dislikes/tracks/add-multiple", fullId)

    private suspend fun trackPreference(uid: String, epoch: Long, path: String, fullId: String) {
        checkAccount(uid, epoch)
        if (!LikedCollection.validReference(fullId)) throw IOException("Некорректный трек")
        val req = request("/users/$uid/$path", form = mapOf("track-ids" to fullId))
        val (status, body) = gate.withPermit { checkAccount(uid, epoch); execute(req.once(), writes) }
        if (status !in 200..299) throw failure(status, body)
        ListeningMetadata.requireTrackPreferenceAck(body)
        checkAccount(uid, epoch)
    }

    suspend fun playlists(uid: String): List<Playlist> =
        call(ListSerializer(PlaylistDto.serializer()), request("/users/$uid/playlists/list")).filter { it.ordinaryPlaylist() }.map { it.toPlaylist() }

    suspend fun playlistTracks(uid: String, kind: String): List<Track> {
        val items = ordinaryPlaylistDetail(uid, kind).tracks
        // Обычно треки приходят целиком; каких нет — дозапрашиваем порциями, сохраняя порядок
        val missing = items.filter { it.track == null }.map { it.id }
        val fetched = missing.chunked(CHUNK).flatMap { tracks(it) }.associateBy { it.id }
        return items.mapNotNull { it.track?.toTrack() ?: fetched[it.id] }
    }

    /** Ревизия плейлиста: без неё его состав не изменить. */
    private suspend fun ordinaryPlaylistDetail(uid: String, kind: String): PlaylistDto {
        require(catalogId(uid) && catalogId(kind))
        val row = call(PlaylistDto.serializer(), request("/users/$uid/playlists/$kind").newBuilder()
            .header("Cache-Control", "no-cache, no-store").build())
        if (!row.matchesOrdinary(uid,kind)) throw IOException("Плейлист больше недоступен")
        return row
    }

    suspend fun playlistRevision(uid: String, kind: String): Int =
        ordinaryPlaylistDetail(uid, kind).revision.takeIf { it > 0 } ?: throw IOException("Не удалось проверить версию плейлиста")

    /**
     * Вставить трек в начало плейлиста. Устаревшая [revision] — [ApiException.staleRevision]:
     * плейлист успели изменить, ревизию нужно перечитать.
     */
    suspend fun playlistInsert(uid: String, kind: String, revision: Int, track: Track): PlaylistDto {
        val diff = buildJsonArray {
            add(buildJsonObject {
                put("op", "insert")
                put("at", 0)
                put("tracks", buildJsonArray {
                    add(buildJsonObject {
                        put("id", track.id)
                        put("albumId", track.albumId)
                    })
                })
            })
        }
        val form = mapOf("kind" to kind, "revision" to revision.toString(), "diff" to diff.toString())
        val updated = call(PlaylistDto.serializer(), request("/users/$uid/playlists/$kind/change", form = form))
        if (!updated.matchesOrdinary(uid,kind) || updated.revision <= revision)
            throw IOException("Сервер не подтвердил изменение плейлиста")
        return updated
    }

    suspend fun playlistCreate(uid: String, title: String): PlaylistDto =
        call(PlaylistDto.serializer(), request("/users/$uid/playlists/create", form = mapOf("title" to title, "visibility" to "public")))

    /** A delete must match a freshly read ordinary playlist, then receive the server acknowledgement. */
    suspend fun playlistDelete(uid: String, kind: String) {
        require(uid.toLongOrNull()?.let { it > 0L } == true && kind.toLongOrNull()?.let { it > 0L && it != 3L } == true)
        config.requireConfigured()
        val epoch = authEpoch
        checkAccount(uid,epoch)
        ordinaryPlaylistDetail(uid,kind)
        checkAccount(uid,epoch)
        val result = call(JsonElement.serializer(),request("/users/$uid/playlists/$kind/delete", form = emptyMap()))
        if (result != JsonPrimitive("ok")) throw ApiException(200, "invalid-response", "Не удалось подтвердить удаление")

    }

    /** Сиды закреплённых волн ('track:123', 'artist:45'). Формат ответа не документирован — читаем терпимо. */
    suspend fun wavePins(): Set<String> {
        val result = call(JsonElement.serializer(), request("/pins"))
        val pins = (result as? JsonArray) ?: ((result as? JsonObject)?.get("pins") as? JsonArray) ?: return emptySet()
        return pins.mapNotNullTo(HashSet()) { pin ->
            val data = (pin as? JsonObject)?.get("data") as? JsonObject ?: return@mapNotNullTo null
            val seeds = data["seeds"] ?: (data["wave"] as? JsonObject)?.get("seeds") ?: data["seed"]
            when (seeds) {
                is JsonPrimitive -> seeds.content
                is JsonArray -> seeds.mapNotNull { (it as? JsonPrimitive)?.content }.joinToString(",")
                else -> null
            }?.takeIf { it.isNotEmpty() }
        }
    }

    suspend fun setWavePinned(seed: String, pinned: Boolean) {
        val body = buildJsonObject { put("seeds", seed) }
        send(request("/pin/wave", body = body, method = if (pinned) "PUT" else "DELETE")) { }
    }

    // --- каталог и поиск -------------------------------------------------------------

    suspend fun search(text: String): SearchResult {
        val query = mapOf("text" to text, "nocorrect" to "False", "type" to "all", "page" to "0", "playlist-in-best" to "True")
        val found = call(SearchDto.serializer(), request("/search", query))
        return SearchResult(
            tracks = found.tracks.results.map { it.toTrack() },
            albums = found.albums.results.map { it.toAlbum() },
            artists = found.artists.results.map { it.toArtist() },
            best = found.best?.let { best ->
                val item = best.result ?: return@let null
                runCatching {
                    when (best.type) {
                        "track" -> Best(track = json.decodeFromJsonElement(TrackDto.serializer(), item).toTrack())
                        "album" -> Best(album = json.decodeFromJsonElement(AlbumDto.serializer(), item).toAlbum())
                        "artist" -> Best(artist = json.decodeFromJsonElement(ArtistDto.serializer(), item).toArtist())
                        else -> null
                    }
                }.getOrNull()
            },
        )
    }

    suspend fun album(id: String): AlbumPage {
        val album = call(AlbumDto.serializer(), request("/albums/$id/with-tracks"))
        return AlbumPage(album.toAlbum(), album.volumes.flatten().map { it.toTrack() })
    }

    suspend fun artist(id: String): ArtistPage {
        val brief = call(ArtistBriefDto.serializer(), request("/artists/$id/brief-info"))
        // В краткой сводке альбомов немного — полный список отдельным запросом, а не вышло — хватит сводки
        val albums = try {
            val query = mapOf("sort-by" to "year", "page" to "0", "page-size" to "100")
            call(ArtistAlbumsDto.serializer(), request("/artists/$id/direct-albums", query)).albums
        } catch (e: ApiException) {
            brief.albums
        }
        return ArtistPage(
            artist = brief.artist.toArtist(),
            popular = brief.popularTracks.map { it.toTrack() },
            albums = albums.sortedWith(compareByDescending<AlbumDto> { it.year }.thenByDescending { it.releaseDate }).map { it.toAlbum() },
        )
    }

    // --- «Моя волна» (rotor) --------------------------------------------------------

    /** Группы настроек волны; чего API не прислал, остаётся из запасного списка. */
    suspend fun waveSettings(): List<WaveGroup> =
        waveGroups(call(JsonObject.serializer(), request("/rotor/wave/settings", mapOf("seeds" to WAVE_SEED))))

    /** Новая сессия по сидам. [queue] — недавние треки ('id:albumId'), чтобы волна их не повторяла. */
    internal suspend fun rooms(uid: String, epoch: Long): List<RoomInfo> {
        checkAccount(uid, epoch)
        val req = request("/wave/rooms").newBuilder().header("Cache-Control", "no-cache, no-store").build()
        val rows = send(req) { response ->
            if (response.isBlank()) return@send JsonArray(emptyList())
            val root = json.parseToJsonElement(response)
            val value = if (root is JsonObject) {
                if (root["error"]?.let { it !is JsonNull } == true || !root.containsKey("result"))
                    throw IOException("Не удалось загрузить комнаты")
                root["result"]
            } else root
            when (value) {
                JsonNull -> JsonArray(emptyList())
                is JsonArray -> value
                else -> throw IOException("Не удалось загрузить комнаты")
            }
        }
        checkAccount(uid, epoch)
        return rows.mapNotNull { RoomInfo.parse(it, uid) }.distinctBy { it.id }
    }

    /** Exactly one creation attempt. Do not retry an ambiguous POST or enter/start the room. */
    internal suspend fun createRoomInvite(uid: String, epoch: Long): RoomInvite {
        checkAccount(uid, epoch)
        val req = request("/wave/rooms").newBuilder().post(ByteArray(0).toRequestBody(null)).build()
        val (status, body) = gate.withPermit { checkAccount(uid, epoch); execute(req.once(), writes) }
        checkAccount(uid, epoch)
        if (status !in 200..299) throw failure(status, body)
        return RoomInvite.fromCreate(json.parseToJsonElement(body)) ?: throw IOException("Приглашение не подтверждено")
    }

    internal suspend fun room(uid: String, epoch: Long, id: String): RoomInfo {
        checkAccount(uid, epoch)
        require(RoomInfo.validId(id))
        val data = call(JsonObject.serializer(), request("/wave/rooms/$id").newBuilder().header("Cache-Control", "no-cache, no-store").build())
        checkAccount(uid, epoch)
        return RoomInfo.parse(data, uid)?.takeIf { it.id == id } ?: throw IOException("Комната недоступна")
    }

    suspend fun rotorSessionNew(seeds: List<String>, queue: List<String>, privateRoom: Boolean = false): RotorBatch {
        val body = buildJsonObject {
            put("seeds", JsonArray(seeds.map { JsonPrimitive(it) }))
            if (queue.isNotEmpty()) put("queue", JsonArray(queue.map { JsonPrimitive(it) }))
            if (privateRoom) put("incognito", true)
            put("includeTracksInResponse", true)
        }
        return call(RotorDto.serializer(), request("/rotor/session/new", body = body)).toBatch()
    }

    /** Следующая партия; [RotorBatch.unknownSession] — сессия протухла, нужна новая. */
    suspend fun rotorSessionTracks(sessionId: String, queue: List<String>): RotorBatch {
        if (!validRotorSessionId(sessionId)) throw IOException("Некорректная сессия волны")
        val body = buildJsonObject { put("queue", JsonArray(queue.map { JsonPrimitive(it) })) }
        return call(RotorDto.serializer(), request("/rotor/session/$sessionId/tracks", body = body)).toBatch()
    }

    /** Обратная связь волне: radioStarted, trackStarted, trackFinished, skip, like, unlike, dislike. */
    suspend fun rotorFeedback(
        sessionId: String,
        type: String,
        batchId: String,
        trackId: String? = null,
        playedSeconds: Double? = null,
        from: String? = null,
        uid: String,
        epoch: Long,
    ) {
        checkAccount(uid, epoch)
        if (!validRotorSessionId(sessionId)) throw IOException("Некорректная сессия волны")
        val body = buildJsonObject {
            put("event", buildJsonObject {
                put("type", type)
                put("timestamp", Instant.now().truncatedTo(ChronoUnit.MILLIS).toString())
                trackId?.let { put("trackId", it) }
                playedSeconds?.let { put("totalPlayedSeconds", it) }
            })
            put("batchId", batchId)
            from?.let { put("from", it) }
        }
        val req = request("/rotor/session/$sessionId/feedback", body = body)
        val (status, response) = gate.withPermit { checkAccount(uid, epoch); execute(req.once(), writes) }
        if (status !in 200..299) throw failure(status, response)
        ListeningMetadata.requireAck(response)
        checkAccount(uid, epoch)
    }

    /** Синхронный текст трека в формате LRC или null, если у Яндекса его нет. */
    suspend fun lyricsLrc(trackId: String): String? {
        config.requireConfigured()
        val ts = (System.currentTimeMillis() / 1000).toString()
        val mac = Mac.getInstance("HmacSHA256").apply { init(SecretKeySpec(config.lyricsSigningKey.toByteArray(), "HmacSHA256")) }
        val sign = Base64.getEncoder().encodeToString(mac.doFinal((trackId + ts).toByteArray()))
        val query = mapOf("format" to "LRC", "timeStamp" to ts, "sign" to sign)
        val info = try {
            call(JsonObject.serializer(), request("/tracks/$trackId/lyrics", query))
        } catch (e: ApiException) {
            if (e.status == 404) return null else throw e
        }
        val url = (info["downloadUrl"] as? JsonPrimitive)?.content ?: return null
        return send(Request.Builder().url(url).build()) { it }
    }

    // --- воспроизведение ----------------------------------------------------------

    suspend fun artistName(id: String): String {
        require(catalogId(id))
        val data = call(ArtistBriefDto.serializer(), request("/artists/$id/brief-info")).artist
        if (data.id != id || data.name.isBlank()) throw IOException("Не удалось определить исполнителя")
        return data.name
    }

    suspend fun similarTracks(id: String): List<Track> {
        require(catalogId(id))
        val data = call(JsonElement.serializer(), request("/tracks/$id/similar"))
        return ListeningMetadata.list(data, "similarTracks").mapNotNull(ListeningMetadata::track)
            .filter { it.available && it.id != id }.distinctBy { it.id }
    }

    suspend fun similarArtists(id: String): List<Artist> {
        require(catalogId(id))
        val data = call(JsonElement.serializer(), request("/artists/$id/similar"))
        return ListeningMetadata.list(data, "similarArtists").mapNotNull(ListeningMetadata::artist)
            .filter { it.id != id }.distinctBy { it.id }
    }

    suspend fun excludedArtists(uid: String, epoch: Long): List<Artist> {
        checkAccount(uid, epoch)
        val data = call(JsonArray.serializer(), request("/users/$uid/dislikes/artists"))
        checkAccount(uid, epoch)
        return data.mapNotNull(ListeningMetadata::artist).distinctBy { it.id }
    }

    suspend fun excludeArtist(uid: String, epoch: Long, id: String, exclude: Boolean) {
        require(catalogId(id))
        checkAccount(uid, epoch)
        val action = if (exclude) "add-multiple" else "remove"
        val req = request("/users/$uid/dislikes/artists/$action", form = mapOf("artist-ids" to id))
        val (status, body) = gate.withPermit { checkAccount(uid, epoch); execute(req.once(), writes) }
        if (status !in 200..299) throw failure(status, body)
        val root = json.parseToJsonElement(body) as? JsonObject
        if (root == null || root["result"] != JsonPrimitive("ok") || root["error"]?.let { it !is JsonNull } == true)
            throw IOException("Не удалось подтвердить изменение")
        checkAccount(uid, epoch)
    }

    internal suspend fun reportPlay(uid: String, epoch: Long, event: JsonObject) {
        checkAccount(uid, epoch)
        val payload = buildJsonObject { put("plays", buildJsonArray { add(event) }) }
        val req = request("/plays", mapOf("clientNow" to Instant.now().toString()), body = payload)
            .newBuilder().header("X-Yandex-Music-Multi-Auth-User-Id", uid).build()
        val (status, body) = gate.withPermit { checkAccount(uid, epoch); execute(req.once(), writes) }
        if (status !in 200..299) throw failure(status, body)
        ListeningMetadata.requireAck(body)
        checkAccount(uid, epoch)
    }

    internal suspend fun cloudRecent(uid: String, epoch: Long): List<String> = historyRows(uid, epoch, 0).take(60).map {
        if (it.albumId.isBlank()) it.id else "${it.id}:${it.albumId}"
    }

    private suspend fun historyRows(uid: String, epoch: Long, models: Int): List<HistorySlot> {
        checkAccount(uid, epoch)
        val req = request("/music-history", mapOf("fullModelsCount" to models.toString())).newBuilder()
            .header("Cache-Control", "no-cache, no-store").build()
        val rows = ListeningMetadata.history(call(JsonElement.serializer(), req))
        checkAccount(uid, epoch)
        return rows
    }

    suspend fun cloudHistory(uid: String, epoch: Long): List<Track> {
        val rows = historyRows(uid, epoch, 100)
        // A sparse response is still useful. Hydrate only observed identities; no media is requested.
        val models = mutableMapOf<Pair<String, String>,Track>()
        val denied = mutableSetOf<Pair<String, String>>()
        fun remember(row: HistorySlot) {
            if (row.denied) { denied.add(row.key); models.remove(row.key) }
            else if (row.key !in denied) row.model?.let { model ->
                models.putIfAbsent(row.key, model)
                // A proven album model can also satisfy an exact qualified occurrence.
                val qualified = model.id to model.albumId
                if (qualified.second.isNotEmpty() && qualified !in denied) models.putIfAbsent(qualified,model)
            }
        }
        rows.forEach(::remember)
        fun best(row: HistorySlot) = if (row.key in denied) null else models[row.key]
        suspend fun optional(block: suspend () -> Unit) {
            try { kotlinx.coroutines.withTimeoutOrNull(2000L) { block() } }
            catch (e: kotlinx.coroutines.CancellationException) { throw e }
            catch (_: Exception) { /* preserve rows already confirmed, try the next metadata source */ }
        }
        kotlinx.coroutines.withTimeoutOrNull(8000L) {
            val qualified = rows.filter { it.key !in denied && it.albumId.isNotBlank() && best(it) == null }
                .distinctBy { it.key }
            for (batch in qualified.chunked(100)) {
                checkAccount(uid, epoch)
                optional {
                    val body = buildJsonObject { put("items", buildJsonArray {
                        for (row in batch) add(buildJsonObject {
                            put("type", "track")
                            put("data", buildJsonObject { put("itemId", buildJsonObject { put("trackId", row.id); put("albumId", row.albumId) }) })
                        })
                    }) }
                    val result = call(JsonObject.serializer(), request("/music-history/items", body = body))
                    val items = ListeningMetadata.list(result, "items")
                    val got = ListeningMetadata.history(buildJsonObject { put("historyTracks", items) })
                    val keys = batch.mapTo(HashSet()) { it.key }
                    got.filter { it.key in keys }.forEach(::remember)
                }
            }
            val missing = rows.filter { it.key !in denied && best(it) == null }.distinctBy { it.key }
            for (batch in missing.chunked(100)) {
                checkAccount(uid, epoch)
                optional {
                    val result = call(JsonArray.serializer(), request("/tracks", form = mapOf("track-ids" to batch.joinToString(",") { it.reference }, "with-positions" to "True")))
                    val byId = batch.groupBy { it.id }
                    for (raw in result) {
                        val id = ((raw as? JsonObject)?.get("id") as? JsonPrimitive)?.contentOrNull?.substringBefore(':') ?: continue
                        for (row in byId[id].orEmpty()) {
                            val (model, blocked) = ListeningMetadata.historyModel(raw,row.id,row.albumId)
                            remember(row.copy(model=model,denied=blocked))
                        }
                    }
                }
            }
        }
        checkAccount(uid, epoch)
        val tracks = rows.mapNotNull(::best)
        if (tracks.isEmpty() && rows.any { it.key !in denied }) throw IOException("Не удалось загрузить треки истории")
        return tracks
    }

    /**
     * Прямая ссылка на файл трека. С transport=raw FLAC приходит незашифрованным.
     * Подпись проверяется вместе с заголовком клиента, к которому привязан ключ.
     */
    suspend fun streamInfo(trackId: String, quality: String): StreamInfo {
        config.requireConfigured()
        val ts = (System.currentTimeMillis() / 1000).toString()
        val mac = Mac.getInstance("HmacSHA256").apply { init(SecretKeySpec(config.streamSigningKey.toByteArray(), "HmacSHA256")) }
        val message = ts + trackId + quality + CODECS.joinToString("") + TRANSPORT
        val sign = Base64.getEncoder().encodeToString(mac.doFinal(message.toByteArray())).dropLast(1)
        val query = mapOf(
            "ts" to ts,
            "trackId" to trackId,
            "quality" to quality,
            "codecs" to CODECS.joinToString(","),
            "transports" to TRANSPORT,
            "sign" to sign,
        )
        val info = call(FileInfoDto.serializer(), request("/get-file-info", query, client = config.signingClientHeader)).downloadInfo
        val url = info.urls.firstOrNull() ?: info.url
        if (url.isEmpty()) throw ApiException(200, "no-url", "Яндекс не дал ссылку на трек")
        return StreamInfo(url, info.codec, info.bitrate)
    }

    // --- внутреннее -----------------------------------------------------------------

    private fun request(
        path: String,
        query: Map<String, String> = emptyMap(),
        form: Map<String, String>? = null,
        body: JsonObject? = null,
        client: String = config.clientHeader,
        /** Для запросов с телом не методом POST (PUT, DELETE). */
        method: String? = null,
    ): Request {
        config.requireConfigured()
        val url = (BASE_URL + path).toHttpUrl().newBuilder()
        query.forEach { (key, value) -> url.addQueryParameter(key, value) }
        val request = Request.Builder().url(url.build())
            .header("User-Agent", USER_AGENT)
            .header("X-Yandex-Music-Client", client)
            .header("Accept-Language", "ru")
        token?.let { request.header("Authorization", "OAuth $it") }
        form?.let { request.post(formBody(it)) }
        body?.let { request.method(method ?: "POST", it.toString().toRequestBody(JSON)) }
        return request.build()
    }

    private suspend fun <T> call(serializer: KSerializer<T>, request: Request): T = send(request) { body ->
        val root = try { json.parseToJsonElement(body) as? JsonObject }
        catch (_: kotlinx.serialization.SerializationException) { null }
        if (root == null) throw ApiException(200, "invalid", "Некорректный ответ Яндекс Музыки")
        if (root["error"]?.let { it !is JsonNull && it != JsonPrimitive(false) } == true)
            throw failure(200, body)
        val result = root["result"]?.takeUnless { it is JsonNull }
            ?: throw ApiException(200, "empty", "Пустой ответ Яндекс Музыки")
        // Convert malformed success responses to ordinary API errors, not uncaught background coroutine crashes.
        try { json.decodeFromJsonElement(serializer, result) }
        catch (_: kotlinx.serialization.SerializationException) { throw ApiException(200, "invalid", "Некорректный ответ Яндекс Музыки") }
        catch (_: IllegalArgumentException) { throw ApiException(200, "invalid", "Некорректный ответ Яндекс Музыки") }
    }

    private suspend fun <T> oauth(path: String, form: Map<String, String>, serializer: KSerializer<T>): T {
        config.requireConfigured()
        val request = Request.Builder().url("$OAUTH_URL/$path").header("User-Agent", USER_AGENT).post(formBody(form))
        return send(request.build()) { json.decodeFromString(serializer, it) }
    }

    private suspend fun <T> send(request: Request, parse: (String) -> T): T {
        // An HTTP failure can arrive after a mutation has committed. Only replay reads.
        val readOnly = request.method == "GET" || (request.method == "POST" && request.url.encodedPath in setOf("/tracks", "/music-history/items"))
        if (!readOnly) {
            val (status, body) = gate.withPermit { execute(request.once(), writes) }
            if (status !in 200..299) throw failure(status, body)
            return parse(body)
        }
        var pause = 800L
        repeat(RETRIES + 1) { attempt ->
            val (status, body) = gate.withPermit { execute(request) }
            if (status in 200..299) return parse(body)
            val retryable = status == 429 || status in 500..504
            if (!retryable || attempt == RETRIES) throw failure(status, body)
            delay((pause * (1 + 0.25 * Random.nextDouble())).toLong())
            pause *= 2
        }
        error("unreachable")
    }

    private suspend fun execute(request: Request, client: OkHttpClient = http): Pair<Int, String> = suspendCancellableCoroutine { cont ->
        val call = client.newCall(request)
        cont.invokeOnCancellation { call.cancel() }
        call.enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) = cont.resumeWithException(e)

            override fun onResponse(call: Call, response: Response) {
                try {
                    cont.resume(response.use { it.code to it.body.string() })
                } catch (e: IOException) {
                    cont.resumeWithException(e)
                }
            }
        })
    }

    /** Имя и текст ошибки: у OAuth — строка в error, у API музыки — объект { name, message }. */
    private fun failure(status: Int, body: String): ApiException {
        val root = runCatching { json.parseToJsonElement(body).jsonObject }.getOrNull()
        val error = root?.get("error")
        val (code, text) = when (error) {
            is JsonPrimitive -> error.content to (root["error_description"] as? JsonPrimitive)?.content.orEmpty()
            is JsonObject -> (error["name"] as? JsonPrimitive)?.content.orEmpty() to
                (error["message"] as? JsonPrimitive)?.content.orEmpty()
            else -> "" to ""
        }
        return ApiException(status, code, text.ifEmpty { code }.ifEmpty { "HTTP $status" })
    }

    private fun formBody(fields: Map<String, String>): FormBody =
        FormBody.Builder().apply { fields.forEach { (key, value) -> add(key, value) } }.build()

    private fun randomId(): String {
        val alphabet = ('a'..'z') + ('A'..'Z') + ('0'..'9')
        val random = SecureRandom()
        return (1..10).map { alphabet[random.nextInt(alphabet.size)] }.joinToString("")
    }

    private companion object {
        const val BASE_URL = "https://api.music.yandex.net"
        const val OAUTH_URL = "https://oauth.yandex.ru"
        const val USER_AGENT = "Yandex-Music-API"

        const val TRANSPORT = "raw"
        val CODECS = listOf("flac", "flac-mp4", "aac-mp4", "he-aac-mp4", "aac", "he-aac", "mp3")

        const val CHUNK = 200
        val JSON = "application/json".toMediaType()

        const val MAX_CONCURRENT = 4
        const val RETRIES = 5 // паузы 0,8 → 12,8 с: всего до ~25 с
    }
}

internal fun PlaylistDto.ordinaryPlaylist(): Boolean =
    (collective == null || collective == JsonNull || (collective as? JsonPrimitive)?.content == "false") &&
    (coauthors == null || coauthors == JsonNull || (coauthors as? JsonArray)?.isEmpty() == true)

internal fun PlaylistDto.matchesOrdinary(expectedUid: String, expectedKind: String): Boolean {
    val owners = listOf(uid,owner.uid).filter(String::isNotEmpty)
    return ordinaryPlaylist() && kind == expectedKind && owners.isNotEmpty() && owners.all { it == expectedUid }
}
