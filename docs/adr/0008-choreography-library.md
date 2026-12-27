# ADR 0008 — The choreography library keeps poses and downloads the video again

- **Status:** Accepted. Downloading the video again on every preparation, and the consequences of keeping pose data only for replaying, are superseded by the playback cache of [ADR 0028](0028-playback-cache.md); the rest stands
- **Date:** 2026-12-23

## Context

A teacher dances the same few videos with many classes. Until now the app remembered a processed
video only when the teacher pasted its address again: the choreography store kept the cast, but
the teacher had to find the address somewhere else. The home screen should list the videos
prepared before so that the teacher picks one.

Constraints:

- The app keeps **pose data only**, never the video. Playing a stored choreography needs the video
  again, so it must be downloaded again.
- YouTube refuses downloads for a while (HTTP 403 or 429, "confirm you're not a bot") when the same
  video is downloaded many times in a row, which is exactly what a teacher replaying a video does.
- Casts stored by older versions have no title or date, and must keep working.
- The list must stay useful when one stored file is damaged.

## Decision

1. **The library is a view of the choreography store**, not a new store. `ChoreographyStore`
   gains `list` (every readable cast, with the problems of the unreadable ones, which are left
   out without hiding the others) and `delete` (deleting a missing cast succeeds). The
   `choreography_library` use case turns the casts into library entries, the most recently
   extracted first, and never fails: a store that cannot be listed gives an empty library with a
   problem.
2. **A library entry is computed from the cast**: duration from its timeline, candidate count,
   reference dancer and its rank, reference mirroring, dance segments detected for the reference
   dancer (before any dance trim, which is a round setting). Nothing is duplicated in storage that
   the cast already implies.
3. **The address comes from the video source id**: `youtube:<id>` gives the watch page, `url:<address>`
   the normalized address. The id is the store key, so there is no second address to keep in step,
   and every address of the same YouTube video still meets the same entry.
4. **Two optional fields join the cast**, without a new format version (as `reference_mirroring` did
   in ADR 0005): `video_title` (as yt-dlp reports it, cleaned to one line of at most 200 characters)
   and `extracted_at` (unix seconds of the extraction). An older file reads with neither: the UI
   shows its address, and it sorts after the dated entries. A title that cannot be a video title
   (blank) reads as none rather than making the file corrupted, since it is only shown. The title
   is captured on every download, so a cast stored without one gets it the next time its video is
   prepared.
5. **Picking an entry is preparing its address.** No new command: `prepare_choreography` already
   takes the cast from the store with the teacher's choices, so only the download runs. The store
   is touched only after a successful download, so a refused download leaves the library as it
   was.
6. **A refused download has its own error code**, `downloadRefused`, told apart from `network` and
   `videoUnavailable` by the yt-dlp message (HTTP 403 or 429, too many requests, the bot check,
   rate limiting). The UI tells the teacher to wait a few minutes and try again, and that the moves
   learnt are kept.
7. **Deleting asks first, in the app.** The home screen shows the question in place of the entry,
   with "Yes, delete" and "No, keep it" (Escape keeps it), never a browser `confirm()`. Deleting the
   prepared choreography discards it too. `delete_choreography` is refused during a preparation or a
   round, so that it never races `obtain_cast` saving the same file.

## Consequences

- Replaying a video costs a download (seconds to a minute), never an extraction (minutes).
- A video removed from its site stays in the library but cannot be played: preparing it fails with
  `videoUnavailable`, and the teacher may delete it.
- If YouTube keeps refusing, the teacher has to wait: keeping the video would avoid it, but would
  break the content rule.
- A future change of what an entry shows needs no storage change as long as the cast implies it.
