# IPC contract

How the UI (TypeScript, in the `WebView2` window) and the engine (Rust, in the Tauri crate) talk.
The decision behind it is [ADR 0003](adr/0003-desktop-shell-and-ipc.md); the terms are those of
[domain.md](domain.md).

| Side | Where |
|---|---|
| Rust DTOs and conversions from the domain | `apps/desktop/src-tauri/src/ipc/` |
| Rust command handlers | `apps/desktop/src-tauri/src/commands.rs` |
| TypeScript types | `apps/desktop/src/ipc/contract.ts` |
| Typed client (`Engine`, `TauriEngine`, `EngineError`, `videoSource`) | `apps/desktop/src/ipc/engine.ts` |
| Fake engine for UI tests (`FakeEngine`) | `apps/desktop/src/ipc/fake-engine.ts` |
| The app's updates: Rust side (`AppUpdates`), typed client (`TauriUpdater`) | `apps/desktop/src-tauri/src/updates.rs`, `apps/desktop/src/ipc/tauri-updater.ts` |
| Samples of everything below, generated from Rust | `apps/desktop/src/ipc/contract.fixtures.ts` |

## Conventions

- **Commands** (UI → engine) are Tauri commands named in `snake_case`. A command takes at most one
  request object (`request`, or `report` for `report_playback`) and, if it streams events, one
  channel (`onProgress` or `onEvent`).
- **Events** (engine → UI) go through the channel passed to the command, never through Tauri's
  global events. A channel delivers its events in the order they were sent.
- **Payloads** use `camelCase` field names. Unions are objects tagged by `type`
  (`{ "type": "countdownTick", "secondsLeft": 3 }`). Enumerations are `camelCase` strings
  (`"perfect"`, `"asIs"`).
- **Times** are seconds on the reference video's timeline (or durations in seconds), as JSON
  numbers, in fields whose names end in `Secs`. They match `<video>.currentTime`. A wall-clock
  date is a whole number of **milliseconds** since 1970-01-01 UTC, in a field whose name ends in
  `At` (`extractedAt`, `lastDancedAt`): `new Date(extractedAt)` reads it.
- **Optional request fields** may be left out; the engine then uses its default. Unknown request
  fields are rejected (`invalidRequest`), so that a typo fails loudly.
- **Response and event fields** are always present; a missing value is `null`.
- **Results** of commands without one are `null` on the wire and `void` in the client.
- **Errors**: every command rejects with `{ "code": ErrorCode, "message": string }`. The UI
  chooses what to show from the code; the message is an English explanation for logs.
- **Privacy:** only keypoints, judgements and scores cross the boundary (and, for the app's own
  updates, version numbers and release notes). No command or event
  carries a camera image, and none ever will. The only pictures that cross it are the video
  thumbnail the video site published for a library entry (`load_video_thumbnail`), for a dance of
  the community library (`load_community_thumbnail`: fetched for the answer, kept in memory only,
  never written to disk), or for the video being prepared (`videoFetched`), never a frame of the
  video, and the candidate snapshots
  (`load_candidate_snapshot`): small crops of frames of the prepared reference video, cut for the answer and held by the UI in memory only, never
  stored, logged or sent anywhere. Player names do not cross it either: the engine
  knows players by number, and only the UI, in memory, knows their names.

## Lifecycle

```
            prepare_choreography ──(onProgress)──► PreparedChoreography ◄── select_reference_dancer,
       (or reanalyse_choreography)                        │ videoPath → <video src>   select_reference_mirroring,
                       │                                  │                           join_candidates, separate_candidate
                       ▼                                  ▼                         (any number of times, between rounds)
   start_round ──(onEvent)──► countdownTick… countdownFinished ──► UI plays the video
                                 │   livePoses (from the start)        │
                                 │                                     ▼ report_playback
                                 ▼                                       playing / timeUpdate /
         moveJudged / moveUnseen / moveSkipped / paused / resumed ◄─ paused / seeked / ended
                                 │
                                 ▼
                       finished (results)  or  stopped (stop_round)
```

There is at most one preparation or one round at a time. A prepared choreography (and its local
video) stays available for any number of rounds, so that several groups of students can dance the
same video, until it is discarded or another video is prepared. Its video stays in the playback
cache afterwards ([ADR 0028](adr/0028-playback-cache.md)), so that preparing it again needs no
download, until the cache's policy deletes it or `empty_playback_cache` empties the cache.

## Commands

| Command | Arguments | Result | Errors |
|---|---|---|---|
| `prepare_choreography` | `request: { url }`, `onProgress: Channel<PreparationProgress>` | `PreparedChoreography` | `invalidUrl`, `busy`, `cancelled`, `videoUnsupported`, `videoUnavailable`, `network`, `downloadRefused`, `toolMissing`, `downloadFailed`, `videoUnreadable`, `poseModelUnavailable`, `poseEstimationFailed`, `noDancerFound`, `extractionFailed` |
| `reanalyse_choreography` | `request: { videoSourceId }`, `onProgress: Channel<PreparationProgress>` | `PreparedChoreography` | `invalidRequest`, `noChoreography`, `storeUnavailable`, then as `prepare_choreography` |
| `cancel_preparation` | — | `null` | — |
| `select_reference_dancer` | `request: { trackId }` | `ReferenceDancerSelected` | `noChoreography`, `busy`, `invalidRequest` |
| `select_reference_mirroring` | `request: { mirroring }` | `ReferenceMirroringSelected` | `noChoreography`, `busy` |
| `join_candidates` | `request: { videoSourceId, trackIds }` | `CandidatesChanged` | `noChoreography`, `busy`, `invalidRequest` |
| `separate_candidate` | `request: { videoSourceId, trackId }` | `CandidatesChanged` | `noChoreography`, `busy`, `invalidRequest` |
| `discard_choreography` | — | `null` | `busy` |
| `list_choreographies` | — | `ChoreographyLibrary` | — |
| `load_video_thumbnail` | `request: { videoSourceId }` | `VideoThumbnail` | `invalidRequest` |
| `load_candidate_snapshot` | `request: { videoSourceId, trackId }` | `CandidateSnapshot` | `invalidRequest` |
| `delete_choreography` | `request: { videoSourceId }` | `null` | `invalidRequest`, `busy`, `storeUnavailable` |
| `empty_playback_cache` | — | `PlaybackCacheEmptied` | `busy` |
| `list_cameras` | — | `CameraInfo[]` | `cameraFailed` |
| `start_round` | `request: StartRoundRequest`, `onEvent: Channel<RoundEvent>` | `RoundStarted` | `noChoreography`, `busy`, `invalidTrim`, `invalidSettings`, `invalidRequest`, `noDanceSegment`, `cameraNotFound`, `cameraUnavailable`, `cameraFailed`, `poseModelUnavailable` |
| `report_playback` | `report: PlaybackReport` | `null` | `invalidRequest` |
| `stop_round` | — | `null` | — |
| `check_for_update` | — | `UpdateCheck` | `network`, `updateFailed` |
| `install_update` | `onProgress: Channel<UpdateProgress>` | `null` (never, on success: the app restarts) | `invalidRequest`, `busy`, `cancelled`, `network`, `updateFailed` |
| `cancel_update` | — | `null` | — |
| `get_colleagues_server` | — | `ColleaguesServer` | — |
| `connect_colleagues_server` | `request: { invitation }` | `ColleaguesServer` | `invalidInvitation`, `network`, `accessKeyRefused`, `serverIncompatible`, `storeUnavailable` |
| `disconnect_colleagues_server` | — | `null` | `storeUnavailable` |
| `set_analysis_sharing` | `request: { sharing }` | `ColleaguesServer` | `invalidRequest`, `storeUnavailable` |
| `list_community_dances` | `request: { page?, search?, retry? }` | `CommunityDances` | `invalidRequest` |
| `load_community_thumbnail` | `request: { videoSourceId }` | `VideoThumbnail` | `invalidRequest` |

Any command may also reject with `invalidRequest` (malformed arguments) or `internal` (a bug).
No command rejects with `notImplemented` any more; the code is kept for commands added later.

### `prepare_choreography`

Gets the reference video ready to dance: discards any prepared choreography, takes the video from
the playback cache or, when the cache does not hold it whole, downloads it into the cache, gets its
choreography from the choreography store or by extraction, and detects its dance segments. A video
taken from the cache sends no `downloading` progress.

- `request.url`: the video URL as the teacher pasted it.
- Progress, through `onProgress`, in this order (each stage may be skipped):
  1. `{ type: "downloading", downloadedBytes, totalBytes }`, repeatedly. `totalBytes` is `null`
     when unknown. The video may arrive as several files, so `downloadedBytes` can restart from 0.
  2. `{ type: "videoFetched", title, thumbnail }`, once, when the video is here (right after the
     download, or first for a video taken from the playback cache), for the loading screen: `title` is the video title as the video site reported
     it, or `null`; `thumbnail` the video thumbnail made from the picture the site published, as
     a `data:image/jpeg;base64,…` URL like `load_video_thumbnail`'s, or `null` when there is
     none or it cannot be made. Never a frame of the video. It is never skipped: it is sent
     whether or not the choreography comes from the store or the video from the cache.
  3. `{ type: "lookingUpSharedAnalysis" }`, once, while the colleagues' server is asked for the
     video's shared analysis ([ADR 0033](adr/0033-shared-analysis-server.md)). Sent only when the
     choreography is not in the store, the computer is connected to a colleagues' server that did
     not fail in the last 10 minutes, and the video comes from YouTube; never by
     `reanalyse_choreography`.
  4. `{ type: "downloadingSharedAnalysis", downloadedBytes, totalBytes }`, repeatedly, while the
     shared analysis downloads (`totalBytes` is `null` when unknown). When the server has none,
     or it cannot be used (the server is unreachable or slow, the analysis is damaged or does not
     fit the video here), the preparation goes on with the next stages, as without a server, and
     says nothing to the teacher.
  5. `{ type: "preparingPoseModels" }`, once, while the pose models are checked (and downloaded on
     first use). Skipped when the choreography comes from the store or from a colleague.
  6. `{ type: "extracting", reachedSecs, durationSecs }`, repeatedly. Skipped when the
     choreography comes from the store or from a colleague.
  No progress is sent after the command settles.
- Result `PreparedChoreography`:
  - `videoSourceId`: the video source id (`youtube:<id>` or the normalized URL);
  - `videoPath`: the absolute path of the local copy. Play it with
    `video.src = videoSource(prepared)` (Tauri's `convertFileSrc`); see *The local video* below;
  - `durationSecs`, `fromStore`;
  - `analysisOrigin`: where the moves came from: `"store"` (this computer's choreography store,
    as `fromStore`), `"colleagues"` (a colleague's shared analysis, downloaded from the
    colleagues' server: the lobby asks the teacher to check the reference dancer) or
    `"extracted"` (studied on this computer now);
  - `danceSegments: { startSecs, endSecs }[]`: detected for the reference dancer, before any
    dance trim. **Empty** when nothing was detected: the teacher must set a dance trim to start a
    round;
  - `candidates: Candidate[]`: the people who could be the reference dancer, best first, never
    empty. Each has `trackId`, `screenTimeSecs`, `proposed` (true for the first only), `hidden`
    and `poses`: up to 8 poses spread over the video, in order, each `{ keypoints: Keypoint[] }`
    with 17 keypoints in normalized image coordinates **of the video**. They are for skeleton
    thumbnails, shown until the candidate's snapshot comes from `load_candidate_snapshot`, or
    when there is none. `hidden` is true for a **brief
    candidate**, on screen for less than the screen time threshold of the video (10 % of its dance
    time, at least 5 s; see `domain.md`), never for the proposed candidate nor the reference
    dancer. The picker hides those until the teacher asks to show everyone, and numbers the others
    first, as the library does. `parts` lists, in increasing order, the track ids of the candidates
    joined into this one (its own `trackId` is the smallest), by the teacher with
    `join_candidates` or by **re-linking** across camera cuts during extraction; it is empty for a
    candidate nobody joined. `automaticJoin` is true when re-linking made the join (see
    *Automatic join* in `domain.md`): the picker says so, and `separate_candidate` takes it apart
    like the teacher's own, after which the parts are **kept apart**, also through a re-analysis.
    `stagePosition` is where the candidate stands
    across the video, from left to right as the video shows it: the median x of the centre of
    their body box, in the normalized image coordinates of the video (see *Stage position* in
    `domain.md`), or `null` when their body boxes never have an area. The UI makes the line-up
    proposal from it. `danceSegments` (`{ startSecs, endSecs }[]`) are the candidate's own
    detected dance segments, before any dance trim, as if they were the reference dancer or a
    player's dancer, possibly **empty**: the ready screen foresees from them which players would
    be resting players with the trim and line-up chosen, and warns the teacher;
  - `referenceDancer`: the `trackId` of the reference dancer. The proposed candidate, unless the
    teacher chose another one for this video before (the choice is remembered in the
    choreography store);
  - `mirroring`: how the players copy the reference dancer, `"mirrored"` (like a mirror: they
    move the arm they see on their side of the screen) or `"asIs"` (with the same arm as the
    dancer). `"mirrored"` unless the teacher chose otherwise for this video before (remembered
    in the choreography store). Every round of the video uses it;
  - `dancerLineup: number[] | null`: the dancer line-up of the last round of two players or more
    started of this video: the `trackId` of the candidate each player followed, from player 1 (1 to
    4 of them, each a candidate, the same one possibly more than once), remembered in the
    choreography store; `null` when no such round was started with a line-up (never danced by
    several players, a cast stored before line-ups were kept this way, or a round without one).
    The ready screen starts from it: a line-up that gives every player one and the same dancer
    means that the teacher chose that everyone follows the same dancer (the reference dancer);
    another line-up gives each player their own; `null` lets each player follow their own dancer
    by default when the video shows several dancers;
  - `storeProblems: string[]`: choreography store failures that were worked around. Informational;
  - `carriedOver`: `null`; see `reanalyse_choreography`.
- Rejects with `busy` while another preparation or a round runs, and with `cancelled` after
  `cancel_preparation`. Nothing is kept when it fails.
- **From the library:** the UI prepares an entry of `list_choreographies` by sending its
  `videoUrl`. Its cast comes from the store with the teacher's choices, so only `downloading` is
  reported and `fromStore` is `true`: the video is downloaded again because the app never keeps
  it. When the video site refuses the download (`downloadRefused`, e.g. YouTube after the same
  video was downloaded many times in a row), nothing is extracted and the stored choreography
  stays in the library: the teacher tries again later.
- When the download reports the video's title, it is kept with the cast for the library, also
  when the cast comes from the store and had no title (or another one) before.
- When the download brings the thumbnail the video site publishes, it is made into a small JPEG
  (fitted into 320×320 pixels) and kept with the cast as its video thumbnail, replacing any
  earlier one: preparing a library entry again fills in a missing thumbnail. A thumbnail that
  cannot be made is skipped, and one that cannot be kept is reported in `storeProblems`; neither
  fails the preparation.

- **Sharing.** After an extraction of a YouTube video, when the computer is connected to a
  colleagues' server and analysis sharing is on, the engine uploads the cast as extracted, before
  any choice of the teacher, in the background: the command never waits for it. An upload that
  fails waits in the sharing queue (at most 20 analyses, 14 days), sent again at start, after each
  preparation and after connecting or turning sharing on.

### `select_reference_dancer`

Makes one of the candidates of the prepared choreography the reference dancer, without extracting
again: the choreography and the dance segments now follow that person. The choice is saved in the
choreography store, so the next preparation of the same video starts with it.

- `request.trackId`: the `trackId` of one of `PreparedChoreography.candidates`. Choosing the
  current reference dancer is allowed and changes nothing.
- Result `ReferenceDancerSelected`: `referenceDancer` (the chosen `trackId`), `danceSegments`
  (detected for the new reference dancer, before any dance trim, possibly **empty**) and
  `storeProblems` (the choice could not be remembered; it still holds until the video is
  discarded).
- Rejects with `noChoreography` when nothing is prepared, `busy` while a preparation or a round
  runs, and `invalidRequest` for a `trackId` that is not a candidate. The reference dancer is
  unchanged when it rejects.

### `select_reference_mirroring`

Chooses how the players copy the reference dancer of the prepared choreography, for every round
from now on. The choice is saved in the choreography store with the cast, so the next preparation
of the same video starts with it. See *Reference mirroring* in `architecture.md` for why the
default is `"mirrored"`.

- `request.mirroring`: `"asIs"` or `"mirrored"`. Choosing the current one is allowed and changes
  nothing. Anything else is `invalidRequest`.
- Result `ReferenceMirroringSelected`: `mirroring` (the chosen one) and `storeProblems` (the choice
  could not be remembered; it still holds until the video is discarded).
- Rejects with `noChoreography` when nothing is prepared and `busy` while a preparation or a round
  runs. The reference mirroring is unchanged when it rejects.
- The client waits for the answer before calling `start_round`: separate invokes may be handled
  out of order.

### `join_candidates`

Joins candidates of the prepared choreography that the teacher says are one person (a dancer split
by a camera cut, for example) into one **joined candidate**, without extracting again. See
*Candidate join* in `domain.md`. The join is saved in the choreography store with the cast, the
parts kept as they were, so the next preparation of the same video, and its library entry, show
the candidates joined.

- `request.videoSourceId`: `PreparedChoreography.videoSourceId`, the video the teacher sees.
- `request.trackIds`: the `trackId`s of at least two different candidates. A joined candidate
  among them joins with all its parts. The same id given twice counts once.
- Result `CandidatesChanged`:
  - `candidates`: every candidate, ranked again, best first, as `PreparedChoreography.candidates`
    (`proposed` and `hidden` recomputed). The joined candidate has the smallest track id of its
    parts, their screen time added up (a moment two parts share counted once), the better pose of
    the two where two parts overlap, and its `parts`;
  - `referenceDancer`: the joined candidate when the reference dancer was one of those joined,
    otherwise unchanged;
  - `danceSegments`: detected for the reference dancer, before any dance trim, possibly **empty**;
  - `storeProblems`: the join could not be remembered; it still holds until the video is
    discarded.
- Any candidate snapshot loading for the video is cancelled (`load_candidate_snapshot` answers no
  picture): the UI loads the snapshots of the candidates that changed again.
- Rejects with `noChoreography` when nothing is prepared or another video is, `busy` while a
  preparation or a round runs, and `invalidRequest` for fewer than two different candidates or a
  `trackId` that is no candidate. Nothing changes when it rejects.
- The client waits for the answer before calling `start_round`.

### `separate_candidate`

Separates a joined candidate of the prepared choreography into its parts again, exactly as they
were before the join. The change is saved in the choreography store.

- `request.videoSourceId`: `PreparedChoreography.videoSourceId`.
- `request.trackId`: the `trackId` of a candidate with `parts`.
- Result `CandidatesChanged`, as for `join_candidates`: the parts come back as candidates, ranked
  again. The reference dancer stays on the part with the joined candidate's `trackId`.
- Rejects as `join_candidates` does, with `invalidRequest` for a `trackId` that is no joined
  candidate.

### `reanalyse_choreography`

Analyses a library entry again: like `prepare_choreography`, but its choreography is always
extracted again, with the current person tracking and track stitching, and the fresh cast replaces
the stored one, with the teacher's choices carried over where they can be (choice carry-over, see
`domain.md`). The UI asks the teacher to confirm first, in the app: it takes about as long as the
video.

- `request.videoSourceId`: the `videoSourceId` of a `LibraryEntry`.
- Progress, through `onProgress`: `downloading`, `videoFetched`, `preparingPoseModels`, then
  `extracting`, as for `prepare_choreography`; none is skipped for the store. A video in the
  playback cache is not downloaded again, so `downloading` is skipped for it; `videoFetched` is
  still sent.
- Result `PreparedChoreography`, as for `prepare_choreography`, with `fromStore: false` and
  `carriedOver: { referenceDancer, joinsKept, joinsDropped, playerDancersDropped }`:
  - `referenceDancer`: whether the reference dancer was found again among the fresh candidates;
    if not, `referenceDancer` of the result is the proposed candidate, and the UI tells the teacher
    to check whom to follow;
  - `joinsKept`: how many of the teacher's candidate joins hold for the fresh candidates, made
    again or no longer needed because track stitching joined their parts by itself;
  - `joinsDropped`: how many were dropped, fewer than two of their parts being found again. The UI
    tells the teacher;
  - `playerDancersDropped`: how many players of the dancer line-up had their dancer dropped, not
    found again among the fresh candidates: `dancerLineup` of the result gives them the reference
    dancer instead, and the UI tells the teacher. The other players' dancers are carried over like
    the reference dancer, following joins made again.
  The reference mirroring is always kept. The video title and thumbnail are refreshed as for
  `prepare_choreography`; without a title reported, the stored one is kept.
- Rejects with `invalidRequest` when `videoSourceId` is not a video source id, `noChoreography`
  when the library has no entry for it, `storeUnavailable` when the stored entry cannot be read,
  `busy` while another preparation or a round runs, `cancelled` after `cancel_preparation`, and
  with the errors of `prepare_choreography` when the download or the extraction fails
  (`downloadRefused` included). **The stored cast stays as it was** when the download or the
  extraction fails or is cancelled: the fresh cast is saved only once fully extracted (a
  cancellation in the moment after that keeps the fresh cast). A failure to save it is reported
  in `storeProblems`.

### `cancel_preparation`

Cancels the preparation in progress, whose `prepare_choreography` or `reanalyse_choreography` then
rejects with `cancelled`.
Does nothing, successfully, when nothing is being prepared.

### `discard_choreography`

Forgets the prepared choreography. Its video stays in the playback cache, unless the cache's
policy deletes it now (a video larger than the size limit, kept only while it was in use). Does
nothing when none is prepared. Rejects with `busy` while a round runs. Closing the app has the
same effect; the engine deletes partial downloads left behind at start, and cleans the playback
cache up at start, after each preparation, discard and `stop_round`, and at exit.

### `list_choreographies`

The choreography library: the choreographies in the store, for the home screen. Never rejects and
never waits for a preparation or a round: a store that cannot be read gives an empty library with
a problem.

- Result `ChoreographyLibrary`:
  - `entries: LibraryEntry[]`: in the library order: the entries danced first, the most recent
    `lastDancedAt` first; then the entries never danced, the most recent `extractedAt` first, and
    those without `extractedAt` (stored by older versions) last. Ties go to the most recent
    `extractedAt`, then to `videoSourceId`. Each has:
    - `videoSourceId`: the key of the stored choreography, for `delete_choreography`;
    - `videoUrl`: the address to prepare it again with, derived from `videoSourceId` (the watch
      page of a YouTube video, or the stored address);
    - `title`: the video's title as the video site reported it, or `null` for choreographies
      stored before titles were kept (the UI then shows `videoUrl`);
    - `signaturePose`: the signature pose of the reference dancer (`{ keypoints }`, 17 keypoints
      in normalized image coordinates of the video, as the candidates' poses), drawn as a skeleton
      when the entry has no video thumbnail, or `null` when the dancer is never seen clearly. See
      *Signature pose* in `domain.md` for how it is chosen;
    - `durationSecs`: the video's length, from its sampled timeline;
    - `candidateCount` (the offered candidates: those `prepare_choreography` would not mark
      `hidden`), `referenceDancer` (its `trackId`) and `referenceDancerRank` (its place among the
      offered candidates, from 1: the ready screen's number);
    - `mirroring`: the reference mirroring the teacher chose last;
    - `danceSegmentCount`: the dance segments detected for the reference dancer, before any dance
      trim;
    - `extractedAt`: when the choreography was extracted, in milliseconds since 1970-01-01 UTC, or
      `null` for choreographies stored before it was kept;
    - `lastDancedAt`: when the last round of the video started (`start_round`), in milliseconds
      since 1970-01-01 UTC, or `null` when it was never danced (or not since this date was kept).
      A date per video only: nothing about the players;
    - `cachedBytes`: how many bytes the video takes in the playback cache, or `null` when it is
      not there. A cached video is **ready**: preparing it needs no download, and the tile shows a
      "Pronto" mark.
  - `storeProblems: string[]`: stored choreographies that could not be read (damaged, another
    format version) and are left out, or why the store could not be listed. Informational.
  - `playbackCacheBytes`: how many bytes the playback cache takes, every whole cached video
    counted (one whose library entry was deleted too): what `empty_playback_cache` would free. The
    game menu shows it on "Libera spazio".

### `load_video_thumbnail`

The video thumbnail of a library entry, for its card on the home screen. It is sent one entry at
a time, apart from `list_choreographies`, so that the list stays small with many entries; the UI
loads the thumbnails of all the entries listed, together. Never waits for a preparation or a
round.

- `request.videoSourceId`: an entry's `videoSourceId`. Anything that is not a video source id is
  `invalidRequest`.
- Result `VideoThumbnail`: `dataUrl`, the picture as a `data:image/jpeg;base64,…` URL (a JPEG of at
  most 640 pixels a side and 64 KiB; 320×180 for a 16:9 video), or `null` when the entry has none:
  none was published, it could not be made, the choreography was stored before thumbnails were
  kept, or the stored picture is damaged. The UI then draws `signaturePose`. The CSP allows
  `data:` images, so the picture never comes from the network at display time.

### `load_candidate_snapshot`

The candidate snapshot of a candidate of the prepared choreography, for their card on the ready
screen, so that the teacher recognises who is who. The engine cuts it from the local copy of the
prepared video when asked (ffmpeg seeks to the candidate's snapshot moment, crops the snapshot
crop and scales it to 240 pixels tall, piping a JPEG: nothing is written to disk; a few hundred
milliseconds on a school laptop), answers it and keeps nothing. The UI asks for the candidates one
at a time, the offered ones first (best ranked first), then the brief ones, while the ready screen
shows and only when there are several candidates, and holds the snapshots in memory for the
prepared video, forgetting them with it. The picker stays usable meanwhile, showing the skeletons.

- `request.videoSourceId`: the prepared choreography's `videoSourceId`; anything that is not a
  video source id is `invalidRequest`. `request.trackId`: one of its candidates; another track id
  of the prepared video is `invalidRequest`.
- Result `CandidateSnapshot`:
  - `dataUrl`: the picture as a `data:image/jpeg;base64,…` URL (a portrait JPEG of at most 480
    pixels a side and 48 KiB, usually 180×240 and a few KiB), or `null` when there is none: the
    video is not the prepared one or was discarded, a preparation or a round runs, the candidate
    is never seen clearly (no snapshot moment), or ffmpeg failed. The UI then keeps the skeleton.
  - `highlight`: `{ left, top, width, height }`, where the candidate is in the picture, as shares
    of its width and height in [0, 1], when another candidate reaches into the crop; otherwise
    `null`. The UI frames the candidate and dims the rest of the picture.
- Discarding the video, preparing another one, deleting it from the library or starting a round
  cancels the snapshots being cut, which then answer `null`; the video file is deleted once they
  have let go of it.

### `delete_choreography`

Deletes a choreography from the store, with its video thumbnail and its video in the playback
cache, after the teacher confirmed it in the UI. Deleting one that is not stored does nothing,
successfully. When it is the prepared choreography, it is discarded too, as by
`discard_choreography`.

- `request.videoSourceId`: an entry's `videoSourceId`. Anything that is not a video source id is
  `invalidRequest`.
- Rejects with `busy` while a preparation or a round runs, and with `storeUnavailable` when the
  stored file cannot be deleted. The library is unchanged when it rejects.

### `empty_playback_cache`

Empties the playback cache, after the teacher confirmed it in the game menu ("Libera spazio",
[ADR 0028](adr/0028-playback-cache.md)): discards the prepared choreography, if any, and deletes
every cached video, whole or damaged. The choreography library is unchanged: each video is
downloaded again the next time it is danced. A video still in use (a candidate snapshot finishing)
or a file the system refuses to delete is left for the next clean-up.

- Result `PlaybackCacheEmptied`: `freedBytes`, the bytes the deleted videos took (0 for an empty
  cache).
- Rejects with `busy` while a preparation or a round runs. Nothing changes then.

### `list_cameras`

The cameras the players can be filmed with: `{ index, name }[]`, possibly empty. `index` is what
`start_round` takes; `name` is the operating system's name for the camera.

### `start_round`

Opens the camera, starts the live pose pipeline and sets up the round of the prepared
choreography, which starts counting down.

- `request: StartRoundRequest`, every field optional:
  - `cameraIndex`: from `list_cameras`; the first camera (0) when left out;
  - `players`: how many players dance, 1 to 4 (`MAX_PLAYERS`), each in their own zone; 1 when left
    out, or as many as `bibs` when that is given. Anything else is `invalidSettings` (a number that is
    not a whole number from 0 to 255 is `invalidRequest`);
  - `bibs`: the bib colour of each player, from player 1: `"red"`, `"orange"`, `"yellow"`, `"green"`
    or `"blue"` (`BIB_COLOURS`). The players are then told apart by bib colour, with a zone fallback;
    by zone alone when left out. No colour, more than four, a colour given twice, or a number of
    colours other than `players` is `invalidSettings`; an unknown colour is `invalidRequest`;
  - `dancers`: the dancer line-up, when each player follows their own dancer: the `trackId` of the
    candidate each player follows, from player 1, one per player (the same one possibly more than
    once). Every player follows the reference dancer when left out. A number of dancers other than
    `players` is `invalidSettings`; a `trackId` that is no candidate is `invalidRequest`. Once the
    round has started, the engine keeps the line-up with the choreography as it is given, even
    when it gives every player the same dancer (the ready screen sends the reference dancer for
    every player when the teacher chose that everyone follows the same dancer), for
    `PreparedChoreography.dancerLineup`, or forgets the one it kept when `dancers` is left out. A
    round of one player leaves the kept line-up as it is;
  - once the round has started, the engine also keeps with the choreography when it started, as
    when the video was last danced (`LibraryEntry.lastDancedAt`), so that `list_choreographies`
    lists it first;
  - `trim: { startSecs?, endSecs? }`: the dance trim, applied to the dance segments of each
    player's dancer: each part keeps its dancer's segments inside the trim, and a player whose
    dancer has none there is a **resting player** for the whole round. Only when no player's
    dancer has any segment inside the trim does every part dance the whole trim, so that a trim
    never leaves the round with nothing to dance;
  - `settings: { countdownSecs?, moveLengthSecs?, lagToleranceSecs? }`: countdown 0–10 s
    (default 3), move length 0.1–5 s (default 1), lag tolerance 0–2 s (default 0.5). There is no
    mirroring setting: the round uses the reference mirroring of the prepared choreography
    (`PreparedChoreography.mirroring`, changed with `select_reference_mirroring`), and a
    `mirroring` field is rejected (`invalidRequest`) like any unknown field.
- Result `RoundStarted`: `danceSegments` (trim applied, never empty: the round segments, those of
  every player's dancer together), `moves: { index, startSecs, endSecs }[]` (never empty, `index`
  from 0 in timeline order, cut from the round segments and shared by every player),
  `countdownSecs`, `players` (as requested), `bibs` (the bib colours as requested, or `null` by
  zone), `camera: { width, height, framesPerSecond }`, `storeProblems: string[]` (the dancer
  line-up or the date could not be remembered; the round runs all the same. Informational), and
  `restingPlayers: number[]`: the resting players, by player index from 0, in increasing order,
  whose dancer does not dance in the round (not inside the trim, or never): they get no round
  event at all, and the results show them apart from the ranking. Empty when everyone dances.
- **Parts.** Each player is judged against the choreography of their own dancer, on the moves of
  their dancer's dance segments only: a move in which their dancer does not dance (off stage, or
  resting) is a resting move for them, with no event, no points and their streak unchanged.
  The playback clock, the moves and the lag tolerance are the same for every player. Without
  `dancers`, every player's part is the reference dancer's, as before.
- **Zones.** With several players, the players' view (the camera image mirrored, as the UI draws
  the skeletons) is split into `players` equal vertical columns: player 1 (index 0) dances in the
  leftmost, as the players see it, which is the right of the camera image. With one player the
  whole frame is the zone. The engine assigns at most one person to each player, frame by frame
  (see *Player slots by zone* in `architecture.md`); a player with nobody in their zone gets MISS.
- **Bibs.** With `bibs`, a player is whoever wears their bib colour, wherever they stand; a player
  whose bib is not recognised falls back to their zone (see *Player slots by bib colour* in
  `architecture.md`). The engine samples the torso colours from the camera frames in memory: no
  colour, pixel or image crosses the boundary, only the player each person was assigned to.
- Events through `onEvent` (see *Round events*). They may arrive **before** the promise resolves;
  the client passes the handler with the call, so none is lost.
- Rejects with `noChoreography` when nothing is prepared, `busy` while preparing or during another
  round, `invalidTrim` when the trim does not fit the video, `invalidSettings` for a setting, a
  number of players out of range or a number of dancers other than `players`, `invalidRequest`
  for a dancer who is no candidate, `noDanceSegment` when no player's dancer has anything left to
  dance, or a camera or pose model error. Nothing is left running, and no line-up or date is kept,
  when it fails.

### `report_playback`

Tells the engine what the `<video>` element just did. The UI owns playback; the engine stamps each
report on its monotonic clock when it arrives, drives the playback clock and the round from it.

| `report.type` | Send on the `<video>` event | Engine |
|---|---|---|
| `playing` | `playing` | playback clock `play`; round `resume` if paused |
| `timeUpdate` | `timeupdate`, while playing | playback clock `resync`; round `playback_at` |
| `paused` | `pause`, unless `video.ended` (the `pause` fired just before `ended`) | playback clock `pause`; round `pause` |
| `seeked` | `seeked` | playback clock `seek`; round `seek` |
| `ended` | `ended` | playback clock `pause` (frames captured before the end keep their timestamp); round `resume` if paused; round `end_playback` once a frame captured after the end comes out, after 1 s, or at once when the camera is stalled or failed; the clock then stops. Later reports are ignored |

Each report carries `positionSecs`, the `currentTime` when the event fired. Reports that do not fit
the round phase, and all reports outside a round, are ignored without error: they race with the
teacher's commands. Only a negative or non-finite position is rejected (`invalidRequest`).
The client sends reports **one at a time**: the next is invoked once the previous one has settled,
because separate invokes may otherwise be handled out of order.

### `stop_round`

Stops the round: the channel receives `stopped` with the scorecards so far, then nothing more, and
the camera is released. Does nothing, successfully, when no round runs.

### `check_for_update`

Asks the update manifest on GitHub Releases whether a newer version of the app is published
([ADR 0031](adr/0031-in-app-updates.md)). The request carries nothing about the players or the use
of the game, nor the installed version: the manifest's address is fixed. A release is newer by
semantic versioning precedence (`0.1.0-alpha.2` > `0.1.0-alpha.1`, `0.1.0` > `0.1.0-alpha.2`,
build metadata ignored); the engine never offers the installed version or an older one. The
engine remembers the update it found for `install_update`.

- `{ "type": "upToDate", "currentVersion": "0.1.0" }`: nothing newer is published.
- `{ "type": "available", "currentVersion", "version", "notes" }`: `notes` are the release notes,
  trimmed and at most 2000 characters, or `null`.
- Rejects with `network` when the manifest cannot be reached (offline, a blocked network, a
  timeout after 15 s), and `updateFailed` otherwise (no manifest published, none for this
  platform). The UI says nothing about a failure at start-up.

### `install_update`

Downloads the installer of the update the last `check_for_update` found, verifies its signature
against the app's public key (and that it was signed for the announced version), and runs it
passively, per user: the app exits, and the installer starts the new version when it is done. The
UI calls it from the home screen only. Progress goes to `onProgress`:

| `type` | Fields | When |
|---|---|---|
| `downloading` | `downloadedBytes`, `totalBytes` (or `null` when unknown) | at the first chunk, then every hundredth of the installer (every MiB when its size is unknown) |
| `installing` | — | downloaded and verified: the installer runs now |

- Rejects with `invalidRequest` when no update was found, `busy` while another download runs,
  `cancelled` after `cancel_update`, `network` when the download fails, `updateFailed` when the
  installer is missing, its signature does not match or it cannot start. The installed version
  stays in every case.

### `cancel_update`

Stops the download of `install_update`, which then rejects with `cancelled`. Does nothing,
successfully, when nothing downloads; an installer already running cannot be stopped.

### `get_colleagues_server`

The colleagues' server this computer is connected to ([ADR 0033](adr/0033-shared-analysis-server.md)),
from the server access saved in the app's local data (`colleagues-server.json`). The access key
never leaves the engine: no response and no event carries it, and it is never logged.

- `{ "type": "notConnected" }`: no server (also when the saved access cannot be read).
- `{ "type": "connected", "host", "label", "sharing", "status" }`: `host` is the server's host
  (and port, when not the default), `label` the name the product owner gave the key, `sharing`
  whether new analyses are shared, `status` how the server fared lately: `"ready"`,
  `"unreachable"` (it failed in the last 10 minutes: preparations do not ask it meanwhile) or
  `"keyRefused"` (it refused the key: the teacher pastes a new invitation).

### `connect_colleagues_server`

Connects this computer with a **server invitation**, the line `https://<host>[:port]/#<access key>`
the teacher pasted (`http://` only for a loopback address). The engine checks the key's check
symbol before any network, then calls `GET /v1/status` with the key, and saves the access only
when the server answers with the key's label. It replaces any earlier server; the sharing switch
stays as it was, on for a first server. The sharing queue is sent at once, in the background.

- Rejects with `invalidInvitation` (not an invitation, or a mistyped key), `network` (the
  server cannot be reached in time), `accessKeyRefused` (`401`: the key is unknown or revoked),
  `serverIncompatible` (the address answers, but not as a colleagues' server of this protocol),
  `storeUnavailable` (the access cannot be saved). Nothing changes when it rejects.

### `disconnect_colleagues_server`

Deletes the saved access and the sharing queue. Does nothing, successfully, without a server.
Rejects with `storeUnavailable` when the file cannot be deleted.

### `set_analysis_sharing`

Turns sharing of new analyses on or off (`request.sharing`), and answers with the server as
`get_colleagues_server` does. Turning it off empties the sharing queue; turning it on sends it.
Rejects with `invalidRequest` without a server, `storeUnavailable` when it cannot be saved.

### `list_community_dances`

One page of the **community library** ([ADR 0033](adr/0033-shared-analysis-server.md), section 4):
the analyses colleagues shared for this app's analysis profile, the most recently shared first, 8
a page (the 4 × 2 grid of the library). The UI asks for the page on show and the next one ahead.
A server that fails gives no error code: the community library says so in place of its tiles.

- `request.page`: the page, from 1; the first when left out. `0` is `invalidRequest`; a page past
  the last answers with no entries and the total.
- `request.search`: what to search the titles for, without case or accents; fewer than 2
  characters (after trimming) lists every dance. Over 1000 characters is `invalidRequest`.
- `request.retry`: the teacher pressed "Riprova": the server is asked even if it failed in the
  last 10 minutes (the cool-down), or refused the key. Without it, a computer in the cool-down
  answers `unreachable` and one whose key was refused answers `keyRefused`, without asking.
- Result `CommunityDances`, by `type`:
  - `{ "type": "page", "page", "perPage", "total", "pageCount", "entries" }`: `total` dances
    found on every page together, `pageCount` at least 1, and `entries`, each a
    `CommunityDance`: `key` (the analysis key, 64 hexadecimal digits), `videoSourceId` (always
    `youtube:`), `videoUrl` (what `prepare_choreography` takes), `title`, `durationSecs`,
    `sharedOn` (`YYYY-MM-DD`, the UTC day it was first shared), `downloads`, and `inLibrary`
    (the video is in this computer's library: the tile's "Già tuo" mark). Never who shared it.
  - `{ "type": "notConnected" }`: this computer has no colleagues' server; the library shows no
    tabs.
  - `{ "type": "unreachable" }`: the server could not be reached, answered something that is not
    a page, or failed in the last 10 minutes.
  - `{ "type": "keyRefused" }`: the server refused the access key; a new invitation is needed.

Choosing a community dance prepares its `videoUrl` with `prepare_choreography`: the store wins
when the video is already in the library, otherwise the colleague's analysis downloads
(`lookingUpSharedAnalysis`, `downloadingSharedAnalysis`) instead of a study.

### `load_community_thumbnail`

The picture YouTube published for a community dance's video, for its tile. The engine fetches it
from the site's fixed address of the id (`https://i.ytimg.com/vi/<id>/mqdefault.jpg`; no redirect,
3 s to connect, 10 s in all, at most 64 KiB) when asked, checks it as `load_video_thumbnail`'s
pictures are checked, and answers it as a `data:` URL: it is never written to disk, and the
window's CSP allows no remote picture, which the web view would keep in its disk cache. The UI
keeps the answers in memory, for the session only.

- `request.videoSourceId`: a `CommunityDance`'s `videoSourceId`. Anything that is not a
  `youtube:` video source id is `invalidRequest`, without any network.
- Result `VideoThumbnail`, as for `load_video_thumbnail`; `null` when the site has none, cannot be
  reached, or sends something that is not such a picture.

## Round events

Sent through the `onEvent` channel of `start_round`, in the order they happen.

| `type` | Fields | When |
|---|---|---|
| `countdownTick` | `secondsLeft` | each new whole second of the countdown (3, 2, 1); never 0 |
| `countdownFinished` | — | the countdown is over: **the UI plays the video from 0** |
| `moveJudged` | `move: Move`, `judgement`, `points`, `scorecard` | a move was judged for one player (`scorecard.player`): at most one `moveJudged` or `moveUnseen` per player, from player 1; none for a player resting in it (see *Parts* in `start_round`) |
| `moveUnseen` | `move: Move`, `scorecard` | the camera saw no pose of one player (`scorecard.player`) in the whole move window: not judged for them, no points, streak kept |
| `moveSkipped` | `move: Move` | a seek jumped over or into a move: not judged, for any player |
| `paused` | — | the round paused, after a `paused` report |
| `resumed` | — | the round resumed, after a `playing` report |
| `finished` | `scorecards: Scorecard[]`, `bestMoments: BestMoment[]` | every move judged or skipped, or the video ended: the results |
| `stopped` | `scorecards: Scorecard[]` | `stop_round` was called |
| `livePoses` | `timestampSecs: number \| null`, `latencySecs: number`, `people: Person[]` | each estimated camera frame |
| `cameraStalled` | — | no camera frame for the stall timeout (1 s); it may recover |
| `cameraRecovered` | — | frames arrive again after a stall |
| `cameraFailed` | `error: { code, message }` | the camera or the pose estimator failed for good |

- `judgement`: `"perfect"`, `"good"`, `"ok"` or `"miss"`. `points`: what it added (100, 70, 40, 0).
- `Scorecard`: `{ player, score, streak, bestStreak, judgedMoves, unseenMoves }`. `player` is the
  player's index in the round, from 0 (player 1) to `players - 1`. `judgedMoves` counts the moves
  the player was judged on, `unseenMoves` those the camera did not see them in at all; a player
  with no judged move and some unseen ones never played (an absent player). The lists of
  `finished` and `stopped` hold one scorecard per player, in player order.
- **Unseen moves.** The move window runs from the start of the move to the end of the
  lag-tolerance window of its end (1.5 s with the default settings). A player with no pose at
  all in it gets `moveUnseen` instead of a MISS: an empty player slot, a player who walked away
  or a failed camera never scores misses. One pose in the window is enough to be judged, so a
  short detector miss changes nothing.
- `Move`: `{ index, startSecs, endSecs }`, as in `RoundStarted.moves`.
- `BestMoment` (in `finished` only): `{ player, move, judgement, mirroring, referencePoses, playerPoses }`,
  the **best moment** of each player who has one, in player order, for the replay on the results (see
  *Best moment* and *Replay* in `domain.md`, ADR 0020): the judged move with the highest move similarity (the
  earliest of equals). A player with no judged move (an absent player) has none, so the list may be empty.
  `referencePoses` are the poses of the player's own dancer in the move, in normalized image coordinates of
  the video; `playerPoses` are the player's poses in the move window, in normalized image coordinates of the
  camera frame, **not mirrored**. Both are `{ timestampSecs, keypoints }[]`, in time order, never empty, at
  most 90 each, with 17 keypoints as in `Person`. `mirroring` is the reference mirroring the player was
  compared with: the UI shows the player like a mirror when it is `"mirrored"`, as the camera saw them when it
  is `"asIs"`. Only poses: the UI keeps them in memory for the results screen alone, never stores, logs or
  sends them, and forgets them with it. The engine keeps no copy once `finished` is sent, and `stopped`
  carries none.
- `Person`: `{ player, keypoints }`. `player` is the index of the player the person was assigned
  to (the person standing in that player's zone, or wearing their bib), or `null` for anyone else in
  view: at most one person per player. The UI colours each player's skeleton with their colour, or
  their bib colour. `keypoints` always holds **17** `{ x, y, confidence }` in
  COCO order (`LANDMARKS` in `contract.ts`). Coordinates are normalized image coordinates of the
  camera frame: both axes divided by the frame height, origin top-left, y down, so x runs from 0
  to `camera.width / camera.height`. They are **not mirrored**: the UI mirrors them to draw the
  players like a mirror. Keypoints with a low confidence are best not drawn.
- `timestampSecs` is the video time when the frame was captured, or `null` outside a playback
  span (countdown, pause, just after a seek). Such poses are drawn, never scored.
- `latencySecs` is the frame's capture-to-pose latency: how long after its capture its poses
  reached the round, in seconds, never negative. For developers: the UI shows it in an overlay
  toggled with F3.
- **When moves are judged.** A move is judged once the playback (the `timeUpdate` reports) and
  the frames out of the live pose pipeline have both passed the end of its lag-tolerance window,
  so that the poses still in the pipeline count, or once the playback has passed it by 1 s when
  no frame comes. So `moveJudged` may follow a `livePoses` rather than a report, may come while
  the round is paused (from poses captured before the pause), and `finished` may come up to 1 s
  after the `ended` report. See ADR 0007.
- `cameraFailed.error.code` is `cameraFailed`, `poseModelUnavailable` or `poseEstimationFailed`.
  No `livePoses` follow it. The round is not stopped: the UI tells the teacher, who stops it.

### Ordering guarantees

1. `countdownTick`s come first, then `countdownFinished`, before any `moveJudged`, `moveUnseen`, `moveSkipped`,
   `paused` or `resumed`. With a countdown of 0, `countdownFinished` is the first round event.
2. `livePoses` start as soon as the camera delivers poses, during the countdown, and interleave
   with the other events. They are best effort: frames may be dropped, never queued.
3. `moveJudged`, `moveUnseen` and `moveSkipped` come in increasing `move.index` order. A move is
   skipped at most once, or has at most one `moveJudged` or `moveUnseen` per player: those of one
   move come together, in player order. A player resting in a move, their dancer not dancing in it,
   gets nothing for it; a move without any reference pose of a player's dancer is judged for
   nobody following that dancer, and sends nothing for them.
4. Exactly one of `finished` and `stopped` ends every round that started, and **nothing follows
   it** on the channel, not even `livePoses`.
5. The `moveJudged`, `moveUnseen` or `moveSkipped` of every move comes before `finished`.

## Errors

| Code | Meaning |
|---|---|
| `notImplemented` | the engine side of the command is not written yet |
| `invalidRequest` | malformed arguments: missing field, wrong type, unknown field, bad number |
| `invalidUrl` | not an http or https address |
| `invalidTrim` | the trim's end is not after its start, a bound is negative, or it lies beyond the video |
| `invalidSettings` | a round setting is out of range |
| `busy` | another preparation or round is in progress |
| `cancelled` | the preparation was cancelled |
| `videoUnsupported` | the address does not point to a supported video |
| `videoUnavailable` | the video is private, removed, blocked or age-restricted |
| `network` | the network failed during the download of the video, while checking for or downloading an update of the app, or while connecting to the colleagues' server |
| `downloadRefused` | the video site refused the download for now (HTTP 403 or 429, bot check): try again later |
| `toolMissing` | yt-dlp or ffmpeg is not installed |
| `downloadFailed` | the download failed for another reason |
| `videoUnreadable` | the downloaded video cannot be read |
| `poseModelUnavailable` | the pose models cannot be found, downloaded or loaded |
| `poseEstimationFailed` | pose estimation failed while running |
| `noDancerFound` | nobody was found dancing in the video |
| `extractionFailed` | choreography extraction failed for another reason |
| `noChoreography` | no choreography is prepared, or (`reanalyse_choreography`) the library has no entry for the video |
| `storeUnavailable` | the choreography store cannot be changed (a stored file cannot be deleted), or the colleagues' server access cannot be saved or deleted |
| `noDanceSegment` | nothing is danced: set a dance trim |
| `cameraNotFound` | no camera, or none at that index |
| `cameraUnavailable` | the camera cannot be opened, e.g. another app uses it |
| `cameraFailed` | the camera failed or was disconnected |
| `internal` | a bug or an unexpected failure |
| `updateFailed` | no update of the app could be found, downloaded, verified or installed, for another reason than the network: the installed version stays |
| `invalidInvitation` | the pasted text is not a server invitation, or its access key is mistyped (the check symbol does not match) |
| `accessKeyRefused` | the colleagues' server does not know the access key, or it was revoked |
| `serverIncompatible` | the invitation's address does not answer as a colleagues' server of this protocol |

The Rust side maps the domain errors to these codes (`From` implementations in
`src-tauri/src/ipc/error.rs`).

## The local video

The `<video>` element plays the local copy through Tauri's asset protocol
(`http://asset.localhost/…` on Windows), which only serves files under `$APPCACHE/videos/`, the
engine's playback cache. The engine must therefore download into `<app cache dir>/videos` and keep
nothing else there but the cache's own files (the published thumbnail and the small record of each
cached video); the pose models and the choreography store live elsewhere. The asset protocol
serves byte ranges, so seeking works without loading the whole file. The CSP allows media from the
asset protocol only.

## Changing the contract

1. Change the Rust DTOs, their conversions and tests, and the handlers' signatures.
2. Run `cargo test -p desktop` with `BALLACONME_UPDATE_IPC_FIXTURES=1` to regenerate the fixtures,
   adding samples for new variants (the tests fail until every variant has one).
3. Change `contract.ts` until `npm run typecheck` passes, then the client and the fake engine.
4. Update this document. A new command also needs `COMMAND_NAMES` (Rust and TypeScript), the
   `generate_handler!` list in `lib.rs` and an `allow-…` permission in `capabilities/default.json`;
   the tests check that the three agree.
