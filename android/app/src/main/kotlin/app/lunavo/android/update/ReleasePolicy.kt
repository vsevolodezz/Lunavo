package app.lunavo.android.update

import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import kotlinx.serialization.json.*
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

internal object ReleasePolicy {
    /** The stable release endpoint is never used by a preview or another package. */
    fun updatesEnabled(packageName: String): Boolean = packageName == "app.lunavo.android"

    const val API = "https://api.github.com/repos/vsevolodezz/Lunavo/releases/latest"
    const val RELEASES = "https://github.com/vsevolodezz/Lunavo/releases/latest"
    const val INTERVAL_MS = 3 * 60 * 60 * 1000L
    const val MAX_APK = 200L * 1024 * 1024
    const val MAX_METADATA = 2L * 1024 * 1024
    private val semver = Regex("(0|[1-9][0-9]{0,8})\\.(0|[1-9][0-9]{0,8})\\.(0|[1-9][0-9]{0,8})")
    private val apkName = Regex("Lunavo-Android-(\\d+\\.\\d+\\.\\d+)(?:-debug)?\\.apk")
    private val tagName = Regex("[A-Za-z0-9._-]{1,128}")
    private val sha = Regex("sha256:([a-fA-F0-9]{64})")

    data class Version(val major: Int, val minor: Int, val patch: Int) : Comparable<Version> {
        override fun compareTo(other: Version): Int = compareValuesBy(this, other, { it.major }, { it.minor }, { it.patch })
        override fun toString() = "$major.$minor.$patch"
    }
    fun version(value: String?): Version? {
        val groups = value?.let(semver::matchEntire)?.groupValues ?: return null
        return Version(groups[1].toInt(), groups[2].toInt(), groups[3].toInt())
    }
    data class Asset(val version: Version, val url: HttpUrl, val bytes: Long, val sha256: String?)
    data class PackageIdentity(val name: String, val versionName: String?, val code: Long, val signerDigests: Set<String>)
    enum class ArchiveCheck { VALID, PACKAGE, VERSION, SIGNATURE }

    fun millisUntilCheck(lastAttempt: Long?, now: Long): Long =
        if (lastAttempt == null || now < lastAttempt) 0 else (INTERVAL_MS - (now - lastAttempt)).coerceAtLeast(0)

    fun newerRelease(json: String, installed: Version): Asset? {
        val release = Json.parseToJsonElement(json) as? JsonObject ?: throw IOException("Некорректный ответ GitHub")
        if ((release["draft"] as? JsonPrimitive)?.booleanOrNull != false ||
            (release["prerelease"] as? JsonPrimitive)?.booleanOrNull != false) return null
        val tag = release.string("tag_name")?.takeIf { tagName.matches(it) && it != "." && it != ".." } ?: return null
        // Stable filenames have no version of their own: trust only an exact vX.Y.Z release tag.
        val taggedVersion = if (tag.startsWith("v")) version(tag.substring(1)) else null
        val assets = release["assets"] as? JsonArray ?: throw IOException("Некорректный список файлов")
        return assets.mapNotNull { item ->
            val obj = item as? JsonObject ?: return@mapNotNull null
            val name = obj.string("name") ?: return@mapNotNull null
            val version = if (name == "Lunavo.apk") {
                taggedVersion
            } else {
                // Older mixed-platform releases encoded each platform version in its filename.
                version(apkName.matchEntire(name)?.groupValues?.get(1))
                    ?.takeIf { taggedVersion == null || it == taggedVersion }
            } ?: return@mapNotNull null
            if (version <= installed || obj.string("state") != "uploaded") return@mapNotNull null
            val bytes = (obj["size"] as? JsonPrimitive)?.longOrNull?.takeIf { it in 1..MAX_APK } ?: return@mapNotNull null
            val url = obj.string("browser_download_url")?.toHttpUrlOrNull() ?: return@mapNotNull null
            if (!safeHttps(url) || url.host != "github.com" ||
                url.pathSegments != listOf("vsevolodezz", "Lunavo", "releases", "download", tag, name) ||
                url.query != null) return@mapNotNull null
            Asset(version, url, bytes, obj.string("digest")?.let(sha::matchEntire)?.groupValues?.get(1)?.lowercase())
        }.maxWithOrNull(compareBy<Asset>({it.version}, {it.sha256 != null}, {!it.url.encodedPath.endsWith("-debug.apk")}, {it.url.pathSegments.last() == "Lunavo.apk"}))
    }

    private fun JsonObject.string(key: String) = (get(key) as? JsonPrimitive)?.takeIf { it.isString }?.content
    private fun safeHttps(url: HttpUrl) = url.isHttps && url.port == 443 &&
        url.username.isEmpty() && url.password.isEmpty() && url.fragment == null

    fun redirectAllowed(initial: HttpUrl, next: HttpUrl): Boolean =
        safeHttps(next) && (next == initial || next.host in setOf(
            "release-assets.githubusercontent.com", "objects.githubusercontent.com", "github-releases.githubusercontent.com"
        ))

    fun validateArchive(installed: PackageIdentity, actual: PackageIdentity, wanted: Version): ArchiveCheck = when {
        actual.name != installed.name -> ArchiveCheck.PACKAGE
        version(actual.versionName) != wanted || version(installed.versionName)?.let { wanted <= it } != false ||
            actual.code <= installed.code -> ArchiveCheck.VERSION
        installed.signerDigests.isEmpty() || installed.signerDigests != actual.signerDigests -> ArchiveCheck.SIGNATURE
        else -> ArchiveCheck.VALID
    }

    fun sha256(bytes: ByteArray): String = MessageDigest.getInstance("SHA-256").digest(bytes).hex()
    private fun ByteArray.hex() = joinToString("") { "%02x".format(it.toInt() and 0xff) }

    /** Stream only declared bytes and publish only after exact length and SHA-256 match. */
    fun copyVerified(input: InputStream, output: OutputStream, expectedBytes: Long, expectedSha: String,
                     active: () -> Unit, progress: (Long) -> Unit) {
        if (expectedBytes !in 1..MAX_APK || !sha.matches("sha256:$expectedSha")) throw IOException("Недопустимый файл")
        val digest = MessageDigest.getInstance("SHA-256")
        var count = 0L
        val buffer = ByteArray(64 * 1024)
        while (true) {
            active()
            val n = input.read(buffer)
            if (n < 0) break
            active()
            count += n
            if (count > expectedBytes) throw IOException("Размер обновления не совпадает")
            digest.update(buffer, 0, n)
            output.write(buffer, 0, n)
            progress(count)
        }
        active()
        if (count != expectedBytes || digest.digest().hex() != expectedSha.lowercase())
            throw IOException("Контрольная сумма или размер обновления не совпадают")
    }
}
