package app.lunavo.android.update

import java.io.ByteArrayOutputStream
import java.io.IOException
import java.util.concurrent.CancellationException
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.*
import org.junit.Test

class ReleasePolicyTest {
    private val current = ReleasePolicy.version("0.3.12")!!
    private val digest = "a".repeat(64)
    private fun asset(name: String, checksum: String = "sha256:$digest", size: Long = 123,
                      url: String = "https://github.com/vsevolodezz/Lunavo/releases/download/v-mixed/$name") =
        """{"name":"$name","state":"uploaded","size":$size,"digest":"$checksum","browser_download_url":"$url"}"""
    private fun release(vararg items: String, draft: Boolean = false, prerelease: Boolean = false) =
        """{"tag_name":"v-mixed","draft":$draft,"prerelease":$prerelease,"assets":[${items.joinToString(",")}]}"""

    @Test fun comparesAndroidAssetNotReleaseTagOrOtherPlatforms() {
        val json = release(asset("Lunavo-Android-0.3.9.apk"), asset("Lunavo-iOS-99.0.0.ipa"),
            asset("Lunavo-Windows-99.0.0.exe"), asset("Lunavo-Android-0.3.12.apk"),
            asset("Lunavo-Android-0.3.13-debug.apk"), asset("Lunavo-Android-0.10.0.apk"))
        assertEquals("0.10.0", ReleasePolicy.newerRelease(json, current)?.version.toString())
        assertNull(ReleasePolicy.newerRelease(release(asset("Lunavo-Android-0.3.12.apk")), current))
        assertNull(ReleasePolicy.newerRelease(release(asset("Lunavo-Android-1.0.0.apk"), draft = true), current))
        assertNull(ReleasePolicy.newerRelease(release(asset("Lunavo-Android-1.0.0.apk"), prerelease = true), current))
        assertNull(ReleasePolicy.newerRelease(release(asset("Lunavo-Android-01.0.0.apk")), current))
    }

    @Test fun unifiedLunavoReleaseTargetsOnlyAndroidAndMonotonicVersionCode() {
        val installed = ReleasePolicy.PackageIdentity("app.lunavo.android", "0.3.14", 17L, setOf("fixture-signer"))
        val old = ReleasePolicy.version(installed.versionName)!!
        val unified = ReleasePolicy.version("0.4.0")!!
        val json = release(
            asset("Lunavo-Android-0.4.0.apk"), asset("Lunavo-iOS-0.4.0.ipa"),
            asset("Lunavo-Windows-0.4.0-x64-Setup.exe"), asset("Lunavo-Windows-0.4.0-x64-portable.zip"),
            asset("Lunavo-macOS-0.4.0-arm64.dmg"), asset("Lunavo-macOS-0.4.0-x64.dmg"),
        ).replace("v-mixed", "v0.4.0")
        val apk = ReleasePolicy.newerRelease(json, old)
        assertEquals(unified, apk?.version)
        assertEquals("https://github.com/vsevolodezz/Lunavo/releases/download/v0.4.0/Lunavo-Android-0.4.0.apk", apk?.url.toString())
        assertNull(ReleasePolicy.newerRelease(json, unified))
        assertEquals(ReleasePolicy.ArchiveCheck.VALID,
            ReleasePolicy.validateArchive(installed, installed.copy(versionName = "0.4.0", code = 18L), unified))
        assertEquals(ReleasePolicy.ArchiveCheck.VERSION,
            ReleasePolicy.validateArchive(installed, installed.copy(versionName = "0.4.0", code = 17L), unified))
    }

    @Test fun stableFilenameUsesOnlyExactNewerTagAndRespectsAssetUrl() {
        val installed = ReleasePolicy.version("0.4.2")!!
        fun tagged(tag: String, vararg names: String) =
            release(*names.map { asset(it) }.toTypedArray()).replace("v-mixed", tag)
        val stable = ReleasePolicy.newerRelease(tagged("v0.4.3", "Lunavo.ipa", "Lunavo.apk"), installed)
        assertEquals(ReleasePolicy.version("0.4.3"), stable?.version)
        assertEquals("Lunavo.apk", stable?.url?.pathSegments?.last())
        assertEquals(digest, stable?.sha256)
        for (invalid in listOf("0.4.3", "v0.04.3", "v0.4.3-beta", "latest", "v0.4.2", "v0.4.1"))
            assertNull(ReleasePolicy.newerRelease(tagged(invalid, "Lunavo.apk"), installed))
        assertNull(ReleasePolicy.newerRelease(tagged("v0.4.3", "other.apk", "lunavo.apk"), installed))
        val mismatch = tagged("v0.4.3", "Lunavo.apk").replace("/v0.4.3/", "/v0.4.4/")
        assertNull(ReleasePolicy.newerRelease(mismatch, installed))
    }

    @Test fun transitionPrefersStableNameAndRejectsLegacyVersionMismatch() {
        val old = ReleasePolicy.version("0.4.2")!!
        fun metadata(vararg names: String) = release(*names.map { asset(it) }.toTypedArray()).replace("v-mixed", "v0.4.3")
        val legacy = "Lunavo-Android-0.4.3.apk"
        assertEquals(legacy, ReleasePolicy.newerRelease(metadata(legacy), old)?.url?.pathSegments?.last())
        assertEquals("Lunavo.apk", ReleasePolicy.newerRelease(metadata(legacy, "Lunavo.apk"), old)?.url?.pathSegments?.last())
        assertNull(ReleasePolicy.newerRelease(metadata("Lunavo-Android-0.9.9.apk"), old))
        val installed = ReleasePolicy.PackageIdentity("app.lunavo.android", "0.4.2", 24, setOf("fixture-signer"))
        val actual = installed.copy(versionName = "0.4.3", code = 25)
        assertEquals(ReleasePolicy.ArchiveCheck.VALID,
            ReleasePolicy.validateArchive(installed, actual, ReleasePolicy.version("0.4.3")!!))
        assertEquals(ReleasePolicy.ArchiveCheck.VERSION,
            ReleasePolicy.validateArchive(installed, actual, ReleasePolicy.version("0.4.4")!!))
    }

    @Test fun rejectsWrongHostPathAndOversizeButOffersManualReleaseForMissingDigest() {
        val name = "Lunavo-Android-0.3.13.apk"
        assertNull(ReleasePolicy.newerRelease(release(asset(name, url = "https://github.com/other/Lunavo/releases/download/v-mixed/$name")), current))
        assertNull(ReleasePolicy.newerRelease(release(asset(name, url = "https://github.com.evil.test/vsevolodezz/Lunavo/releases/download/v-mixed/$name")), current))
        assertNull(ReleasePolicy.newerRelease(release(asset(name, size = ReleasePolicy.MAX_APK + 1)), current))
        val unverified = ReleasePolicy.newerRelease(release(asset(name, checksum = "")), current)
        assertNotNull(unverified); assertNull(unverified?.sha256)
        assertEquals(digest, ReleasePolicy.newerRelease(release(asset(name)), current)?.sha256)
    }

    @Test fun redirectBoundaryAndElapsedClock() {
        val initial = "https://github.com/vsevolodezz/Lunavo/releases/download/v-mixed/a.apk".toHttpUrl()
        assertTrue(ReleasePolicy.redirectAllowed(initial, "https://release-assets.githubusercontent.com/github-production-release-asset/a?sig=x".toHttpUrl()))
        for (invalid in listOf("https://release-assets.githubusercontent.com.evil.test/a", "http://objects.githubusercontent.com/a",
                "https://user@objects.githubusercontent.com/a", "https://objects.githubusercontent.com:444/a", "https://github.com/other/a"))
            assertFalse(ReleasePolicy.redirectAllowed(initial, invalid.toHttpUrl()))
        assertEquals(0L, ReleasePolicy.millisUntilCheck(null, 0))
        assertEquals(1L, ReleasePolicy.millisUntilCheck(10, 10 + ReleasePolicy.INTERVAL_MS - 1))
        assertEquals(0L, ReleasePolicy.millisUntilCheck(10, 10 + ReleasePolicy.INTERVAL_MS))
        assertEquals(0L, ReleasePolicy.millisUntilCheck(100, 1))
    }

    @Test fun stableUpdateChannelIsRestrictedToExactStablePackage() {
        assertTrue(ReleasePolicy.updatesEnabled("app.lunavo.android"))
        assertFalse(ReleasePolicy.updatesEnabled("app.lunavo.android.historypreview"))
        assertFalse(ReleasePolicy.updatesEnabled("app.lunavo.android.debug"))
        assertFalse(ReleasePolicy.updatesEnabled(""))
        assertNull(ReleasePolicy.version("0.5.0-preview"))
    }

    @Test fun requiresExactPackageNewVersionCodeAndSameSignerSet() {
        val installed = ReleasePolicy.PackageIdentity("app.lunavo.android", "0.3.12", 15L, setOf("fixture-signer"))
        val wanted = ReleasePolicy.version("0.3.13")!!
        val archive = installed.copy(versionName = wanted.toString(), code = 16L)
        val valid = ReleasePolicy.ArchiveCheck.VALID
        assertEquals(valid, ReleasePolicy.validateArchive(installed, archive, wanted))
        assertEquals(ReleasePolicy.ArchiveCheck.PACKAGE, ReleasePolicy.validateArchive(installed, archive.copy(name = "other"), wanted))
        assertEquals(ReleasePolicy.ArchiveCheck.VERSION, ReleasePolicy.validateArchive(installed, archive.copy(code = 15L), wanted))
        assertEquals(ReleasePolicy.ArchiveCheck.VERSION, ReleasePolicy.validateArchive(installed, archive.copy(versionName = "1.0.0"), wanted))
        assertEquals(ReleasePolicy.ArchiveCheck.SIGNATURE, ReleasePolicy.validateArchive(installed, archive.copy(signerDigests = setOf("different")), wanted))
        assertEquals(ReleasePolicy.ArchiveCheck.SIGNATURE, ReleasePolicy.validateArchive(installed, archive.copy(signerDigests = emptySet()), wanted))
    }

    @Test fun verifiesStreamLengthHashAndCancellationBeforePublishing() {
        val bytes = "synthetic APK fixture only".toByteArray()
        val sha = ReleasePolicy.sha256(bytes)
        val out = ByteArrayOutputStream()
        ReleasePolicy.copyVerified(bytes.inputStream(), out, bytes.size.toLong(), sha, {}, {})
        assertArrayEquals(bytes, out.toByteArray())
        for ((size, expected) in listOf(bytes.size.toLong() - 1 to sha, bytes.size.toLong() + 1 to sha, bytes.size.toLong() to digest))
            assertThrows(IOException::class.java) {
                ReleasePolicy.copyVerified(bytes.inputStream(), ByteArrayOutputStream(), size, expected, {}, {})
            }
        assertThrows(CancellationException::class.java) {
            ReleasePolicy.copyVerified(bytes.inputStream(), ByteArrayOutputStream(), bytes.size.toLong(), sha, { throw CancellationException() }, {})
        }
    }
}
