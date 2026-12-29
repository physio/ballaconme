# ADR 0033 — Share analyses between teachers on a self-hosted server

- **Status:** Accepted (product owner, 2026-12-29)
- **Date:** 2026-12-29

## Context

Preparing a new video takes about as long as the video on a school laptop: the download, then the
study of the moves (choreography extraction) on the CPU (ADR 0002, ADR 0030). Teachers dance the
same few videos. The product owner wants a video studied once, on any teacher's computer, to be
ready in seconds on every other one (#71). A small virtual machine is available. Later features
will use the same server: a challenge between classes (#60) and practice at home (#72).

The product owner also asked (2026-12-29) that a teacher can **browse** what colleagues have
already studied, in the library, and pick a video without pasting its address.

### Constraints

- **Privacy.** The players are minors. Webcam frames never leave the engine's memory. Nothing
  about the players leaves the computer: no player names, no scores, no rounds, no bib colours,
  no candidate snapshots, nothing from the camera. The server must hold no data about students.
- **Content.** An analysis is derived from a third-party video. The server is private to the
  teachers the product owner invites. It is never public and never lists content to anyone
  else. It never holds a video, a frame, a picture taken from a video or sound. This extends the
  content rule, as ADR 0028 did for the playback cache: see the product owner's decisions below.
- **Offline first.** With no server configured, or the server unreachable, the app works exactly
  as today. The server only saves time. It never blocks a preparation or a round, and never
  shows an error during a lesson.
- **Purity.** The core crates stay pure: no network, no files, no clock. The server is reached
  through a port, and an adapter implements it.
- **A small server.** One virtual machine with 1/8 of a CPU, 1 GB of memory and 43 GB of free
  disk, already running an MQTT broker. The product owner has no domain name.

### What a stored cast holds today

The choreography store keeps one JSON file per video source id (cast format version 2,
`crates/adapters/storage/src/format.rs`), about 5 MB for a 4-minute video with three people. It
mixes what the extraction found with what the teacher chose:

| Field | Comes from |
|---|---|
| `video` (duration, native frame rate), `sampling_rate`, `timeline_ns` | the extraction |
| `candidates` (ranked person tracks with their poses) | the extraction, then the teacher's joins |
| `joins` with `"automatic": true`, `camera_cuts`, `clothing` | the extraction (re-linking, cut detection) |
| `reference_dancer` | the proposed candidate, then the teacher's choice |
| `reference_mirroring`, `joins` (the teacher's), `kept_apart`, `dancer_lineup` | the teacher |
| `video_title` | the video source (yt-dlp) |
| `extracted_at`, `last_danced_at` | this computer's clock |

Next to it the store keeps the video thumbnail (the picture the site publishes). Candidate
snapshots are never stored (ADR 0013). The playback cache keeps the video (ADR 0028).

A cast file compresses to about 38 % with gzip (measured on four stored casts: 5.1 MB to 1.9 MB,
2.5 MB to 0.96 MB). The pose numbers are noisy, so a stronger compressor gains little.

## Decision

### 1. Terms

- The **colleagues' server** (*Server dei colleghi*) is an optional, self-hosted server that keeps
  shared analyses for the teachers the product owner invites.
- A **shared analysis** is what the extraction found for one video, without any choice of the
  teacher, as it is sent to and received from the colleagues' server.
- The **analysis profile** says what an analysis is comparable with: the cast format version,
  the **analysis revision**, the sampling rate and the identity of the pose models.
- The **analysis key** names one shared analysis: the analysis profile and the video source id,
  hashed.
- The **community library** (*Dai colleghi*) is the list of shared analyses of the teacher's
  analysis profile, as the library grid shows it.
- A **server invitation** (*Codice di invito*) is the line the product owner gives a teacher. It
  holds the server's address and the teacher's **access key**.

They are added to `docs/domain.md`.

### 2. What is shared

**A shared analysis is the cast as the extraction made it.** The engine captures it right after a
successful extraction, before the teacher can choose anything:

- shared: the video's duration and native frame rate, the sampling rate, the timeline, the ranked
  candidates with their poses, the automatic joins, the camera cuts, the clothing signatures, and
  the proposed candidate as the reference dancer;
- shared: the **video title** as yt-dlp reported it (one line, at most 200 characters). The
  community library needs it to show and search the entries. It is the public title of a public
  video;
- never shared: the teacher's choices (reference dancer, reference mirroring, the teacher's
  joins, tracks kept apart, the dancer line-up, the dance trim), when the video was last danced,
  the extraction time, the video thumbnail file, candidate snapshots, the video, anything about
  players or rounds, anything from the webcam.

The domain builds it with `SharedAnalysis::of_extraction`, which refuses a cast holding a choice
of the teacher (a teacher's join, a line-up, tracks kept apart, a last-danced date). A freshly
extracted cast holds none, so this is a guard, not a filter.

**The thumbnail is not stored on the server.** Only YouTube sources are shared (see below), and the
picture YouTube publishes for a video has a fixed address made of its id
(`https://i.ytimg.com/vi/<id>/mqdefault.jpg`). The engine fetches it from the video site when the
community library shows the tile, keeps it in memory only, and gives it to the UI as a `data:` URL,
as `load_video_thumbnail` does (the window's CSP allows no remote content). The server then holds
no image at all. A later video site that needs a published address would add a
`thumbnail_url` field, never image bytes.

**Only YouTube sources are shared.** A `url:` video source id is the address itself. It may
carry a token, a school's private storage or a name, and its content may change behind the same
address. Those analyses stay on the computer.

**The analysis key.** The domain writes the analysis profile and the video source id as a
canonical text, one `name=value` a line, and the key is the SHA-256 of that text, in 64 lowercase
hexadecimal digits:

```text
ballaconme-analysis-key/1
cast_format=2
revision=1
sampling_fps=10
pose_model=rtmpose-s:7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802
person_detector=yolox-tiny:36e09ca555916253fa1b5d51bec01e48e98e1f0af966c51ce3e844d8c8fc4cfc
source=youtube:cK-nxKOJUY8
```

- The **profile id** is the SHA-256 of the same text without the `source` line. The community
  library lists the entries of one profile id.
- The pose models are named by the SHA-256 of their published archives (`media::ModelArchive`).
  The engine passes them in, so the domain never reads a file.
- The **analysis revision** is a constant in `choreography` (`ANALYSIS_REVISION`). It is raised
  whenever a change to choreography extraction gives another cast for the same frames: cut
  detection, person tracking, track stitching, re-linking, ranking, the reference estimator's
  preset or the confidence threshold. An app with a new revision starts a fresh shared set. Older
  analyses stay on the server for older apps, and the product owner can delete them.
- Hashing is a pure function. The domain uses the `hmac-sha256` crate the workspace already
  uses, which does no I/O.
- The key in the address keeps video ids out of every log line and every proxy.

**The shared analysis document** is JSON, compressed with gzip:

```json
{
  "analysis_format": 1,
  "key": "3f1c0b…64 hexadecimal digits",
  "profile": {
    "cast_format": 2,
    "revision": 1,
    "sampling_fps": 10.0,
    "pose_model": { "name": "rtmpose-s", "sha256": "7673…d802" },
    "person_detector": { "name": "yolox-tiny", "sha256": "36e0…4cfc" }
  },
  "video_source": "youtube:cK-nxKOJUY8",
  "video_title": "Kids group dance",
  "cast": {
    "format_version": 2,
    "video_source": "youtube:cK-nxKOJUY8",
    "video": { "duration_ns": 180000000000, "native_frame_rate": 29.97 },
    "sampling_rate": 10.0,
    "timeline_ns": ["…"],
    "reference_dancer": 3,
    "candidates": ["…"],
    "joins": [{ "parts": ["…"], "automatic": true }],
    "camera_cuts": ["…"],
    "clothing": ["…"]
  }
}
```

`cast` is the cast file of the choreography store without the teacher's fields, so both sides
reuse `storage::format` to read and check it. A file of this format could also be exported and
imported by hand later, without a server.

**Compression and limits.** gzip through `flate2` with its pure-Rust back end (no C toolchain,
and every HTTP stack knows it). zstd would gain a few percent on noisy numbers. Limits, enforced
by both sides:

- at most **16 MiB compressed** and **64 MiB once decompressed**, read as a stream with a cap so
  that a decompression bomb is cut short. 64 MiB is about 50 minutes of a group of seven;
- a video of at most 2 hours, at most the maximum candidates (6) and 24 people per frame (the
  reference preset), as the domain already checks.

### 3. Cache levels and the flow in the app

**Preparing a video** (a new address, a library dance or a community tile) keeps the steps of
ADR 0028 and adds one level:

1. The local copy: the playback cache, else the download. Unchanged. The video is needed anyway
   to play it.
2. **The choreography store.** A stored cast of the same sampling rate is used as today. The
   server is not asked.
3. **The colleagues' server**, when the computer has an access key, the source is a YouTube
   video, and the server did not fail in the last 10 minutes. The engine asks for the analysis
   key of the current analysis profile. A valid shared analysis that fits the local copy becomes
   the cast: the proposed candidate is the reference dancer, mirrored by default (ADR 0005),
   dated as extracted now, with the title the download reported. It is saved in the store, so
   the next time is step 2. The pose models are not even loaded.
4. **Local extraction**, as today, for a miss or any failure. Then, when sharing is on, the
   analysis is offered to the server (below).

`obtain_cast` gains this step through a new port, `SharedAnalyses`, in `choreography`, next to
`ChoreographyStore`. A failure of the port is never an error of the use case: it falls through to
the extraction and is kept among the problems, for the log.

**A re-analysis never asks the server.** The teacher asks for one because they doubt the stored
result, so it always studies the video on this computer. Its result is shared like any other
extraction.

**Fit with the local copy.** The client accepts a shared analysis only when its duration is
within 1 s of the local copy's (ffprobe already measures it) and its video source id, sampling rate
and profile are this app's. A video re-uploaded under the same id, or a poisoned analysis of
another length, is then studied locally. Poses are in normalized image coordinates, so another
resolution of the same video does not matter.

**Uploading.** The product owner's leaning is kept: sharing is **on by default** once the
computer has an access key, and a switch turns it off (*Condividi i passi studiati*). With sharing
off the computer still downloads and browses.

- After every successful extraction of a YouTube video (a new video or a re-analysis), the engine
  compresses the shared analysis (about 0.1 s for 5 MB) and writes it into a small **sharing
  queue** in the app's local data folder (`sharing/queue/<key>.json.gz`). It holds pose data
  only, like the store.
- A background thread sends the queue: first a `HEAD` (already there: done), then a `PUT`. It
  runs after each preparation and when the app starts. Sending is network I/O only, so it costs
  a round nothing.
- An entry leaves the queue when the server stores it (`201`), already has it (`412`), or refuses
  it for good (`400`, `413`, `415`, `422`). It stays for a retry after a timeout, `429`, `5xx` or
  `401` (the key may be fixed). The queue keeps at most 20 entries and 14 days; the oldest go
  first.
- Nothing is uploaded during a preparation, and nothing is ever shown about it during a lesson.

**Timeouts and failures.** The server must never make the game wait:

- connect within 3 s; the answer's headers within 5 s; a body that stalls for 10 s or takes more
  than 30 s in total (about 2 MB) is abandoned; an upload may take 60 s, in the background;
- any failure (no network, DNS, TLS, timeout, `5xx`, an invalid document) falls back silently to
  the next level and puts the server in a **10-minute cool-down** for this run, so that a gym
  behind a captive portal pays the wait once;
- "Annulla" on the loading screen cancels the download of a shared analysis at once, like the
  video's.

**The loading screen (ADR 0030).** Two additive progress events:

- `{ type: "lookingUpSharedAnalysis" }`: the phase "Cerco i passi sul server dei colleghi…", the
  bar still with its shine, at the end of the download band;
- `{ type: "downloadingSharedAnalysis", downloadedBytes, totalBytes }`: "Scarico i passi studiati
  da un collega". When it ends the bar goes to the end and the lobby comes, as for a library dance.

A miss goes on to the pose models with no message. `PreparedChoreography` gains
`analysisOrigin: "store" | "colleagues" | "extracted"`. The lobby then says once, in its
description band: "Passi scaricati dal server dei colleghi: controlla chi seguiamo", since the
choice of the reference dancer is still the teacher's. A community tile is a **short load** from
the start ("Carico il ballo dai colleghi…"), since its analysis is expected to be there.

### 4. The community library

**The switch.** The library's title band gets two tabs, **"I miei balli"** and **"Dai
colleghi"**, left of the search field. They work as the settings tabs do (ADR 0022): one
navigation stop, ← and → on it switch, a click switches. The grid's top row reaches them with ↑,
as it reaches the search field today (ADR 0024). On a gamepad the **triggers** (6, 7, free in
ADR 0026) switch between them anywhere on the home screen, since the shoulder buttons already
flip the pages. With a gamepad the prompt bar shows the triggers' glyphs with "Balli". A
presentation remote reaches them with the arrows.

**States.**

- No access key on this computer: the tabs are not shown. The home screen is as today.
- An access key, the server unreachable: the "Dai colleghi" grid shows one sentence in place of
  the tiles, "Non riesco a raggiungere il server dei colleghi. I tuoi balli funzionano come
  sempre.", and "Riprova". No error code.
- The key refused (`401`): "Il codice di questo computer non è più valido. Chiedi un nuovo codice
  e inseriscilo dal menu → Server dei colleghi."
- Nothing shared yet for this profile: "Nessun ballo condiviso dai colleghi per questa versione
  del gioco."

**A community tile** is the library tile of ADR 0024: the published thumbnail (fetched as above),
else an empty frame; the length on the picture's corner; the title on two lines. A video already
in this computer's library has a **"Già tuo"** mark in the corner where "Pronto" goes; its
"Pronto" mark wins when its video is cached. The facts band under the grid says "Condiviso il 12
dicembre · scaricato 5 volte". Enter, Space or a click prepares its address, as a library entry
does (ADR 0008, item 5): the store wins when the video is already in "I miei balli", otherwise the
server's analysis is used. Once prepared it is in "I miei balli" like any other video.

**Paging and search.** The grid asks the server for one page of 8 (the 4 × 2 grid) and the next one
ahead. The order is the most recently shared first, ties going to the key. The same search field
filters the community list on the server: from 2 characters, 300 ms after the last key, matching
the title without case or accents.

**No personal attribution.** A tile never says who shared it. Under GDPR a teacher's name next to
a title would tell colleagues which videos that teacher used with their class, for no need of the
game (data minimisation, art. 5(1)(c)). The server keeps the uploader's key id for moderation
only, never in the API. The download count is one number per analysis, not a record of who
downloaded it.

**Moderation.** The product owner hides or deletes an entry with the admin command. A cheap
**"Segnala un problema"** goes into the tile's options menu (O, the left face button), with three
reasons: "Non è il video giusto", "I passi non corrispondono", "Non è un ballo". The server
counts the reports, one per access key and analysis, and never hides anything by itself: the
product owner sees the reported entries in the admin command and decides. It is its own issue,
after the rest.

### 5. Trust and identity

**One access key per teacher**, made and revoked by the product owner with the server's admin
command. No accounts, no passwords, no e-mail addresses.

- The key is 26 random symbols in Crockford's base 32 (130 bits) plus a check symbol, written in
  groups for reading aloud: `BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q`. Case, spaces and dashes do not
  count; `O` reads as `0`, `I` and `L` as `1`. The check symbol catches a typo before any network.
  It is Crockford's: the 26 random symbols read as one base-32 number, modulo 37, written with
  `0`–`9`, the 22 letters of base 32, then `*`, `~`, `# ADR 0033 — Share analyses between teachers on a self-hosted server

- **Status:** Accepted (product owner, 2026-12-29)
- **Date:** 2026-12-29

## Context

Preparing a new video takes about as long as the video on a school laptop: the download, then the
study of the moves (choreography extraction) on the CPU (ADR 0002, ADR 0030). Teachers dance the
same few videos. The product owner wants a video studied once, on any teacher's computer, to be
ready in seconds on every other one (#71). A small virtual machine is available. Later features
will use the same server: a challenge between classes (#60) and practice at home (#72).

The product owner also asked (2026-12-29) that a teacher can **browse** what colleagues have
already studied, in the library, and pick a video without pasting its address.

### Constraints

- **Privacy.** The players are minors. Webcam frames never leave the engine's memory. Nothing
  about the players leaves the computer: no player names, no scores, no rounds, no bib colours,
  no candidate snapshots, nothing from the camera. The server must hold no data about students.
- **Content.** An analysis is derived from a third-party video. The server is private to the
  teachers the product owner invites. It is never public and never lists content to anyone
  else. It never holds a video, a frame, a picture taken from a video or sound. This extends the
  content rule, as ADR 0028 did for the playback cache: see the product owner's decisions below.
- **Offline first.** With no server configured, or the server unreachable, the app works exactly
  as today. The server only saves time. It never blocks a preparation or a round, and never
  shows an error during a lesson.
- **Purity.** The core crates stay pure: no network, no files, no clock. The server is reached
  through a port, and an adapter implements it.
- **A small server.** One virtual machine with 1/8 of a CPU, 1 GB of memory and 43 GB of free
  disk, already running an MQTT broker. The product owner has no domain name.

### What a stored cast holds today

The choreography store keeps one JSON file per video source id (cast format version 2,
`crates/adapters/storage/src/format.rs`), about 5 MB for a 4-minute video with three people. It
mixes what the extraction found with what the teacher chose:

| Field | Comes from |
|---|---|
| `video` (duration, native frame rate), `sampling_rate`, `timeline_ns` | the extraction |
| `candidates` (ranked person tracks with their poses) | the extraction, then the teacher's joins |
| `joins` with `"automatic": true`, `camera_cuts`, `clothing` | the extraction (re-linking, cut detection) |
| `reference_dancer` | the proposed candidate, then the teacher's choice |
| `reference_mirroring`, `joins` (the teacher's), `kept_apart`, `dancer_lineup` | the teacher |
| `video_title` | the video source (yt-dlp) |
| `extracted_at`, `last_danced_at` | this computer's clock |

Next to it the store keeps the video thumbnail (the picture the site publishes). Candidate
snapshots are never stored (ADR 0013). The playback cache keeps the video (ADR 0028).

A cast file compresses to about 38 % with gzip (measured on four stored casts: 5.1 MB to 1.9 MB,
2.5 MB to 0.96 MB). The pose numbers are noisy, so a stronger compressor gains little.

## Decision

### 1. Terms

- The **colleagues' server** (*Server dei colleghi*) is an optional, self-hosted server that keeps
  shared analyses for the teachers the product owner invites.
- A **shared analysis** is what the extraction found for one video, without any choice of the
  teacher, as it is sent to and received from the colleagues' server.
- The **analysis profile** says what an analysis is comparable with: the cast format version,
  the **analysis revision**, the sampling rate and the identity of the pose models.
- The **analysis key** names one shared analysis: the analysis profile and the video source id,
  hashed.
- The **community library** (*Dai colleghi*) is the list of shared analyses of the teacher's
  analysis profile, as the library grid shows it.
- A **server invitation** (*Codice di invito*) is the line the product owner gives a teacher. It
  holds the server's address and the teacher's **access key**.

They are added to `docs/domain.md`.

### 2. What is shared

**A shared analysis is the cast as the extraction made it.** The engine captures it right after a
successful extraction, before the teacher can choose anything:

- shared: the video's duration and native frame rate, the sampling rate, the timeline, the ranked
  candidates with their poses, the automatic joins, the camera cuts, the clothing signatures, and
  the proposed candidate as the reference dancer;
- shared: the **video title** as yt-dlp reported it (one line, at most 200 characters). The
  community library needs it to show and search the entries. It is the public title of a public
  video;
- never shared: the teacher's choices (reference dancer, reference mirroring, the teacher's
  joins, tracks kept apart, the dancer line-up, the dance trim), when the video was last danced,
  the extraction time, the video thumbnail file, candidate snapshots, the video, anything about
  players or rounds, anything from the webcam.

The domain builds it with `SharedAnalysis::of_extraction`, which refuses a cast holding a choice
of the teacher (a teacher's join, a line-up, tracks kept apart, a last-danced date). A freshly
extracted cast holds none, so this is a guard, not a filter.

**The thumbnail is not stored on the server.** Only YouTube sources are shared (see below), and the
picture YouTube publishes for a video has a fixed address made of its id
(`https://i.ytimg.com/vi/<id>/mqdefault.jpg`). The engine fetches it from the video site when the
community library shows the tile, keeps it in memory only, and gives it to the UI as a `data:` URL,
as `load_video_thumbnail` does (the window's CSP allows no remote content). The server then holds
no image at all. A later video site that needs a published address would add a
`thumbnail_url` field, never image bytes.

**Only YouTube sources are shared.** A `url:` video source id is the address itself. It may
carry a token, a school's private storage or a name, and its content may change behind the same
address. Those analyses stay on the computer.

**The analysis key.** The domain writes the analysis profile and the video source id as a
canonical text, one `name=value` a line, and the key is the SHA-256 of that text, in 64 lowercase
hexadecimal digits:

```text
ballaconme-analysis-key/1
cast_format=2
revision=1
sampling_fps=10
pose_model=rtmpose-s:7673922e531014906ca4f0f239b7e233b740146a10b632deaa2a28d45470d802
person_detector=yolox-tiny:36e09ca555916253fa1b5d51bec01e48e98e1f0af966c51ce3e844d8c8fc4cfc
source=youtube:cK-nxKOJUY8
```

- The **profile id** is the SHA-256 of the same text without the `source` line. The community
  library lists the entries of one profile id.
- The pose models are named by the SHA-256 of their published archives (`media::ModelArchive`).
  The engine passes them in, so the domain never reads a file.
- The **analysis revision** is a constant in `choreography` (`ANALYSIS_REVISION`). It is raised
  whenever a change to choreography extraction gives another cast for the same frames: cut
  detection, person tracking, track stitching, re-linking, ranking, the reference estimator's
  preset or the confidence threshold. An app with a new revision starts a fresh shared set. Older
  analyses stay on the server for older apps, and the product owner can delete them.
- Hashing is a pure function. The domain uses the `hmac-sha256` crate the workspace already
  uses, which does no I/O.
- The key in the address keeps video ids out of every log line and every proxy.

**The shared analysis document** is JSON, compressed with gzip:

```json
{
  "analysis_format": 1,
  "key": "3f1c0b…64 hexadecimal digits",
  "profile": {
    "cast_format": 2,
    "revision": 1,
    "sampling_fps": 10.0,
    "pose_model": { "name": "rtmpose-s", "sha256": "7673…d802" },
    "person_detector": { "name": "yolox-tiny", "sha256": "36e0…4cfc" }
  },
  "video_source": "youtube:cK-nxKOJUY8",
  "video_title": "Kids group dance",
  "cast": {
    "format_version": 2,
    "video_source": "youtube:cK-nxKOJUY8",
    "video": { "duration_ns": 180000000000, "native_frame_rate": 29.97 },
    "sampling_rate": 10.0,
    "timeline_ns": ["…"],
    "reference_dancer": 3,
    "candidates": ["…"],
    "joins": [{ "parts": ["…"], "automatic": true }],
    "camera_cuts": ["…"],
    "clothing": ["…"]
  }
}
```

`cast` is the cast file of the choreography store without the teacher's fields, so both sides
reuse `storage::format` to read and check it. A file of this format could also be exported and
imported by hand later, without a server.

**Compression and limits.** gzip through `flate2` with its pure-Rust back end (no C toolchain,
and every HTTP stack knows it). zstd would gain a few percent on noisy numbers. Limits, enforced
by both sides:

- at most **16 MiB compressed** and **64 MiB once decompressed**, read as a stream with a cap so
  that a decompression bomb is cut short. 64 MiB is about 50 minutes of a group of seven;
- a video of at most 2 hours, at most the maximum candidates (6) and 24 people per frame (the
  reference preset), as the domain already checks.

### 3. Cache levels and the flow in the app

**Preparing a video** (a new address, a library dance or a community tile) keeps the steps of
ADR 0028 and adds one level:

1. The local copy: the playback cache, else the download. Unchanged. The video is needed anyway
   to play it.
2. **The choreography store.** A stored cast of the same sampling rate is used as today. The
   server is not asked.
3. **The colleagues' server**, when the computer has an access key, the source is a YouTube
   video, and the server did not fail in the last 10 minutes. The engine asks for the analysis
   key of the current analysis profile. A valid shared analysis that fits the local copy becomes
   the cast: the proposed candidate is the reference dancer, mirrored by default (ADR 0005),
   dated as extracted now, with the title the download reported. It is saved in the store, so
   the next time is step 2. The pose models are not even loaded.
4. **Local extraction**, as today, for a miss or any failure. Then, when sharing is on, the
   analysis is offered to the server (below).

`obtain_cast` gains this step through a new port, `SharedAnalyses`, in `choreography`, next to
`ChoreographyStore`. A failure of the port is never an error of the use case: it falls through to
the extraction and is kept among the problems, for the log.

**A re-analysis never asks the server.** The teacher asks for one because they doubt the stored
result, so it always studies the video on this computer. Its result is shared like any other
extraction.

**Fit with the local copy.** The client accepts a shared analysis only when its duration is
within 1 s of the local copy's (ffprobe already measures it) and its video source id, sampling rate
and profile are this app's. A video re-uploaded under the same id, or a poisoned analysis of
another length, is then studied locally. Poses are in normalized image coordinates, so another
resolution of the same video does not matter.

**Uploading.** The product owner's leaning is kept: sharing is **on by default** once the
computer has an access key, and a switch turns it off (*Condividi i passi studiati*). With sharing
off the computer still downloads and browses.

- After every successful extraction of a YouTube video (a new video or a re-analysis), the engine
  compresses the shared analysis (about 0.1 s for 5 MB) and writes it into a small **sharing
  queue** in the app's local data folder (`sharing/queue/<key>.json.gz`). It holds pose data
  only, like the store.
- A background thread sends the queue: first a `HEAD` (already there: done), then a `PUT`. It
  runs after each preparation and when the app starts. Sending is network I/O only, so it costs
  a round nothing.
- An entry leaves the queue when the server stores it (`201`), already has it (`412`), or refuses
  it for good (`400`, `413`, `415`, `422`). It stays for a retry after a timeout, `429`, `5xx` or
  `401` (the key may be fixed). The queue keeps at most 20 entries and 14 days; the oldest go
  first.
- Nothing is uploaded during a preparation, and nothing is ever shown about it during a lesson.

**Timeouts and failures.** The server must never make the game wait:

- connect within 3 s; the answer's headers within 5 s; a body that stalls for 10 s or takes more
  than 30 s in total (about 2 MB) is abandoned; an upload may take 60 s, in the background;
- any failure (no network, DNS, TLS, timeout, `5xx`, an invalid document) falls back silently to
  the next level and puts the server in a **10-minute cool-down** for this run, so that a gym
  behind a captive portal pays the wait once;
- "Annulla" on the loading screen cancels the download of a shared analysis at once, like the
  video's.

**The loading screen (ADR 0030).** Two additive progress events:

- `{ type: "lookingUpSharedAnalysis" }`: the phase "Cerco i passi sul server dei colleghi…", the
  bar still with its shine, at the end of the download band;
- `{ type: "downloadingSharedAnalysis", downloadedBytes, totalBytes }`: "Scarico i passi studiati
  da un collega". When it ends the bar goes to the end and the lobby comes, as for a library dance.

A miss goes on to the pose models with no message. `PreparedChoreography` gains
`analysisOrigin: "store" | "colleagues" | "extracted"`. The lobby then says once, in its
description band: "Passi scaricati dal server dei colleghi: controlla chi seguiamo", since the
choice of the reference dancer is still the teacher's. A community tile is a **short load** from
the start ("Carico il ballo dai colleghi…"), since its analysis is expected to be there.

### 4. The community library

**The switch.** The library's title band gets two tabs, **"I miei balli"** and **"Dai
colleghi"**, left of the search field. They work as the settings tabs do (ADR 0022): one
navigation stop, ← and → on it switch, a click switches. The grid's top row reaches them with ↑,
as it reaches the search field today (ADR 0024). On a gamepad the **triggers** (6, 7, free in
ADR 0026) switch between them anywhere on the home screen, since the shoulder buttons already
flip the pages. With a gamepad the prompt bar shows the triggers' glyphs with "Balli". A
presentation remote reaches them with the arrows.

**States.**

- No access key on this computer: the tabs are not shown. The home screen is as today.
- An access key, the server unreachable: the "Dai colleghi" grid shows one sentence in place of
  the tiles, "Non riesco a raggiungere il server dei colleghi. I tuoi balli funzionano come
  sempre.", and "Riprova". No error code.
- The key refused (`401`): "Il codice di questo computer non è più valido. Chiedi un nuovo codice
  e inseriscilo dal menu → Server dei colleghi."
- Nothing shared yet for this profile: "Nessun ballo condiviso dai colleghi per questa versione
  del gioco."

**A community tile** is the library tile of ADR 0024: the published thumbnail (fetched as above),
else an empty frame; the length on the picture's corner; the title on two lines. A video already
in this computer's library has a **"Già tuo"** mark in the corner where "Pronto" goes; its
"Pronto" mark wins when its video is cached. The facts band under the grid says "Condiviso il 12
dicembre · scaricato 5 volte". Enter, Space or a click prepares its address, as a library entry
does (ADR 0008, item 5): the store wins when the video is already in "I miei balli", otherwise the
server's analysis is used. Once prepared it is in "I miei balli" like any other video.

**Paging and search.** The grid asks the server for one page of 8 (the 4 × 2 grid) and the next one
ahead. The order is the most recently shared first, ties going to the key. The same search field
filters the community list on the server: from 2 characters, 300 ms after the last key, matching
the title without case or accents.

**No personal attribution.** A tile never says who shared it. Under GDPR a teacher's name next to
a title would tell colleagues which videos that teacher used with their class, for no need of the
game (data minimisation, art. 5(1)(c)). The server keeps the uploader's key id for moderation
only, never in the API. The download count is one number per analysis, not a record of who
downloaded it.

**Moderation.** The product owner hides or deletes an entry with the admin command. A cheap
**"Segnala un problema"** goes into the tile's options menu (O, the left face button), with three
reasons: "Non è il video giusto", "I passi non corrispondono", "Non è un ballo". The server
counts the reports, one per access key and analysis, and never hides anything by itself: the
product owner sees the reported entries in the admin command and decides. It is its own issue,
after the rest.

### 5. Trust and identity

**One access key per teacher**, made and revoked by the product owner with the server's admin
command. No accounts, no passwords, no e-mail addresses.

- The key is 26 random symbols in Crockford's base 32 (130 bits) plus a check symbol, written in
  groups for reading aloud: `BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q`. Case, spaces and dashes do not
, `=` and `U`. The key always starts with
  `BCM` (not counted among the 26), and the client sends it in the grouped form above.
- The server keeps only the SHA-256 of each key, with a **label** the product owner chooses (a
  first name or initials), the day it was made, the day it was revoked, and the month it was last
  used (to find forgotten keys).
- The admin command prints the **server invitation** once, as one line:
  `https://ballaconme.<ip-with-dashes>.sslip.io/#BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q`. The key is
  in the fragment, which a browser never sends: opening the line by mistake shows the server's one
  static page, in Italian, which says to paste the line into the game.

**Entering it.** The game menu (ADR 0027) gains **"Server dei colleghi"**, right after "Libera spazio".
Its game dialog shows the state ("Non collegato", "Collegato come Anna", "Non raggiungibile
adesso") and:

- **"Inserisci il codice"**: a text field. A paste anywhere in the dialog goes into it, as on the
  home screen. Typing works too; a gamepad cannot type, so the dialog says a keyboard is needed
  once. Enter checks it: the engine calls `GET /v1/status` and answers with the key's label.
  Errors are told plainly ("Il codice non è completo", "Il server non riconosce questo codice",
  "Non riesco a raggiungere il server").
- **"Condividi i passi studiati ◀ Sì ▶"**, a cycler, on by default.
- **"Scollega questo computer"**, after an in-dialog question with "No" selected. It deletes the
  key and the sharing queue.

Back, Escape and Backspace close the dialog, as in every game dialog (ADR 0021).

**Where the key lives.** In the engine, never in the UI: the file
`colleagues-server.json` in the app's local data folder (`%LOCALAPPDATA%\io.github.physio.ballaconme`),
written through a temporary file and a rename, readable by the Windows user only (the folder's
default ACL). It holds the host, the key, the label and the sharing switch. The UI receives the
host, the label and the switch, never the key. The key is never logged and never in the repository.
Uninstalling with "delete the app data" removes it. Encrypting it with DPAPI would not stop someone
using the same Windows account, and a stolen key only reaches the pose data of the cache: revoking
it is the remedy.

**Validation of an upload on the server**, in this order, each failure with its status:

1. A known, unrevoked key (`401`), within the rate limits (`429`).
2. The address's key is 64 lowercase hexadecimal digits (`404`).
3. `Content-Type: application/vnd.ballaconme.analysis+json`, `Content-Encoding: gzip` (`415`), a
   `Content-Length` (`411`) of at most 16 MiB (`413`).
4. Not stored yet (`412`), checked before the body is read.
5. The body decompresses within 64 MiB (`413`) into JSON (`400`).
6. `analysis_format` known (`422 unsupportedFormat`); the key recomputed from `profile` and
   `video_source` equals the address (`422 keyMismatch`); a YouTube source (`422 notShareable`).
7. `cast` decodes with `storage::format` into a domain `Cast` that keeps every invariant, for the
   same source and sampling rate (`422 invalidCast`); no choice of the teacher
   (`422 teacherChoices`); a valid video title (`422 invalidTitle`); at most 2 hours.
8. Room left within the disk quota (`507`).

Only one upload is checked at a time; another waits up to 10 s, then gets `503` with
`Retry-After: 30`. This bounds the memory.

**The client checks a download like a local file**, and more: the size limits, the SHA-256 of the
bytes against the `ETag`, the JSON, the key recomputed, the cast's invariants (`storage::format`),
no choice of the teacher, and the fit with the local copy. Anything wrong is a miss, studied locally.

**Poisoning.** A teacher's key could upload a wrong but valid analysis. The mitigations:

- only invited teachers hold keys, and each upload is attributed to its key, for the product
  owner only;
- **the first upload wins**: `PUT` uses `If-None-Match: *`, and no key can replace an analysis.
  An analysis is replaced only after the product owner deletes it;
- the admin command deletes one analysis, or every analysis a key uploaded, and revoking a key
  can do both at once;
- the client checks the fit with its own copy of the video, and the teacher still chooses the
  reference dancer and can re-analyse locally at any time;
- "Segnala un problema" points the product owner to a bad entry.

**Rate limits**, per key, in memory: 20 uploads an hour and 100 a day, 300 analysis downloads an
hour, 600 list pages an hour, 20 reports a day. Ten failed authentications a minute from one
address give `429` for a minute; the address is held in memory for at most an hour, never written.

### 6. Protocol

HTTPS only, JSON or gzip bodies, version in the path (`/v1`). Every request but `GET /` and
`GET /robots.txt` needs `Authorization: Bearer <access key>`. Errors are
`application/problem+json` (RFC 9457) with a stable `code`. Every response carries
`Cache-Control: no-store` and `X-Robots-Tag: noindex`. There is no `DELETE` and no admin endpoint:
administration is a command on the server.

| Method and path | Answer |
|---|---|
| `GET /` | `200`, one static Italian page: what the server is, and to paste the line into the game |
| `GET /robots.txt` | `200`, `Disallow: /` |
| `GET /v1/status` | `200 {"label": "Anna", "server": "0.1.0", "max_compressed_bytes": 16777216, "max_bytes": 67108864}`; `401` |
| `HEAD /v1/analyses/{key}` | `200` with `ETag`, `Content-Length`; `404` |
| `GET /v1/analyses/{key}` | `200` the stored gzip bytes, `Content-Encoding: gzip`, `ETag: "sha256-<hex>"`; `404` |
| `PUT /v1/analyses/{key}` | `201` with `ETag` and `Location`; `412` already stored; `400`, `401`, `411`, `413`, `415`, `422`, `429`, `503`, `507` |
| `GET /v1/analyses?profile=&q=&page=&per_page=` | `200` one page of the community library; `400` |
| `POST /v1/analyses/{key}/reports` | `204`, also when this key already reported it; `404`; `422` unknown reason |

- **Idempotency.** `PUT` is idempotent by design: the key names the content, and
  `If-None-Match: *` makes a repeated upload a harmless `412`. The `ETag` is the SHA-256 of the
  stored bytes, which the client checks. The client may send `Content-Digest` (RFC 9530); the
  server checks it when present.
- **The list.** `profile` (64 hexadecimal digits) is required: entries of other profiles are
  never listed, since this app could not use them. `page` from 1, `per_page` from 1 to 48 (8 by
  default). Hidden entries are never listed or served.

```http
GET /v1/analyses?profile=9a41…&q=kids&page=1&per_page=8 HTTP/1.1
Host: ballaconme.<ip-with-dashes>.sslip.io
Authorization: Bearer BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q

HTTP/1.1 200 OK
Content-Type: application/json

{
  "page": 1, "per_page": 8, "total": 1,
  "entries": [
    { "key": "3f1c0b…", "video_source": "youtube:cK-nxKOJUY8", "title": "Kids group dance",
      "duration_secs": 180.0, "shared_on": "2026-12-12", "downloads": 5 }
  ]
}
```

```http
PUT /v1/analyses/3f1c0b… HTTP/1.1
Host: ballaconme.<ip-with-dashes>.sslip.io
Authorization: Bearer BCM1-7K3MQ-9XD2P-WHT4R-VN8BZ-6YC0F-Q
Content-Type: application/vnd.ballaconme.analysis+json
Content-Encoding: gzip
Content-Length: 1932744
If-None-Match: *

<gzip bytes>

HTTP/1.1 201 Created
ETag: "sha256-5b2e…"
Location: /v1/analyses/3f1c0b…
```

```http
HTTP/1.1 422 Unprocessable Content
Content-Type: application/problem+json

{ "type": "about:blank", "title": "The analysis is not valid", "status": 422,
  "code": "keyMismatch", "detail": "the key does not match the profile and the source" }
```

A later `v2` would be served next to `v1` for as long as installed apps use it. A new
`analysis_format` or cast format needs a server that knows it: the server is updated before the
app that writes it is released, and an older server answers `422 unsupportedFormat`, which the app
keeps local.

### 7. Server implementation

- **A new binary crate, `apps/server`** (package `server`, binary `ballaconme-server`), in the
  workspace, with a library part for its tests. axum 0.8 on tokio (two worker threads),
  `rusqlite` with its bundled SQLite, `flate2`, and the workspace's `choreography`, `body` and
  `storage` crates, so that uploads are checked by the same domain invariants and codec as the
  local store.
- **Storage: immutable files plus a SQLite index.** Each analysis is its gzip file,
  `data/analyses/<first two digits>/<key>.json.gz`, written to a temporary file, synced and
  renamed. `data/index.sqlite3` (WAL) holds:
  - `access_keys`: id, label, SHA-256 of the key, made on, revoked on, last used (month);
  - `analyses`: key, profile id, video source id, title, title folded for search, duration, bytes,
    SHA-256, uploaded by (key id), shared on (day), downloads, hidden;
  - `reports`: analysis key, key id, reason, day.

  Files only would need a scan of every file for each page of the community library, a search, a
  revocation or a count. SQLite is one file, needs no other service and little memory. At start
  the server deletes temporary files and files without an index row.
- **Admin command**, the same binary, run with `docker compose exec server ballaconme-server …`:
  `keys add <label>` (prints the invitation once), `keys list`, `keys revoke <id> [--delete-uploads]`,
  `keys forget <id>` (erases the label), `analyses list [--reported] [--key <id>]`,
  `analyses hide|show|delete <key>`, `backup <folder>`, `stats`.
- **The client port** in `choreography`:

  ```rust
  pub trait SharedAnalyses {
      fn find(&self, key: &AnalysisKey, cancellation: &Cancellation)
          -> Result<Option<SharedAnalysis>, SharedAnalysesError>;
      fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError>;
      fn browse(&self, profile: &AnalysisProfile, query: &CommunityQuery)
          -> Result<CommunityPage, SharedAnalysesError>;
  }
  ```

  `Shared` is `Stored` or `AlreadyThere`. `SharedAnalysesError` tells `Unreachable`,
  `KeyRefused`, `Refused(code)` and `Invalid(detail)` apart. The value objects `AnalysisProfile`,
  `AnalysisKey`, `SharedAnalysis`, `CommunityEntry`, `CommunityQuery` and `CommunityPage` are
  pure and validated on construction. The use cases `obtain_cast` (with the server step),
  `share_analysis` and `community_library` (which marks the entries already in the store) live
  next to the store's.
- **The HTTP adapter**, a new crate `crates/adapters/sharing`: `HttpSharedAnalyses` on `ureq` 3
  with `native-tls` (the Windows certificate store, as `media` already does), gzip, the size caps,
  the cool-down, and the `ServerAccess` file and the sharing queue. The engine reaches it through
  `EnginePorts`; tests and the demo use a fake.
- **Tests.**
  - The use cases with a fake port in `choreography::test_support`: hit, miss, server down,
    refused key, incompatible profile, corrupted document, an analysis that does not fit the
    local copy, a re-analysis that never asks.
  - The adapter against the real server started in-process on `127.0.0.1:0` with a temporary
    folder (the `server` crate as a dev-dependency), plus a raw TCP listener that stalls, cuts
    the connection or answers garbage, for the timeouts and the caps.
  - The server's router through `tower::ServiceExt::oneshot`: every status of the table, the
    validation order, the rate limits, the quota, the first upload winning, hidden entries.

### 8. Hosting

**The machine.** The product owner's Oracle Cloud virtual machine in Milan: x86-64, 1/8 OCPU,
1 GB of memory and 2 GB of swap, 43 GB free, Docker installed, an MQTT broker on port 8883, a
reserved public address, no domain name.

**HTTPS without a domain: a wildcard-DNS name and Caddy.** The server is reached as
`ballaconme.<ip-with-dashes>.sslip.io`. sslip.io answers every such name with the address written in
it. Caddy gets a Let's Encrypt certificate for it automatically (HTTP-01 on port 80 or TLS-ALPN-01
on 443), renews it, and falls back to ZeroSSL when Let's Encrypt refuses. The app sees an
ordinary, publicly trusted certificate.

The options compared:

| Option | For | Against |
|---|---|---|
| **sslip.io name + Caddy** (chosen) | No purchase; ordinary 90-day certificates; Caddy does everything | Depends on sslip.io's DNS; Let's Encrypt's limit of 50 new certificates a week per registered domain is shared with every sslip.io user (sslip.io is not on the Public Suffix List), so the first issuance may have to wait or go to ZeroSSL, while renewals are exempt; a school filter may block wildcard-DNS names |
| nip.io name | The same, another provider | The same risks; a fallback name if sslip.io goes away |
| Let's Encrypt **IP address certificate** | No DNS at all | Generally available since January 2026 but only as 6-day certificates: a renewal failing for a few days breaks the server; Caddy's support is recent |
| Self-signed CA pinned in the app | No third party | The app must carry and rotate the CA; the browser page warns; a lost CA key means a new app release |
| A domain (about €10 a year) | The most robust; one address for ever | A purchase and a yearly renewal |

**Risks and the fallback.** If sslip.io stops resolving, the app finds the server unreachable and
works as without it. The product owner then switches to an IP address certificate (Caddy's
`issuer acme { profile shortlived }`) or a nip.io name, and sends every teacher a new invitation,
since the host is in it. If a school's filter blocks sslip.io, that school cannot use the server
until there is a domain. Both are reasons to buy a domain later (decision 7).

**Deployment: Docker Compose** in `deploy/server/` of the repository, with placeholders only:

- `compose.yaml`: `caddy` (official image, ports 80 and 443, `mem_limit: 128m`) and `server`
  (`ghcr.io/physio/ballaconme-server:<version>`, no published port, `mem_limit: 384m`, a volume for
  `data/`), both `restart: unless-stopped`, the `json-file` log driver with 10 MB × 3 files;
- `Caddyfile`: the host from an environment variable, `request_body { max_size 17MB }`,
  `reverse_proxy server:8080`, and no `log` directive, so Caddy writes no access log;
- `.env.example` with `SERVER_HOST=ballaconme.<ip-with-dashes>.sslip.io`. The real `.env` stays on
  the machine.

**The image** is built by GitHub Actions on a `server-v*` tag from a multi-stage Dockerfile
(`rust:1-bookworm` to build, `gcr.io/distroless/cc-debian12` to run, so the glibc matches) and
pushed to the GitHub Container Registry. The virtual machine never compiles Rust: 1/8 of a CPU and
1 GB would take hours or run out of memory. The image holds no secret.

**Opening the ports.** Oracle's Ubuntu images block incoming traffic twice:

1. the subnet's security list (or network security group): ingress TCP 80 and 443 from
   `0.0.0.0/0`;
2. the machine's own `iptables`, whose `INPUT` chain ends in a `REJECT`: insert `ACCEPT` rules for
   80 and 443 before it, as was done for 8883, and save them (`netfilter-persistent save`).

**Memory budget** (1 GB): the system about 250 MB, the MQTT broker about 10 MB, Caddy about 40 MB
(limit 128 MB), the server about 20 MB idle and at most about 250 MB while it checks the one
upload it allows at a time (limit 384 MB). The swap absorbs a peak.

**Disk.** A quota of 20 GB for analyses (`507` beyond it), about 10 000 videos at 2 MB each.

**Backups.** A nightly systemd timer runs `ballaconme-server backup` (SQLite's online backup of
the index and a copy of the new analysis files) into a folder on the machine, keeping 7 days, and
copies the index off the machine weekly (the product owner's PC, or Oracle's free object storage).
The index matters most: losing it means new invitations for everyone. Lost analyses only cost a
re-study.

**Logs** go to standard output and the Docker log files: the time, the route template, the status
and the duration. Never an IP address, a key, a key id, a label or a title. Caddy keeps no access
log.

**Updates.** `docker compose pull && docker compose up -d` with the new tag; Caddy renews the
certificate by itself; Ubuntu's unattended upgrades stay on. `docs/server.md` is the runbook.

**Availability.** Oracle may reclaim an idle free machine; the keepalive timer already on it stays.
The server is optional: an outage costs the teachers the study time and nothing else.

### 9. GDPR and school notes

- **Personal data on the server**: the access keys' labels (a first name or initials chosen by
  the product owner), the day each key was made and revoked, the month it was last used, which key
  uploaded which analysis and which key reported it. Nothing about students: no names, no images,
  no scores, no rounds, no device or location data.
- **IP addresses** are held in memory only, for the rate limits, for at most an hour. They are
  never written: no access log in Caddy, none in the server.
- **Where**: Oracle Cloud's Milan region, in the EU.
- **Who**: the product owner runs the server for invited colleagues. They answer for it and are
  the contact for access and erasure. `keys forget` erases a label; `keys revoke
  --delete-uploads` removes a teacher's analyses too.
- **Retention**: analyses until deleted; a revoked key's label until the product owner forgets
  it, at the latest a year after the revocation.
- **What to tell teachers**, in a short Italian note with the invitation (also in
  `docs/guida-rapida.md`): the server keeps the studied steps of videos (poses as numbers, the
  title and the length), never videos, pictures, students' data or camera images; sharing is on
  by default and can be turned off; colleagues never see who shared what; the label and how to be
  forgotten; it is optional and the game works without it.

### 10. Later features on the same server

#60 (challenges) and #72 (practice at home) will add their own `/v1` resources and their own
ADRs. They reuse the host, the TLS, the access keys of teachers, the deployment and the
admin command. Students in #72 will need class codes, not access keys: a student's app never holds
a teacher's key.

## Consequences

- Positive: a video studied once by any invited teacher is ready on every other computer after
  its download; the pose models are not even loaded.
- Positive: teachers browse what colleagues prepared, without pasting addresses.
- Positive: without a key, or offline, nothing changes. With a slow or blocked server, a
  preparation waits at most a few seconds once per 10 minutes.
- Positive: nothing about students can reach the server: only the extraction's output, the title
  and the teacher's key ever leave the computer.
- Negative: a new analysis revision or pose model starts an empty community library for that
  version of the app.
- Negative: a new cast format needs the server updated before the app.
- Negative: a shared analysis is only as good as the computer and app that made it; a bad one is
  found by a teacher, not by the server.
- Negative: one more thing to run: certificates, backups, updates, keys. The runbook keeps it to a
  few commands.
- Risk: sslip.io and Let's Encrypt are outside the project's control; a school filter may block
  the name. The game survives; the fallback costs new invitations.
- The content rule grows: pose analyses and titles of third-party videos are shared among invited
  teachers on a private server (decision 1).

## Alternatives considered

- **Exporting and importing an analysis file** (USB stick, shared folder, e-mail). No server, but
  manual, no browsing, and colleagues in other schools rarely share a folder. The document format
  above allows it later as a complement.
- **A public CDN or a public bucket.** Simple to serve, but anyone could list and fetch analyses
  of third-party videos: against the content rule.
- **GitHub as storage** (a repository, releases or gists). A public repository breaks the
  content rule; a private one needs a GitHub account and a token with write access for every
  teacher, a token that also reaches code; anonymous API limits fail behind a school's shared
  address.
- **Object storage with signed addresses.** No listing or search, and something must still hand
  out the signatures. It may become the server's storage back end later.
- **No server, analyses found on the school network.** Works only inside one school.
- **Titles left on the computers.** Smaller data on the server, but the community library could
  not show or search anything; superseded by the product owner's request.

## Decisions of the product owner (2026-12-29)

1. **Content rule extended:** pose analyses and the titles of third-party videos may be shared
   among invited teachers on this private server, never public. The project's constraints record
   it, as for the playback cache (#137).
2. **Sharing is on by default** once a key is entered, with the "Condividi i passi studiati"
   switch to turn it off.
3. **Only YouTube videos** are shared; other addresses stay on the computer.
4. **Key labels are initials** with the school (e.g. "MG – Liceo X"), never full names.
5. **Community tiles show "scaricato N volte".**
6. **A new analysis revision starts a fresh shared set**; older analyses stay for older versions.
7. **sslip.io now**, a domain maybe later. The sslip.io name is tested from one school's network
   before inviting teachers.
8. **"Segnala un problema" comes later**, not in the first version (the optional issue stays open).
9. **The limits stand:** 16 MiB compressed, 64 MiB decompressed, videos of at most 2 hours, 20 GB
   of analyses.
10. **The weekly copy of the index goes to the product owner's PC**, fetched automatically.
11. **Seeing and deleting one's own uploads in the app comes later**; the admin command is enough
    for the first version.

## Implementation plan

Each item is an issue in milestone *M5 - Leaderboards and challenges*, after this ADR is accepted.
The server and its deployment need a new label, `ctx: server`; the other items use existing
labels.

- [ ] **Shared analyses in the domain** (`type: feature`, `ctx: choreography`)
  - [ ] `AnalysisProfile`, `AnalysisKey` (canonical text and SHA-256), `ANALYSIS_REVISION`,
        `SharedAnalysis::of_extraction`, the fit with the local copy, `CommunityEntry`,
        `CommunityQuery`, `CommunityPage`, with tests (best, worst and edge cases)
  - [ ] The `SharedAnalyses` port; `obtain_cast` with the server step; `share_analysis`;
        `community_library`; a fake port in `test_support`
  - [ ] The analysis document in `storage::format` (encode and decode, teacher fields refused)
  - [ ] `docs/domain.md` updated
- [ ] **The server** (`type: feature`, `ctx: server`)
  - [ ] `apps/server` with axum, the API of section 6, the validation order, problem details
  - [ ] Files plus the SQLite index; start-up clean-up; the quota; rate limits in memory
  - [ ] The admin command (`keys`, `analyses`, `backup`, `stats`) and the invitation line
  - [ ] Router tests for every status; no IP, key or title in any log line (tested)
- [ ] **The client adapter and the app flow** (`type: feature`, `ctx: choreography`)
  - [ ] `crates/adapters/sharing`: ureq with native-tls, gzip with caps, timeouts, cool-down,
        `ServerAccess` file, sharing queue; tests against the in-process server and a misbehaving
        listener (hit, miss, upload, already there, server down, stalls, refused key,
        incompatible or corrupted analysis)
  - [ ] Engine: the server step in preparation, the upload after an extraction, the queue at
        start; re-analysis never asks
  - [ ] IPC (additive): `get_colleagues_server`, `connect_colleagues_server`,
        `disconnect_colleagues_server`, `set_analysis_sharing`, the two progress events,
        `PreparedChoreography.analysisOrigin`; `docs/ipc.md`
  - [ ] UI: the game menu's "Server dei colleghi" dialog, the loading phases, the lobby's note;
        Vitest tests; the demo engine pretends a server (`?demo&colleagues=on|offline|refused`)
- [ ] **The community library** (`type: feature`, `ctx: ui`)
  - [ ] IPC: `list_community_dances`, `load_community_thumbnail` (in memory only)
  - [ ] UI: the two tabs, triggers on a gamepad, paging by 8, the server-side search, the "Già
        tuo" mark, the facts band, the states (no key, unreachable, refused, empty); no page
        scrolls at 1280×720 to 1920×1080
- [ ] **Deployment on the VM** (`type: chore`, `ctx: server`)
  - [ ] Dockerfile, the image workflow on `server-v*` tags, `deploy/server/` (Compose, Caddyfile,
        `.env.example`) with placeholders only
  - [ ] `docs/server.md`: ports in the security list and iptables, first start, the certificate
        check, keys, backups, updates, the fallback to an IP address certificate
  - [ ] Done on the VM: the invitation works from a school network and from the dev laptop
- [ ] **Docs for teachers** (`type: docs`, `ctx: choreography`)
  - [ ] The Italian privacy note and the "Server dei colleghi" section in `docs/guida-rapida.md`
  - [ ] The project's content constraint updated (decision 1)
- [ ] **Report a problem** (optional, `type: feature`, `ctx: choreography`)
  - [ ] `POST /v1/analyses/{key}/reports`, "Segnala un problema" in the tile's options menu,
        `analyses list --reported`

## Implementation notes

The domain part (#153) follows the decision, with these details settled in the code:

- **Canonical text.** Every line ends with a line feed, the last one too; `sampling_fps` is the
  shortest decimal that reads back as the same number, without an exponent (`10`, `12.5`). The
  example of section 2 has the key `6f647b24…118ee4f` and the profile id `1daca7a9…fad012d3`,
  pinned by a test. Only `youtube:` ids have a key: `AnalysisProfile::key_of` refuses another,
  so a document of a `url:` source is `notShareable` before its key is compared.
- **The guard** of `SharedAnalysis::of_extraction` also refuses a reference dancer other than the
  proposed candidate and a reference mirroring other than the default, and a cast without a
  video title (the community library needs one), sampled at another rate than its profile, over
  2 hours or with more than 6 candidates. Each candidate has at most one pose a frame, so 6
  candidates also keep a frame within the 24 people of the reference preset.
- **The server step of `obtain_cast`** is an optional `ColleaguesLookup` (the port, this app's
  profile, the local copy's duration, the time to date the cast with, the cancellation), so the
  app keeps one code path: until #155 it passes none. An analysis that does not fit is kept among
  the problems as `SharedAnalysesError::Invalid`. `ObtainedCast` tells its `origin` (store,
  colleagues, extracted) and gives the `extraction`, the cast as extracted, for sharing: for a
  re-analysis, before the teacher's choices were carried over.
- **`community_library`** takes the video source ids of the choreography library rather than the
  store, so that a page never reads every stored cast.
- **The document** also refuses `video_title` and `extracted_at` inside `cast` (`invalidCast`),
  and a `null` teacher field counts as absent. Besides the codes of section 5,
  `AnalysisDocumentError::code` gives `tooLarge` (413) and `malformed` (400).

The client part (#155) follows the decision, with these details settled in the code:

- **The access key's check symbol** is defined in section 5. The example key of the first version
  of this ADR ended in `J`, which does not check; it ends in `Q` now.
- **The invitation** is `https://<host>[:port][/]#<key>`; `http://` is accepted for a loopback
  address only (tests, a server on the same computer). The `ServerAccess` file
  (`colleagues-server.json` in the app's local data) keeps the server's base address, the key,
  its label and the sharing switch; the key never reaches the UI, a response, an event or a log.
- **Timeouts.** Connecting 3 s, the response headers 5 s, a stalled body 10 s, a whole download
  30 s; an upload has 60 s. After a lookup fails for the network, a damaged or mismatching
  document or a refused key, the computer does not ask the server for 10 minutes (the
  **cool-down**); a refusal of one analysis (`4xx` with a problem) is no failure of the server,
  and a cancelled preparation leaves no cool-down. Connecting ignores it and a success ends it.
- **Status codes.** `401` is a refused key; `408`, `429` and `5xx` an unreachable server; another
  `4xx` a refusal of the analysis (its problem `code`). A download checks the `ETag`
  (`"sha256-<hex>"`) against the bytes, the 16 MiB limit while reading, then decodes it with
  `storage` and checks its key.
- **Uploading.** `HEAD` first (`200`: already there), then `PUT` with `If-None-Match: *`; `201`
  is stored, `412` already there. It runs on its own thread after the preparation answered. A
  failure keeps the analysis in the **sharing queue** (`sharing/queue` in the local data, at most
  20 analyses and 14 days, the oldest dropped first), sent again at start, after every
  preparation, after connecting and when sharing is turned on; an analysis the server refuses is
  dropped from the queue, and a failure stops the round of sending until the next one.

## References

- Issues #71, #60, #72; ADR 0002, 0005, 0008, 0013, 0016, 0021, 0022, 0024, 0026, 0027, 0028,
  0029, 0030, 0031.
- Let's Encrypt, six-day and IP address certificates generally available:
  https://letsencrypt.org/2026/01/15/6day-and-ip-general-availability.html
- Let's Encrypt rate limits: https://letsencrypt.org/docs/rate-limits/
- sslip.io: https://sslip.io/
- Caddy automatic HTTPS: https://caddyserver.com/docs/automatic-https
- RFC 9457 (problem details), RFC 9530 (digest fields), Crockford's base 32:
  https://www.crockford.com/base32.html
