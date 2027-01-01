package app.lunavo.android.data

import app.lunavo.android.api.Playlist

internal const val PLAYLIST_NAME_LIMIT = 100

internal fun playlistNameLength(raw: String): Int = raw.trim().let { it.codePointCount(0, it.length) }

internal fun validPlaylistName(raw: String): String? =
    raw.trim().takeIf { it.isNotEmpty() && playlistNameLength(it) <= PLAYLIST_NAME_LIMIT && it.none(Char::isISOControl) }

internal fun playlistAccountCurrent(owner: String?, signedIn: String?, uid: String, epoch: Long, expectedEpoch: Long): Boolean =
    owner == uid && signedIn == uid && epoch == expectedEpoch

// Kind 3 is the special liked-tracks list, not a removable user playlist.
internal fun editablePlaylist(owner: String?, playlist: Playlist): Boolean =
    owner != null && playlist.uid == owner && (owner.toLongOrNull() ?: 0L) > 0L &&
        (playlist.kind.toLongOrNull() ?: 0L) > 0L && playlist.kind.toLongOrNull() != 3L

internal fun playlistMutationAllowed(
    owner: String?, signedIn: String?, uid: String, epoch: Long, expectedEpoch: Long,
    live: List<Playlist>, deleted: Set<String>, candidate: Playlist,
): Boolean = playlistAccountCurrent(owner, signedIn, uid, epoch, expectedEpoch) &&
    editablePlaylist(uid, candidate) && candidate.id !in deleted && live.any { it.id == candidate.id }
