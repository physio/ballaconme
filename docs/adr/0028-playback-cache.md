# ADR 0028 — Keep downloaded videos in a local playback cache for 7 days

- **Status:** Accepted. Supersedes the part of [ADR 0008](0008-choreography-library.md) that
  downloads the video again on every preparation
- **Date:** 2026-12-26

## Context

Until now the app kept pose data only and deleted every reference video once it was no longer
needed: when another video was prepared, the teacher discarded it, or the app closed (ADR 0008).
Dancing a video of the library again therefore downloaded it again, every time. The product owner
reported that this costs minutes at the start of a lesson, needs the network in the gym, and makes
YouTube refuse the download (HTTP 403 or 429) exactly when a class replays the same video, which
is what classes do.

The product owner decided to change the rule: downloaded videos stay on the computer for a while,
like a browser's cache. The other content rules stand: no frame or picture taken from a video is
stored anywhere (ADR 0011, ADR 0013), only the picture the video site publishes; nothing is
shared, exported or uploaded; webcam frames are never written anywhere.

## Decision

1. **A playback cache, private and local.** Downloaded videos stay in `<app cache>/videos`, the
   only folder the asset protocol serves to the UI, already the download folder. Nothing in it is
   ever sent anywhere: the UI only plays it through the asset protocol.
2. **The policy is pure, in `choreography`** (`playback_cache.rs`): `CacheLimits` (validated: a
   keep time of at least a second, a size limit of at least a byte; 7 days and 5 GB, decimal, by
   default, in one place), `CacheEntry` (the video source id, its bytes, when it was **last used**
   and whether it is **in use**), `CacheTime` (whole seconds since 1970, passed in: the core
   crates never read the clock) and `CacheLimits::clean_up`, which says what to delete:
   - a video in use (prepared, played, or a candidate snapshot being cut from it) is never deleted;
   - a video last used the keep time ago **or longer** expires (exactly 7 days is expired);
   - a video larger than the size limit on its own is evicted as soon as it is not in use: keeping
     it would evict every other video, so it is kept for its current use only;
   - then, while the videos left (those in use included) take more than the limit, the least
     recently used is evicted first, ties going to the video source id;
   - **a clock set back**: a video last used after now counts as used now, and is dated now again,
     so that it lasts at most the keep time once the clock is right; the age of a video never goes
     negative.
3. **The file system work is in `media::PlaybackCache`.**
   - yt-dlp downloads into a `download-<process>-<n>` folder as before. A partial download is never
     a cached video: it is deleted when the download fails or is cancelled, and at the next start
     if the app did not end cleanly.
   - `keep` writes the video's **record** (`cache-entry.txt`: the format, the video source id, the
     video's file name and size, when it was last used, the thumbnail's file name and the title;
     one `key value` a line, plain file names only) and renames the download folder to
     `video-<readable id>-<FNV-1a hash>` in one step. A record is replaced through a temporary
     file and a rename, so it is never half written.
   - `find` is a **cache hit** only when the record reads back, names the same source and the video
     file has the recorded size; it then dates the video now. Anything else is a miss: a damaged
     copy (truncated, missing file, unreadable record) is deleted, so the video is downloaded
     again. A file that has the right size but cannot be decoded is not detected; emptying the
     cache fixes it.
   - The handle `CachedVideo` marks the video in use, counted per folder, until it is dropped, so
     that no clean-up or emptying deletes a video being played. A download the cache cannot keep
     (its earlier copy in use, the file system refusing the rename) is used as a temporary copy,
     deleted when dropped, as before.
4. **The engine** uses the cache through `EnginePorts`, with the wall clock it already reads:
   - preparing and **re-analysing** take the video from the cache when it is there, sending no
     download progress, and download it into the cache otherwise;
   - starting a round dates the video as used now, so the 7 days run from the last dance;
   - the cache is **cleaned up** when the app starts (after deleting partial downloads) and exits,
     after each preparation (the prepared video being in use), after `discard_choreography` (so a
     video larger than the limit goes once it is not in use) and after `stop_round`. A failed
     deletion (a file still open) is left for the next clean-up;
   - `delete_choreography` deletes the entry's cached video too.
5. **IPC, additive.** `LibraryEntry.cachedBytes` (the size, or `null` when not cached) and
   `ChoreographyLibrary.playbackCacheBytes` (every cached video counted, an entry deleted from the
   library included). A new command, `empty_playback_cache`, discards the prepared choreography,
   empties the cache but for what is in use and answers `{ freedBytes }`; `busy` while preparing or
   during a round. The window gets the `allow-empty-playback-cache` permission and nothing else.
6. **UI.**
   - A tile whose video is cached shows a small **"Pronto"** mark in the picture's top-left
     corner, opposite the length and clear of the "⋯" button, one word that never wraps; its
     button's accessible name adds "pronto, senza download".
   - The game menu (ADR 0027) gains **"Libera spazio (1,2 GB)"** between full screen and "Esci dal
     gioco". It asks first, in the menu itself, with the size and "No, tienili" selected; Escape
     says no and selects "Libera spazio" again (the prompt bar shows "Esc No" there, "Esc Chiudi"
     on the menu). Once confirmed the answers wait, then the menu says how much was freed, the
     library is loaded again without ready marks, and the menu stays open. With nothing cached it
     says so at once, without asking. Sizes are decimal: whole megabytes under a gigabyte, then
     gigabytes with one decimal.

## Consequences

- Dancing a video again within 7 days of its last dance starts at once, without the network and
  without meeting YouTube's refusals. Re-analysing a cached video skips the download too.
- The computer keeps up to 5 GB of videos (more only while a larger one is in use). A teacher who
  needs the space, or lends the laptop, frees it from the game menu.
- The content rule changes: videos are kept for a while on the teacher's computer. They are never
  committed, shared, exported or uploaded, and no frame or picture is taken from them to keep.
- Partial or damaged downloads cost one download again, never a wrong video.
- A video is dated when it is prepared or danced, not when the app merely lists it, so browsing
  the library never extends a video's life.
- The cache folder is served to the UI by the asset protocol, so it holds only the cache's own
  files: videos, their published thumbnails and records.
