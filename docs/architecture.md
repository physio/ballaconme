# Architecture

See [ADR 0001](adr/0001-language-and-stack.md) for the stack, [ADR 0002](adr/0002-pose-estimation-pipeline.md)
for the pose estimation pipeline, [ADR 0003](adr/0003-desktop-shell-and-ipc.md) for the desktop shell,
[ADR 0004](adr/0004-track-everyone-select-later.md) for the choice of the reference dancer,
[ADR 0005](adr/0005-reference-mirroring-per-choreography.md) for the reference mirroring,
[ADR 0006](adr/0006-players-by-bib-colour.md) for telling players apart by bib colour,
[ADR 0007](adr/0007-judge-after-the-pose-watermark.md) for when a move is judged,
[ADR 0008](adr/0008-choreography-library.md) for the choreography library,
[ADR 0011](adr/0011-library-pictures.md) for the pictures of the library entries,
[ADR 0024](adr/0024-library-grid.md) for the library grid on the home screen,
[ADR 0026](adr/0026-gamepad-and-remote-input.md) for gamepads and presentation remotes,
[ADR 0012](adr/0012-brief-candidates.md) for hiding the candidates seen only briefly,
[ADR 0014](adr/0014-identity-when-dancers-come-close.md) for keeping each dancer's track when dancers come close,
[ADR 0015](adr/0015-teacher-joins-candidates.md) for letting the teacher join candidates that are the same person,
[ADR 0016](adr/0016-identity-swaps-and-reanalysis.md) for holding, repairing and re-analysing identity swaps,
[ADR 0027](adr/0027-full-screen-and-pointer.md) for full screen, Escape and the idle pointer,
[ADR 0028](adr/0028-playback-cache.md) for the playback cache of downloaded videos,
[ADR 0029](adr/0029-windows-installer.md) for the Windows installer and the yt-dlp updates
([install.md](install.md), [releasing.md](releasing.md)),
[ADR 0031](adr/0031-in-app-updates.md) for the app's own updates,
[ADR 0033](adr/0033-shared-analysis-server.md) for sharing analyses on the colleagues' server,
[ipc.md](ipc.md) for the IPC contract and [domain.md](domain.md) for the domain model.

## Overview

```
┌────────────────────────────── Rust engine ──────────────────────────────┐
│                                                                          │
│  URL ──► yt-dlp ──► local video (playback cache, 7 days, 5 GB)           │
│                          │                                               │
│                          ▼  ffmpeg (raw frames)                          │
│   PoseEstimator (YOLOX + RTMPose) ──► tracking ──► stitching ──► Cast    │
│        (candidates, ranked; the teacher picks the reference dancer)     │
│                     │ persisted as JSON     ▼                            │
│                     └──────────► Choreography (+ dance segments)         │
│                                              ▼                           │
│  Camera ──► PoseEstimator (YOLOX + RTMPose) ──► player slots ──► scoring │
│                                                          │               │
└──────────────────────────────────────────────────────────┼───────────────┘
                                                           │ IPC: commands ▲, channel events ▼
                                                           ▼
┌──────────────────────── UI (TypeScript, WebView2) ───────────────────────┐
│ <video> full screen + overlays: judgements, scores, streaks,             │
│ player skeletons (no camera image), progress, results screen             │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Time sync:** the UI owns playback. It reports `currentTime` to the engine, which turns the capture instant
  of each camera frame into a video timestamp with the playback clock (see below), and compares the live poses
  with the choreography around that time, within the lag tolerance.
- **Privacy:** camera frames never leave the engine's memory. The UI shows only skeletons drawn from keypoints.

## Workspace layout

```
crates/
  core/              pure crates: domain and application layers
    clippy.toml      purity rules: no I/O, no processes, no clock, no stdout
    body/            shared kernel
    choreography/    domain + application services (ports as traits)
    scoring/         domain
    session/         application layer (round lifecycle, ports)
  adapters/          infrastructure
    media/           yt-dlp, ffmpeg, camera, ONNX Runtime pose estimator
    storage/         choreography store (versioned JSON files), shared analysis document (gzip JSON)
    sharing/         the colleagues' server's client (ureq, native TLS), server access, sharing queue
apps/
  desktop/           TypeScript UI (Vite, plain DOM and Canvas), Vitest tests
    src/ipc/         IPC contract types, typed client, fake engine, generated fixtures
    src-tauri/       Rust crate `desktop`: the Tauri app and composition root
      src/ipc/       IPC DTOs, conversions from the domain, event sink port
      capabilities/  what the window may call
  server/            Rust crate `server`, binary `ballaconme-server`: the colleagues' server (axum,
                     SQLite index, gzip files, admin command; ADR 0033)
docs/
```

Dependencies point inwards: `apps/desktop` → `adapters`, `core`; `apps/server` → `storage`, `choreography` (and `sharing` for its end-to-end tests only); `adapters` → `core`; inside `core`, `session` → `scoring`, `choreography`; `scoring` → `choreography`, `body`.
Internal dependencies are declared only once they are used.

The purity of `crates/core` is enforced by Clippy (`crates/core/clippy.toml`). Using file, network, process
or clock APIs there fails CI. Time is always passed in, never read.

## Desktop shell

`apps/desktop/src-tauri` is the composition root: it builds the adapters, runs the application
services and turns their results and errors into the DTOs of the [IPC contract](ipc.md). Nothing in
it is domain logic. The UI owns playback and the screens; the engine owns everything else.

- **Commands and channels.** The UI calls Tauri commands; the long ones (`prepare_choreography`,
  `start_round`) stream their events through a Tauri channel passed with the call, so the events of
  a round arrive in order and none is lost before the UI listens. The engine sends events through
  the `EventSink` port, implemented by Tauri's `Channel` and by a recorder in tests.
- **Drift.** The Rust DTOs are the source of truth. A Rust test writes a sample of every command,
  event and error to `src/ipc/contract.fixtures.ts`, and the TypeScript type check verifies them
  against the hand-written types of `contract.ts` (see ADR 0003).
- **The local video** is played by `<video>` through Tauri's asset protocol, which serves only the
  playback cache folder (`$APPCACHE/videos`). The pose models and the choreography store must live
  elsewhere.
- **Lock-down.** The window may call the commands of the contract, switch full screen, close
  itself and read the app version, nothing else; the CSP allows no remote content.
- **App version.** The game menu shows it at its foot ("Versione 0.1.0"), for bug reports. It is
  Tauri's (`getVersion`, the `core:app:allow-version` permission), read once by `app-version.ts`
  and given to the game menu as `GameMenuActions.version`, as full screen and quitting are: it is
  the window's business, not an engine command. The demo (`?demo`) shows a fixed `0.1.0-demo`.
- **Full screen.** The window is created full screen and fills the monitor it is on, the
  projector (ADR 0027). F11 and the game menu's "Schermo intero" row switch it; the teacher's
  choice is remembered on this computer (`fullscreen.ts`, local storage). Escape never leaves it.
- **Idle pointer.** `pointer-idle.ts` hides the mouse pointer (`cursor: none` under the root's
  `pointer-idle` class) after 2.5 s without movement and as each round starts, never while a
  button is held or the teacher types; movement shows it again.
- **Keys.** Every key press goes to `AppView.handleKey`: during a round Space and Escape act on the
  pause (ADR 0019); everywhere else, and in the pause menu, the game's navigation model applies
  (ADR 0021): one selection, moved by the arrows (spatial navigation over the elements' bounding
  boxes, `view/navigation.ts`) and by the mouse, confirmed with Enter or Space; Escape and
  Backspace go back. The home screen has nothing to go back to: there back opens the game menu
  (full screen, free up space, quit the game, and the app version). Only F11 reaches full screen.
- **Gamepads and presentation remotes** (ADR 0026). `input/gamepad-input.ts` reads the pads
  through the Gamepad API on animation frames, only while one is connected (`gamepadconnected`
  starts the frames, the last pad gone stops them; without the API it does nothing), and
  `input/gamepad-mapping.ts` turns their buttons, D-pad and left stick into commands as pure
  functions (dead zone, held-direction repeat, several pads). `AppView.runGamepad` runs them: the
  navigator's `run(command)` in the menus, the pause and "Fine!" during a round. A presentation
  remote is a keyboard: `view/keys.ts` gives its PageDown, PageUp, F5, B and "." their meaning.
  `AppView.inputDevice` (and `data-input` on the root) says whether the keyboard or a gamepad was
  used last, for the button prompts. Nothing a pad does reaches the engine or the scoring.
- **Prompt bar.** `view/prompt-bar.ts` draws, under every screen, the keys that work there (ADR
  0025). The prompts are a pure function of the place and the selection (`view/prompts.ts`); the
  screens declare their place with `data-prompts` (and their pages, values and options with
  `data-prompt-pages`, `data-prompt-adjust` and `data-prompt-options`) next to their key
  handlers, and the round screen's place comes from the flow. `AppView` refreshes the bar after
  every key, focus change and render, and runs a clicked prompt's command through the navigator,
  or the flow's pause keys during a round. The keys are drawn by the glyph set of
  `AppView.inputDevice`: the keyboard's keys, or a gamepad's buttons by position (ADR 0026).
- **Type scale.** `styles.css` letters and lays out every screen in stage units (`--su`, 1 % of the
  height of the largest 16:9 stage the window holds) with a few text-size tokens, none under
  `--text-min` (3 units); `styles.test.ts` checks every `font-size` of `styles.css`,
  `results.css` and `replay.css` against it (ADR 0025). The screens sit above a band kept for the
  prompt bar (`--prompt-bar-height`), but the round's, which the bar overlays in a corner.
- **Home screen.** `view/home-view.ts` lays out the address field and the **library grid**
  (`view/library-view.ts`): pages of tiles moved through with the arrows and PageUp/PageDown (the
  page arithmetic is `view/library-grid.ts`, hooked into the navigator by `onMove`), and an
  options menu per tile opened with O or the context-menu key (`onOptions`); it never scrolls
  (ADR 0024). The library's state stays in `flow/library.ts`.
- **Loading screen.** The flow's `preparing` screen carries what is loaded (a new video, a
  library dance, a re-analysis), the video's picture and title, and the **loading**:
  `flow/loading.ts` folds the progress events into the loading phase and one bar for the whole
  preparation, as pure functions. `view/setup-views.ts` draws it as a game's loading screen that
  never scrolls, with the loading dancer (`view/loading-dancer.ts`) and the time left, estimated by
  the pure `flow/time-left.ts` from the progress and the view's clock, told again every second.
  When it gives way to the lobby, the lobby rises in (`.screen.arrive`, ADR 0030).
- **Ready screen.** The flow's `ready` screen is drawn by `view/ready-view.ts` as a **lobby**
  (player cards, `view/player-card.ts`) and a tabbed **settings screen** (`view/settings-tabs.ts`),
  with values chosen by cyclers and time steppers (`view/cycler.ts`, `view/time-stepper.ts`) and a
  description band (`view/description-band.ts`); neither scrolls (ADR 0022). The view keeps what
  the teacher chooses until the round starts; the flow and the engine are unchanged.
- **End of a round and results.** On `finished` the flow keeps the round screen for the **round
  finish** ("Fine!" over the last frame, `finish` on the round screen, a 1.5 s flow timer), then
  shows the results. `results/results-view.ts` plays the **results sequence** (scores counting up,
  places, the results menu) on one stage that never scrolls, its timings pure functions in
  `results/results-sequence.ts`, its styles in `results/results.css`; the replay
  (`replay/`, ADR 0020) is made when the menu shows and forgotten with the screen (ADR 0023).

- **The app's own updates** (ADR 0031). `src-tauri/src/updates.rs` drives the Tauri updater
  plugin for the `check_for_update`, `install_update` and `cancel_update` commands, beside the
  engine (`AppUpdates`, managed by Tauri): the manifest on GitHub Releases, the version
  comparison (`is_newer`, semantic versioning precedence), the download with its progress and
  cancellation, the signature check and the passive per-user installer. In the UI,
  `update/update-flow.ts` holds what the updates are doing behind the `Updater` port (the Tauri
  commands, `ipc/tauri-updater.ts`; the demo's `demo/demo-updater.ts`; fakes in tests): the
  check once per start, the check by hand, the skipped version in local storage, and the
  rule that offers and installations happen on the home screen only, which `AppView` tells it
  (`setAtHome`). `view/update-view.ts` draws the update offer, the update progress and a
  failure over the home screen; the game menu has **Cerca aggiornamenti**.

### The engine behind the commands

```
 commands.rs (thin Tauri glue) ──► Engine<P: EnginePorts> ──► SystemPorts (yt-dlp, ffmpeg, JSON store,
     │ async commands run on            │ state machine          ONNX pose estimator, webcam)
     │ Tauri's blocking pool            │                        FakePorts in tests
     ▼                                  ▼
 report_playback (main thread) ──► RoundSession ◄── round runner thread ◄── LivePosePipeline (2 threads)
                                   (round + playback clock + channel)   countdown timer, live events
```

- **State.** Tauri manages one `Engine` (`src-tauri/src/engine`). It is idle, preparing (with its
  `Cancellation`), setting up a round, or running one, and it keeps at most one prepared
  choreography: the local video, the cast, the choreography of its reference dancer and the
  detected dance segments. `select_reference_dancer` changes the reference dancer of the cast,
  derives the choreography and its dance segments again (no extraction, a few milliseconds) and
  saves the cast, outside the lock. `select_reference_mirroring` sets the reference mirroring of
  the cast and saves it the same way; `start_round` takes the round's reference mirroring from
  the cast, so the UI never sends it with a round. `start_round` with a dancer line-up builds each
  player's part from the cast (the dancer's choreography and dance segments, derived once per dancer)
  and, once the round has started, keeps the line-up with the cast, dates the cast as last danced
  (the wall clock through the `now` port, in whole seconds) and saves it, outside the lock, when
  either changed; a store failure goes into `RoundStarted.storeProblems` and never stops the round.
  Each command
  takes the engine's lock only to check and change that state, never while working, so a
  preparation or the setup of a round never blocks `report_playback` or `cancel_preparation`.
- **Ports.** The engine reaches the outside world only through the `EnginePorts` trait: video
  download, choreography store, frame decoder, pose estimators, camera list and camera. The flow
  itself (choreography extraction, dance segment detection, the round, the live pose pipeline)
  is the real code; the tests run it with fake ports and real threads.
- **Threads.** The long commands (`prepare_choreography`, `select_reference_dancer`,
  `select_reference_mirroring`, `discard_choreography`, `list_cameras`, `start_round`,
  `stop_round`) run on Tauri's blocking thread pool; a preparation
  runs on its command's thread. A round runs on its own **round runner** thread, next to the two
  threads of the live pose pipeline: it times the countdown (waking at least every 10 ms) and
  feeds the pipeline's events to the **round session**. The round session holds the `Round`, the
  `SharedPlaybackClock` and the channel, behind a mutex shared with `report_playback`, so that
  round events leave in the order they happen and nothing follows `finished` or `stopped`.
- **The round session** assigns the people of each live poses to the players by zone or by bib
  colour (player assignment, through `PlayerIdentification`, laid out on the camera's frame aspect),
  feeds each player's pose to the round when it has a timestamp, then moves the round's pose
  watermark to the frame (which may judge moves, see *Round lifecycle*), and sends the keypoints of
  everyone in view as `livePoses`, each person marked with their player, with the frame's
  capture-to-pose latency, at most 25 times per second of capture time (every frame is still
  scored). When the video ends, it waits for the poses captured before the end (see *Judging
  delay* below). It turns a camera stall into `cameraStalled` and the next poses into
  `cameraRecovered`, and the pipeline's failure into `cameraFailed`. Playback reports drive the
  playback clock and the round as the table of `docs/ipc.md` says; reports that do not fit the
  round phase are ignored, so nothing is judged before the first `playing` report. When the UI
  no longer listens (its window closed or reloaded), the round stops.
- **Ending.** A round that finishes, or whose UI is gone, ends its runner thread, which stops the
  pipeline and releases the camera. `stop_round` waits for that before it resolves; it also waits
  for a round being set up, then stops it. At exit the engine cancels the preparation (waiting up
  to 2 s for it to end), stops the round and deletes the videos.

### Measured end to end

On the development laptop (i7-1185G7, CPU only, release build), with the real tools, models and
webcam (`src-tauri/tests/real_engine.rs`, run by hand):

- preparing a 65 s video of a group of 7 dancers: download 3.9 s, then 653 frames extracted at
  10 fps with YOLOX-tiny + RTMPose-s in about 60 s, one dance segment; preparing it again took
  4.3 s, the download only, the choreography coming from the store;
- starting a round (live pose models loaded, webcam opened at 1280×720, 30 fps): 0.38 s;
- from a frame's capture to its pose reaching the round and its `livePoses` leaving the engine:
  21 ms on average, 30 ms at worst, with one person in view.

### Judging delay

See [ADR 0007](adr/0007-judge-after-the-pose-watermark.md). A pose reaches the round its
capture-to-pose latency after its capture, so a move is not judged as soon as the playback
passes the end of its lag-tolerance window: it waits until the pose watermark (the timestamp of
the latest frame out of the pipeline, with or without people) passes it too, so that the poses
captured inside the window still in the pipeline count. Without frames (a stalled or failed
camera) it waits at most `Round::MAX_JUDGING_DELAY` (1 s) of playback. When the `<video>`
ends, the round session ends the playback span of the clock, keeps taking the poses captured
before the end, and ends the round's playback once a frame captured after the end comes out,
after 1 s (the round runner ticks it every 10 ms), or at once when the camera is not filming.

### Development builds

`npm run tauri dev` builds the dev profile. Unoptimized, the per-frame Rust code (NV12 to RGB of
a 1280×720 frame, letterboxing, the bilinear crop warp, SimCC decoding, ONNX Runtime bindings)
made the skeletons lag far behind the players. The workspace `Cargo.toml` therefore optimizes
every dependency and the `media` and `body` crates in the dev profile (`opt-level = 3`), while
the other workspace crates, the desktop app above all, stay unoptimized for quick incremental
rebuilds and easy debugging. Measured with `tests/live_webcam.rs` on the development laptop, the
same room and webcam (20 fps): before, 11.7 fps estimated, 130 ms from capture to poses on
average, 171 ms at worst; after, 20 fps (every frame), 53 ms on average, 72 ms at worst; a
release build, 46–53 ms on average. A clean build of the dependencies takes longer once (they
are cached afterwards). Press **F3** on the round screen to show the capture-to-pose latency
(latest, mean and worst of about the last 2 s) in a corner of the skeleton panel.

### Folders

On Windows, Tauri's app cache and app local data folders are the same folder
(`%LOCALAPPDATA%\io.github.physio.ballaconme`), so each kind of file has its own subfolder:

| Folder | What | Lifetime |
|---|---|---|
| `<app cache>/videos` | the playback cache: downloads in progress (`download-*`) and cached videos (`video-*`: the video, its published thumbnail and its record); the only folder the asset protocol serves | partial downloads deleted at start; cached videos kept 7 days after they were last prepared or danced, 5 GB at most, cleaned up at start, after each preparation, discard and stopped round, and at exit; emptied by the game menu's "Libera spazio" |
| `<app local data>/models` | the model store (YOLOX-nano, YOLOX-tiny, RTMPose-s), used when the installation does not ship a model | downloaded on first use, kept |
| `<app local data>/tools` | copies of yt-dlp updated after the installation, one `<version>` folder each | the newest is kept |
| `<app local data>/choreographies` | the choreography store: one cast per video (JSON, pose data only), with the teacher's choice of reference dancer | kept |

### External tools

The Windows installer ships yt-dlp, ffmpeg (LGPL build) and ffprobe in `tools\` next to the
app's executable, and the pose models in `models\`, which the model store reads first
(ADR 0029). Before each preparation the engine looks for the tools
(`src-tauri/src/tools.rs`), in order: in that `tools` folder, next to the executable, on the `PATH`, in winget's `Links` folder, inside winget's package folders (a few levels
deep, for the packages known to ship them), in Scoop's shims and in Chocolatey's `bin`. ffprobe
is taken next to ffmpeg first. A tool that is not found is run by its bare name, which fails with
`toolMissing`; installing it then needs no restart. yt-dlp is told where ffmpeg is, to merge
picture and sound. A newer copy of yt-dlp in `<app local data>/tools` is run instead of the
shipped one. When a download fails with an unexplained error or a refusal, the first time in a
run, `media::YtDlpUpdater` lets a copy of yt-dlp update itself into that folder and tries the
download once more with it; offline, the first error stands.

## Choreography extraction and storage

- `ChoreographyExtractor` (application service in `choreography`) probes the reference video, decodes it at the
  sampling rate (10 fps by default), runs the pose estimator on each frame and keeps an **observed frame**: the
  poses, and, through the `AppearanceSampler` port (`media::FrameAppearance`), the frame histogram and each
  person's clothing sample, a few numbers read while the frame is in memory, never a pixel. Once decoding ends,
  **cast assembly** (`CastAssembly`, pure) follows **everyone**: cut detection, person tracking, track
  stitching, clothing signatures, re-linking and candidate ranking. It reports extraction progress and stops at
  the first failure or when cancelled. The result is the
  **cast**: the timeline of sampled frames, the ranked candidates (person tracks) and the reference dancer. The
  choreography is derived from the cast: the reference dancer's pose at each sampled frame, a gap elsewhere.
  See [ADR 0004](adr/0004-track-everyone-select-later.md).
- **Person tracking** (`PersonTracker`, pure) first suppresses duplicate poses (`DuplicatePoses`: the same
  person found twice in a frame, keeping the pose with more reliable keypoints; a weak duplicate, a weaker copy
  inside the person's body box, counts too) and drops merged poses (`MergedPoses`: one unsure pose spread over
  two people close together). Ambiguous poses, lying between two tracks seen apart just before and worse than
  both, go to neither: the two tracks are held, coasting on their motion, for up to the hold limit (`HoldLimit`,
  1.5 s). It then links each person to their pose in the next frame: optimal assignment (Hungarian algorithm:
  as many matches as possible, then the smallest total distance) on the mean distance between the keypoints
  both poses show, as they are or with left and right swapped (a dancer who spins), in body sizes, against where a
  constant-velocity prediction expects the person (the body-box centre when fewer than 3 keypoints are
  shared). A match must be closer than 0.5 body size plus 1.5 per second since the track was last seen, and
  the two body sizes may differ by at most 3 times. A person at least twice as near to another track is claimed
  by it (`ClaimRatio`) and never goes to this one, even as the only person left. A track survives 2 s without a
  match (track memory), so a
  dancer hidden for a moment, or crossing another one, keeps their track id; after that, or after a camera cut,
  the person gets a new track.
- **Swap repair** (`SwapRepair`, pure, run by track stitching first) undoes identity swaps: two tracks that,
  across a stretch of at most the swap window (`SwapLimits`, 1.5 s) holding a pose spread over both people,
  each continue with the other's person, plausibly within the stitching limits and at least the swap evidence
  ratio (3) times better swapped than as tracked, exchange their poses from the frame that fits best. Without
  such clear evidence (dancers who really cross, a long stretch) nothing changes. See
  [ADR 0016](adr/0016-identity-swaps-and-reanalysis.md).
- **Track stitching** (`TrackStitching`, pure) then joins the tracks of one person that tracking split: two
  tracks seen together only as duplicate poses, whose every hand-over (one track's pose followed by the other's)
  lies within the stitching limits (`StitchingLimits`: at most 3 s apart, a pose distance of at most 0.3 body
  sizes plus 0.5 per second of the gap, body sizes at most 2 times apart). Pairs are joined nearest first until
  none is left; the joined track keeps the smaller track id. Two people seen at the same time anywhere else are
  never joined. A short, weak end of a track across a track jump (a ghost part, at most 1 s) that keeps it from
  being joined is split off first as a track of its own. See [ADR 0009](adr/0009-track-stitching.md) and
  [ADR 0014](adr/0014-identity-when-dancers-come-close.md).
- **Cut detection** (`CutDetection`, pure) finds the camera cuts from the picture changes of consecutive frame
  histograms (`CutLimits`: a hard cut changes the picture by at least 0.3 and lasts; a soft transition is a
  run of changes of at least 0.12 each, at most 2 s long, and gives a cut at each end). Person tracking ends
  every track at a cut, and track stitching never joins across one, also on load.
- **Re-linking** (`TrackRelinking`, pure) then joins the tracks of one person that cuts split, by their
  clothing signatures (median torso and legs colour, `ClothingSignature`): groups that share no shot, at a
  signature distance of at most 0.1, with no other group on screen with one of them within 0.05 more of the
  other (`RelinkLimits`). People dressed alike stay apart. The joins it makes are automatic candidate joins:
  the teacher sees and can separate them, after which their parts are kept apart. See
  [ADR 0018](adr/0018-camera-cuts.md).
- **Candidate ranking** (`CandidateRanking`, pure) keeps the tracks on screen at least 2 s with a median body
  size of at least 0.08 (keeping the best one when none qualifies), scores each by screen time × median body
  size × activity, where activity grows with the pose variety (how much the keypoints move around the body
  centre, in body sizes, insensitive to walking and zoom), and keeps the best 6. A poster or a still audience
  has almost no pose variety and ranks low. The best candidate is the proposed one and the reference dancer
  until the teacher picks another.
- **Brief candidates** (`BriefCandidates`, pure) are those on screen for less than the screen time threshold
  of their video (`ScreenTimeThreshold`: 10 % of the dance time, at least 5 s, at most the dance time; the
  dance time is the length of the proposed candidate's dance segments, or the video duration without any).
  The proposed candidate and the reference dancer are never brief. Brief candidates stay in the cast: the
  ready screen hides them behind a "show everyone" toggle and the library does not count them. See
  [ADR 0012](adr/0012-brief-candidates.md).
- **Candidate joins** (`CandidateJoin`, `CandidateJoining`, pure) are the teacher's answer to what track
  stitching cannot join, such as a dancer split by a camera cut: the candidates joined become the parts of one
  joined candidate, with the smallest track id, all their poses (the better pose where two parts overlap, by
  the duplicate-pose rule) and their screen time added up. The candidates are ranked again, none dropped. The
  cast keeps each join with its parts as they were, so separating is exact. A stored cast is stitched on its
  separated tracks, then the joins are made again. See [ADR 0015](adr/0015-teacher-joins-candidates.md).
- 10 fps gives 5 to 10 pose samples per move (0.5–1 s) and a 100 ms grid, finer than the lag tolerance, while a
  3-minute video costs about 1 800 pose estimations (roughly 1–2 minutes on a CPU-only laptop, see ADR 0002)
  instead of three times as many at the native frame rate.
- `obtain_cast` (use case) returns the stored cast of a video source id when there is one with the same sampling
  rate, and otherwise extracts and stores it. Store failures never prevent playing: they are reported next to the
  cast. The teacher's choices of reference dancer and reference mirroring are part of the cast, so the store key
  stays the video source id and the sampling rate: choosing again saves the cast again, and the next preparation
  starts with those choices. A stored cast goes through track stitching again when it is loaded (and when the
  library summarises it), so casts stored before stitching offer each person once, and their identity swaps are
  undone, without a new extraction; a stitched cast is saved again with the reference dancer moved to the
  joined track.
- `reanalyse_cast` (use case) extracts the cast of a library entry again and replaces the stored one only once
  the extraction succeeded, carrying the teacher's choices over (`ChoiceCarryOver`, pure): each stored track
  goes to the fresh candidate whose body boxes overlap its poses (IoU ≥ 0.5) at the most timestamps, when that
  is at least half of them; the reference dancer and the teacher's candidate joins follow (automatic joins are
  made anew, and one that joins tracks the teacher kept apart is separated), the mirroring is kept, and
  what could not be carried over is reported (`CarriedOver`) for the UI to tell the teacher. The fresh
  cast keeps when the video was last danced.
- The `storage` adapter crate writes one JSON file per video source id. It is separate from `media`, which wraps
  external tools and devices, because it only needs the file system and serde, and keeps serde out of the core
  crates: the JSON shape lives in DTOs in the adapter. The file carries a `format_version` (2: the cast, with
  every candidate's poses as indices into a shared timeline). The `reference_mirroring` field (`"mirrored"` or
  `"as_is"`) came later without a new version: it is optional, a file without it gets the default reference
  mirroring and keeps its poses, and older builds ignore it. An unknown value makes the file corrupted, so a
  future third choice needs a new version. The `video_title` (the title yt-dlp reported) and
  `extracted_at` (unix seconds) fields came the same way, for the choreography library: a file
  without them reads with none, and a blank title reads as none. So did `joins` (the teacher's candidate
  joins, each with its parts' tracks), written only when there is one; the joined candidate is also among
  the candidates. And so did `dancer_lineup` (the track id each player followed in the last round started,
  [ADR 0017](adr/0017-reference-dancer-per-player.md)), written only when there is one; a line-up with
  somebody who is no candidate makes the file corrupted. So did `camera_cuts` (timeline indices), `clothing`
  (each track's clothing signature, a few numbers), `kept_apart` (pairs of track ids) and `automatic` on a
  join ([ADR 0018](adr/0018-camera-cuts.md)), each written only when there is one: a file without them has
  no cuts, no signatures and no automatic joins, and loads as before. So did `last_danced_at` (unix
  seconds, when the last round started, for the library order), written once the video is danced: a
  file without it is a video never danced, and a value after the year 9999 makes the file corrupted.
  A file of an older version is treated as missing,
  so the video is extracted again and the file replaced; a file of a newer version, or that breaks the cast's
  invariants, is rejected with a clear error and also replaced. Cast files hold pose data only.
- **Shared analyses** ([ADR 0033](adr/0033-shared-analysis-server.md)). The domain part lives in
  `choreography`: `AnalysisProfile` (cast format, `ANALYSIS_REVISION`, sampling rate, the
  `ModelIdentity` of the pose model and person detector, passed in by the app since the domain
  reads no file), its canonical text and `ProfileId`, and `AnalysisKey`, the SHA-256 of the text
  with the line `source=<video source id>` (only `youtube:` ids have one). Hashing uses the pure
  `hmac-sha256` crate, which does no I/O. `SharedAnalysis::of_extraction` is the only way to make
  a shared analysis: it refuses another address than a YouTube video, any choice of the teacher
  (a reference dancer other than the proposed one, a reference mirroring other than the default,
  a teacher's join, tracks kept apart, a line-up, a last-danced date), a cast without a title,
  another sampling rate than the profile's, a video over 2 hours or more than 6 candidates; it
  keeps the title apart and drops the extraction time. `SharedAnalysis::fit` accepts it for a local
  copy of the same video and profile whose duration is within 1 s. The `SharedAnalyses` port
  (`find`, `share`, `browse`) reaches the server; `obtain_cast` asks it between the store and the
  extraction when given a `ColleaguesLookup` (the app gives one when the computer is connected to
  a colleagues' server that did not fail in the last 10 minutes and the video is on YouTube), and its failures only land
  in `ObtainedCast::colleagues_problems`; `ObtainedCast::origin` says `Store`, `Colleagues` or
  `Extracted`, and `ObtainedCast::extraction` is the cast as extracted (for a re-analysis, before
  the teacher's choices were carried over), what `share_analysis` offers. `reanalyse_cast` never
  asks the server. `community_library` asks for one `CommunityPage` (`CommunityQuery`: page from
  1, 1 to 48 entries, a search of 2 to 100 characters folded by `fold_for_search`) and marks the
  entries already in the choreography library. The `storage` crate writes and reads the shared
  analysis document (`encode_analysis`, `decode_analysis`): JSON in gzip (`flate2`, pure-Rust back
  end), at most 16 MiB compressed and 64 MiB decompressed (read as a capped stream), the cast
  file without the teacher's fields, `video_title` and `extracted_at`; a document holding any of
  them is refused, the key is recomputed, and the domain's guard runs again.
  `AnalysisDocumentError::code` gives the server's stable problem codes.
- **The colleagues' server's client** is the `sharing` adapter crate (#155,
  [ADR 0033](adr/0033-shared-analysis-server.md)). `ColleaguesClient` implements the
  `SharedAnalyses` port over HTTPS (`ureq` with the system's TLS) with the ADR's protocol: a
  download runs on a worker thread so that a cancelled preparation stops at once, checks its
  `ETag` and size, and is decoded and checked by `storage`; any failure is a problem of the
  lookup, never of the preparation, and starts a 10-minute cool-down during which the server is
  not asked. `ServerInvitation` parses the pasted line and `AccessKey` its key (Crockford's check
  symbol, a redacted `Debug`); `AccessStore` keeps the **server access** in
  `colleagues-server.json` in the app's local data; `SharingQueue` keeps the analyses still to
  upload in `sharing/queue` (20 at most, 14 days). The desktop crate reaches it through its
  `Colleagues` port (`engine/colleagues.rs`): `prepare` passes a `ColleaguesLookup` and announces
  it with `lookingUpSharedAnalysis`, and after an extraction offers the cast as extracted, uploaded
  on its own thread, a failure going to the queue; `reanalyse` offers but never asks.
- **The choreography library** ([ADR 0008](adr/0008-choreography-library.md)) lists the store:
  `ChoreographyStore::list` reads every `.json` file of the folder, leaves out (and reports) the
  damaged ones, the ones of another format version and a file whose name is not its video source
  id's; `choreography_library` turns each cast into a library entry, in the library order: the
  last danced first, then the videos never danced, the most recently extracted first. Its address is derived from the video source id. Picking an entry prepares that address:
  the cast comes from the store, so only the video is downloaded again, and not even that when it
  is in the playback cache (see below). A download the site refuses
  (`VideoSourceError::Refused`, from yt-dlp's HTTP 403/429 and bot-check messages) leaves the store
  untouched. `ChoreographyStore::delete` removes the cast file and its video thumbnail; a missing
  one is not an error.
- **The playback cache** ([ADR 0028](adr/0028-playback-cache.md)) keeps the downloaded videos,
  local and private, so that dancing a video again needs no download. The policy is pure
  (`CacheLimits::clean_up` in `choreography`: 7 days after a video was last used, at most 5 GB
  together, the least recently used evicted first, a video larger than the limit on its own kept
  only while in use, never a video in use, a time after now dated now). `media::PlaybackCache`
  does the file system work: yt-dlp downloads into a `download-*` folder; once finished,
  `PlaybackCache::keep` writes the video's record (`cache-entry.txt`: source id, file names,
  video size, last used, title) and renames the folder to `video-<readable id>-<hash>` in one
  step, so a partial download is never a cached video. `find` checks the record and the video's
  size: a damaged copy is deleted and missed, so the video is downloaded again. The handle it
  returns (`CachedVideo`) marks the video in use until it is dropped (the prepared video, a
  candidate snapshot being cut), and clean-ups and "Libera spazio" leave it alone. The engine
  reaches it through `EnginePorts` (`cached_video`, `fetch_video`, `mark_video_used` when a round
  starts, `cached_videos` for the library's `cachedBytes`, `clean_up_video_cache`,
  `empty_video_cache`, `forget_cached_video` on `delete_choreography`), passing the wall clock in.
- **Library pictures** ([ADR 0011](adr/0011-library-pictures.md)): yt-dlp writes the thumbnail the
  video site publishes (`--write-thumbnail`) into the download folder; right after the download,
  `FfmpegThumbnailMaker` pipes it through ffmpeg as a JPEG fitted into 320×320 pixels,
  `VideoThumbnail` checks it (a complete JPEG, at most 640 px a side and 64 KiB), the
  `videoFetched` progress event shows it on the loading screen (ADR 0030), and after a successful
  preparation `ChoreographyStore::save_thumbnail` keeps it as `<cast file name>.jpg`, replaced in
  one step. A
  thumbnail that cannot be made or kept never fails the preparation. `load_video_thumbnail` reads it
  back, bounded and checked, as a `data:` URL, one entry at a time, so `list_choreographies` stays
  small. Without one, the UI draws the entry's signature pose (`signature_pose`, chosen in the
  `choreography` crate) as an SVG skeleton.
- **Candidate snapshots** ([ADR 0013](adr/0013-candidate-snapshots.md)): on the ready screen the UI
  asks `load_candidate_snapshot` for each candidate, one at a time. `take_candidate_snapshot` (use
  case, `choreography`) reads the frame size through the `SnapshotTaker` port, plans the snapshot in
  pure code (`SnapshotPlan`: the snapshot moment, the 3:4 snapshot crop and the highlight when
  another candidate is close by) and has the port cut it: `FfmpegSnapshotTaker` reads the size with
  ffprobe and pipes one seeked, cropped and scaled frame as a JPEG (180×240, a few KiB), which
  `SnapshotPicture` checks. Nothing is stored: the engine answers a `data:` URL and the UI holds it
  in memory for the prepared video. The prepared video is shared (`Arc`) with the snapshot being
  cut, so that discarding it never deletes the file under ffmpeg, and each discard, preparation,
  deletion or round start cancels the snapshots in flight.

## The colleagues' server

`apps/server` (package `server`, binary `ballaconme-server`) is the optional server of ADR 0033.
It is an application plus its infrastructure, not a core crate: it may do I/O, read the clock and
log. It reuses the domain's value objects and `storage::decode_analysis`, so that an upload is
checked by the same codec, caps and invariants as the app's local store.

| Layer | Module | What |
|---|---|---|
| HTTP | `http` | the `/v1` routes of ADR 0033 section 6, problem details with stable codes, the request log; thin handlers |
| Application | `service::AnalysisService` | authenticate a bearer key, find, download (counted), store (the checks of section 5), browse a page of a profile |
| Application | `limits` | rate limits per key and failed authentications per address, in memory only |
| Ports | `ports` | `AnalysisIndex`, `AnalysisStore`, `Clock` |
| Adapters | `sqlite_index`, `file_store` | `index.sqlite3` (WAL, bundled SQLite) and `analyses/<2 digits>/<key>.json.gz`, written to a temporary file, synced and renamed |
| Admin | `admin`, `main.rs` | `keys create|list|revoke|forget`, `analyses list|hide|show|delete`, `backup`, `stats` |
| Health | `health` | `ballaconme-server health`: asks the server on this machine for `/robots.txt`; the container's health check |
| Tests | `local::LocalServer` | the server in-process on `127.0.0.1:0`, for the app adapter's tests |
| Tests | `tests/client_end_to_end.rs` | the app's `sharing::ColleaguesClient` against the real server: invitation, status, upload, `412`, find, browse, revoked key |

- **Configuration.** Flags or environment variables: `--data-dir` (`BALLACONME_DATA_DIR`,
  `data`), `--listen` (`BALLACONME_LISTEN`, `0.0.0.0:8080`), `--quota-gb`
  (`BALLACONME_QUOTA_GB`, 20) and, for `keys create`, `--public-host`
  (`BALLACONME_PUBLIC_HOST`). With no command it serves, on two worker threads, until Ctrl+C or
  `SIGTERM`, letting the requests in flight finish.
- **Start-up.** Only `serve` cleans up: it forgets index rows whose file is missing, then deletes
  temporary files and files the index does not know. The admin command never does, since the
  server may be writing.
- **Memory.** One upload is read and checked at a time (another waits 10 s, then gets `503`):
  the body (at most 16 MiB), its JSON (at most 64 MiB, decompressed with a cap) and the decoded
  cast. Downloads are streamed from the file in 64 KiB chunks.
- **Privacy.** The index keeps the SHA-256 of each access key, never the key. The log has one
  line per request: method, route template, status, problem code and duration. Addresses are
  held in memory for the failed-authentication limit only, at most an hour; behind the reverse
  proxy the address is the last one of `X-Forwarded-For`.

Run it locally:

```sh
cargo run -p server -- --data-dir ./server-data --listen 127.0.0.1:8080
cargo run -p server -- --data-dir ./server-data keys create --label "MG – Liceo X" --public-host localhost:8080
curl -H "Authorization: Bearer <key>" http://127.0.0.1:8080/v1/status
```

**Deployment.** The image (`apps/server/Dockerfile`, distroless, non-root) is built and pushed to
`ghcr.io/physio/ballaconme-server` by `.github/workflows/server-image.yml` on `server-v*` tags,
and runs behind Caddy with Docker Compose (`deploy/server/`). The runbook, from opening the ports
to backups and updates, is [docs/server.md](server.md).

## Live camera and playback clock

```
 camera ──► capture thread ──► one-slot mailbox ──► estimation thread ──► LiveEvent channel ──► session
 (Webcam)   stamps the capture   newest frame only;    PoseEstimator, then      Poses / CameraStalled
            instant (monotonic)  older one dropped     PlaybackClock lookup     / Stopped(error)
```

- **Ports.** The `session` crate defines the `Camera` port (`next_frame`, which blocks until the camera's next
  frame, with `CameraError`: not found, unavailable, disconnected, stalled, failed) and the `MonotonicClock`
  port. The pure `PlaybackClock` and `LivePoses` value objects live there too.
- **Webcam adapter.** `media::Webcam` reads the camera through Windows Media Foundation with the `nokhwa`
  crate. It asks for 720p at 30 fps and otherwise takes the closest format it can read, preferring a smooth
  frame rate (at least 20 fps) over a larger picture. It converts NV12, YUYV, BGR and grey frames to RGB in
  memory. Motion JPEG is not read yet: every webcam tried so far also offers an uncompressed format, and a JPEG
  decoder can be added when one does not.
- **Frame dropping.** `media::LivePosePipeline` runs two worker threads. The capture thread reads the camera as
  fast as it delivers frames and leaves each one in a one-slot mailbox, replacing the frame still waiting
  there. The estimation thread always takes the newest frame, so the pose estimator never works through a
  backlog: when it is slower than the camera, frames are dropped, and the latency stays about one capture
  interval plus one estimation. Counters of captured, estimated and dropped frames are available,
  with the capture-to-pose latency of the last frame estimated and the worst one (`LiveStats`).
- **Stalls and failures.** When no frame arrives for the stall timeout (1 s by default), the pipeline reports
  `CameraStalled` once, and poses arriving again mean that the camera recovered. A disconnected camera, or a
  failing pose estimator, stops the pipeline with `Stopped(error)`, after the last captured frame has been
  estimated. Stopping the pipeline waits for the current estimation; a camera blocked on a frame gets a short
  grace period, then its thread is left to end after the camera's next frame or failure.
- **Clocks.** The camera knows only when a frame arrived; the playback position comes from the UI. Both are
  stamped with the same monotonic clock (`SystemMonotonicClock`, behind the `MonotonicClock` port), so the
  core never reads the clock. `SharedPlaybackClock` is the handle the desktop app and the pipeline share: the
  app calls `play`, `seek`, `pause`, `stop` on the matching `<video>` events, and `resync` on regular
  `timeupdate` reports, each stamped with the current instant. The pure `PlaybackClock` behind it maps a
  capture instant to a timestamp:
  - while playing, `timestamp = reported position + (capture instant − report instant)`, from the latest
    report, so a resync corrects drift between the video and the monotonic clock;
  - only inside the current **playback span**, from the last play or seek to the next pause, seek or stop.
    A frame captured before a seek or after a pause has no timestamp, even if its poses are estimated after
    the change, so it can never be scored at the wrong position. A frame captured just before a pause keeps
    its timestamp.
  Poses without a timestamp are still reported, so that the UI can draw skeletons while the players take
  their places, but they are never scored. IPC delay between the `<video>` event and the report, and the
  camera's own delay before a frame arrives, shift timestamps by a roughly constant few tens of milliseconds,
  well inside the lag tolerance.
- **Privacy.** Frames exist only inside the two worker threads and are dropped as soon as their poses are
  known. `Frame`'s debug output shows only its size; errors and events carry no pixels. With players told
  apart by bib colour (`LiveSettings::sampling_torso_colours`), the estimation thread also samples each
  person's torso colour from the frame before dropping it: only a hue and a saturation per person leave the
  thread, never a pixel (see *Player slots by bib colour*).
- **Measured** on the development laptop (i7-1185G7, CPU only, YOLOX-nano + RTMPose-s, release build): the
  webcam opens in about 0.1 s at 1280×720 NV12; in a dim room it delivered 20 fps (auto-exposure lowers the
  frame rate), every frame was estimated (none dropped) and the time from a frame's arrival to its poses was
  17 ms on average, 19 ms at worst. What the camera filmed was not inspected; with 1–2 people in view,
  ADR 0002 measured about 31 ms per estimation. The real-webcam checks are in `crates/adapters/media/tests/live_webcam.rs`
  behind the `real-webcam` feature, and are not run in CI.

## Pose comparison (first approach)

1. Compute joint angles for both poses. Low-confidence keypoints get a low or zero weight.
2. Mirror the reference when the cast says that players copy it like a mirror (see *Reference mirroring*).
3. Split each dance segment into moves of a fixed move length (beat-based splitting comes later).
4. A player pose at time *t* may match a reference pose at time *r* when *r* ≤ *t* ≤ *r* + lag tolerance. For
   each reference pose of a move, keep the best similarity with the player poses in its window, so that a
   player who is consistently late, within the lag tolerance, loses nothing.
5. Average these over the move's reference poses into the move similarity and map it to a judgement with
   thresholds. A move can be judged once the playback passes its end plus the lag tolerance, and the poses
   captured until then are in (see *Judging delay*). The judgement updates the player's scorecard: score,
   streak and best streak.

## Reference mirroring

See [ADR 0005](adr/0005-reference-mirroring-per-choreography.md). Students copy a projected dancer in one of two ways, and the comparison must know which:

- **Like a mirror** (the default): they move the arm they see on their side of the screen. Facing a dancer who
  faces them, that is the dancer's other arm. Dance-game coaches dance mirrored precisely so that this natural
  way is right.
- **As is**: they use the same arm as the dancer (their right is the dancer's right), as some tutorials ask.

Both the reference poses and the player poses are measured in their own camera images, with left and right the
person's own sides. Copying like a mirror makes the player's camera image a mirror image of the reference's,
with the sides swapped, so the reference is mirrored (`Pose::mirrored`: sides swapped, flipped about its own
centre line) before comparing; as is, it is compared unchanged.

**Default.** Like a mirror, for every video, and no keypoint heuristic is applied:

- the target videos (dance-game coaches, filmed performances on stage, school groups dancing for the camera) show
  the dancer from the front, and students facing them copy like a mirror;
- a dancer facing the camera looks the same in both cases: whether they mean to be mirrored (a coach) or copied
  as is (some tutorials) is the choreographer's intent, which no pose reveals and which the app cannot read from
  the frames it does not keep;
- the facing direction can be measured from keypoints (a face seen, the left shoulder on the image's right), but
  it only tells front views from back views. A dancer seen from the back, copied by students facing the screen,
  matches neither choice: the reference would have to be flipped without swapping its sides. So facing would
  not choose between the two either. Back views can get their own choice later.

The teacher switches it on the ready screen ("Specchio", on or off, with a one-line explanation for each
state). The choice is a property of the cast: `select_reference_mirroring` saves it in the choreography store,
every round of the video uses it, and the next preparation of the video starts with it.

## Dance segment detection (first approach)

Score only where the reference dancer is visible and moving:

- *visible*: the reference dancer is detected with enough confident keypoints;
- *moving*: keypoint motion energy over a short window is above a threshold;
- smooth the result (minimum segment length, gap filling), and let the teacher adjust the start and end by hand.

Motion is measured in body sizes per second, so it does not depend on how far the dancer stands
from the camera. Short dance pauses are filled in, so that a frozen pose that belongs to the
choreography does not split a segment. The teacher's dance trim overrides detection. The default
settings are a first estimate, to be tuned on real videos. See `docs/domain.md` for the terms.

Before the first dance segment the UI shows a "get ready" countdown instead of scoring.

## Round lifecycle

`Round` (application layer in `session`) coordinates the round of 1 to 4 players. It is a plain value: it never
reads a clock or a camera, and returns the round events each call causes, which the desktop app forwards to the
UI. Returning events, rather than pushing them into an event sink port, keeps the round free of I/O and lets
tests read the events directly.

```
            countdown over           pause / resume
 Countdown ───────────────► Playing ◄──────────────► Paused
     │                       │   │                    │  │
     │                       │   └────► Finished ◄────┘  │   every move judged or skipped,
     │                       │                           │   or the video ended
     │                       ▼                           │
     └──────── stop ──────► Stopped ◄────────────────────┘   stop

 Playing and Paused also accept a seek, which keeps the phase.
```

- **Inputs.** The caller reports the time elapsed since the countdown began, the playback time owned by the UI,
  each player's poses, already timestamped on the playback timeline by the live pose pipeline, and the pose
  watermark: the timestamp of each frame whose poses were all added. These reports
  come from independent streams that may race with the teacher's commands, so a report that does not fit the
  round phase is ignored. Commands (pause, resume, seek, end of playback, stop) are checked, and rejected in a
  phase that does not accept them.
- **Judging.** Each player has a **part**: the choreography of their own dancer and its dance segments
  (`PlayerParts`; the reference dancer's for everyone by default, ADR 0017). The **round segments**, the dance
  segments of every part taken together, are split into moves when the round is set up, so every player shares
  the moves, the playback clock and the lag tolerance. A round with no round segment refuses to start: the
  teacher sets a dance trim instead. A move whose middle lies outside a player's part is a **resting move** for
  them: they get no outcome, no event, and their score and streak stay as they are. The dance trim is applied
  per part (`PlayerParts::trimmed`). When the players follow different dancers, a part keeps its dancer's segments
  inside the trim as detected, so a player rests until their dancer enters and after they leave, and a player
  whose dancer has none there is a **resting player** for the whole round (`RoundStarted.restingPlayers`), unless
  no part has any, and then every part dances the whole trim. When everyone follows one dancer, the trim
  overrides detection as it always did: the first segment starts at the trim's start and the last ends at its
  end. Each player has their own pose buffer and scorecard.
  Player poses are buffered while their move may still be judged; each move is judged once the playback passes
  the end of its lag-tolerance window, or reaches the end of the video, and so does the pose watermark (or the
  playback passed the window by the maximum judging delay), for every player in turn, from player 1,
  each from their own poses, and each outcome is recorded on that player's scorecard (one `MoveJudged` or
  `MoveUnseen` event per player). A player with no pose in the whole move window, because nobody is in their
  zone, is not judged: the move is unseen for them (ADR 0010). A move without any
  reference pose is judged for nobody. Poses that can no longer match a move left are dropped, so each buffer
  holds at most a move and its lag window. The 1-player round is the same round with one buffer.
- **Seeking.** A seek, explicit or a playback time that goes backwards, judges at once the moves fully played
  before it, skips the moves it jumps over or into, and drops the buffered poses. Moves already judged stay
  judged and are never judged again, even when played again; a skipped move leaves the score and streak as they
  are. A forward jump of the playback time without a seek counts as played.
- **Best moments.** When a player is judged on a move with a higher move similarity than any before, the round
  keeps it as their **best moment** (`BestMoments`, [ADR 0020](adr/0020-skeleton-replay.md)): the move, its
  judgement and similarity, the reference mirroring, the reference poses of the player's part in the move and the
  player's buffered poses in its move window, at most 90 of each. Each player's best moment replaces the previous
  one, so the round holds one move window of poses per player at most, in memory.
- **End.** The round finishes, with its results and the best moments, once every move is judged or skipped, or
  when the UI reports the end of the video; it hands the best moments over in `Finished` and keeps none. Stopping
  keeps the scorecards so far, without results, and drops the best moments.
- **The teacher's controls (UI).** During a round the UI offers only Pause (also Space or Escape), which opens the
  **pause menu** over the video (ADR 0019): it pauses the `<video>` element, so the playback report pauses the
  round. "Riprendi" counts down 3, 2, 1 with the video still paused, then plays it, and the round resumes with the
  `playing` report; "Ricomincia" stops the round and starts a new one with the same choices; "Esci" asks in the
  menu, then stops the round and goes back to the ready screen. The engine needs no command of its own for any of
  them.

## Player slots by zone

With several players, each player is identified by where they stand: the players' view (the camera image
mirrored, as the projector shows the skeletons) is split into as many equal vertical zones as players, player 1
on the players' left. `PlayerZones` (in `session`) assigns each camera frame's people to the players:

```
 players' view (the camera image mirrored), 3 players

 │◄──── zone 1 ────►│◄──── zone 2 ────►│◄──── zone 3 ────►│
 │     player 1     │     player 2     │     player 3     │
                  ◄─┼─►              ◄─┼─►
          zone margin on each side of a boundary (hysteresis)
```

- **Where a person stands** is their body centre: the mean of their reliable shoulders and hips (the torso moves
  less than the arms and legs, so an outstretched arm does not move the player), or their body box centre.
  People without a body box with an area are ignored.
- **Their zone** is the one their body centre lies in. The outer zones reach beyond the frame edges, so a player
  half out of the frame still dances in their zone.
- **Hysteresis.** Within the zone margin (4 % of the frame width) of a boundary, a person goes to the zone whose
  player was last seen nearest them, if within the margin: a player dancing on the boundary keeps their slot until
  they cross it by more than the margin, so they never flicker between two slots. A player last seen far away
  does not attract a newcomer near the boundary. When a player walks into the next zone, where they were last
  seen is forgotten, so that coming back a little does not flip them again.
- **Two people in one zone:** the most prominent (largest body box: the one nearest the camera) is the player;
  the other is a bystander, drawn faintly and never scored. The zones are not tracking: a passer-by bigger than
  the player in their zone takes their slot for as long as they are there.
- **A player leaving the frame** has no pose while away: their moves are unseen (no points, no MISS, the streak
  kept), and they are assigned again as soon as they are back in their zone.
- **One player:** the whole frame is the zone, so the player is the most prominent person in view, exactly as
  before zones existed. This keeps a single player free to move anywhere.

## Player slots by bib colour

As an alternative to zones, the teacher gives each player a PE bib of a different colour (red, orange, yellow,
green or blue) on the ready screen; the players may then dance anywhere. The decision is
[ADR 0006](adr/0006-players-by-bib-colour.md). `PlayerSlots` (in `session`) holds either the zones of
`PlayerCount` players or their `BibColours` (1 to 4, all different by construction), and
`PlayerIdentification` assigns each frame's people by one or the other.

```
 estimation thread (media)                         round session (session, pure)
 frame ─► poses ─► TorsoColour::sample per person ─► LivePoses ─► PlayerBibs::assign
          (frame dropped here)  hue + saturation       │            bib readings ─► live tracks ─► colour evidence
                                                       │            recognised bib? yes ─► player
                                                       ▼                            no  ─► zone fallback
```

- **Sampling (in memory, on the estimation thread).** The torso sample area is the quadrilateral of the
  shoulders and hips, shrunk to its middle half across (away from the arms and the background) and to 15–85 %
  down (away from the neck and the belt); a 12 × 12 grid of pixels is read from it. Only **colourful pixels**
  count: not too dark (brightest channel ≥ 32), not washed out (darkest channel ≤ 235), chroma ≥ 20 and
  saturation ≥ 0.3, so that shadows, glare, skin-toned and grey clothes are ignored. The torso colour is the
  median hue (round the colour circle, so 355° and 5° give 0°) and median saturation of those pixels, when at
  least 12 of them, and 40 % of the samples, are colourful; otherwise the person has no torso colour (no bib,
  white shirt, hidden torso).
- **Lighting.** Hue does not change when the light dims or brightens, and the median shrugs off an arm across
  the torso or a logo. Glare lowers the saturation and so the reading's confidence. The palette's hues
  (red 355°, orange 25°, yellow 58°, green 135°, blue 220°) are values in `BibPalette`, so that they can be
  calibrated for a gym later.
- **Bib reading.** Only the round's own bib colours count. The confidence is the lower of the closeness to the
  nearest colour (1 at its hue, 0 at the hue tolerance of 30°) and the margin over the next nearest one (in
  tolerances), times the saturation over 0.5. A hue halfway between two colours of the round, or far from all
  of them, is no reading.
- **Live tracks.** Each person is followed from frame to frame by their body centre, moved on at the track's
  own velocity: nearest first within 0.5 body sizes plus 2 body sizes per second since last seen; a reading that
  names another player than the track's counts one body size farther (times its confidence), so that two
  players crossing keep their tracks even when they pass through the same spot. A track not seen for 1 s is
  forgotten; at most 12 are kept.
- **Colour evidence and hysteresis.** Each reading moves the track's evidence towards its player by its
  confidence times the larger of 1/*n* (for the first readings) and 1 − 2^(−Δt / 0.3 s); frames without a
  reading change nothing. A track recognises a player at 0.5 evidence with a 0.2 lead, and keeps them until the
  evidence falls below 0.25 or another player is recognised: one to three misread frames never swap players,
  and a real change (bibs swapped) takes about half a second.
- **Assignment and zone fallback.** A player is the person of the seen track that recognised their bib (the
  more convinced one, if two). A player whose recognised track is out of sight has no pose until the track is
  forgotten, so that nobody steals their slot while they are hidden. Every other player is assigned **by zone**,
  exactly as without bibs, among the people whose track recognises no bib: a student without a bib, in a white
  shirt, or whose colour the camera cannot read, still dances in their own column. A bystander in a bib of
  another colour is treated like someone without a bib.
- **UI.** `start_round` takes `bibs` (one colour per player, from player 1) and answers with them; the lanes,
  zone guides, skeletons and result cards are drawn in each player's bib colour. Player names stay
  "Giocatore *n*".
- **Not measured yet.** The thresholds come from synthetic frames (coloured torsos under 0.3× to 1.25×
  brightness, glare, an arm across the torso). They need checking with real bibs in a real gym: mixed
  daylight and fluorescent light, the webcam's white balance, and red against orange, the closest pair.
