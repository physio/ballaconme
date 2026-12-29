# Ballaconme

**Dance like the dancer in the video — the webcam keeps the score.**

Ballaconme is a free, open-source dance game for school physical-education classes. The teacher
pastes the address of a video with at least one dancer, and the game studies the dancer's moves.
Then the video plays on a projector, a webcam watches the students dancing in front of it, and
the game scores every move, with feedback over the video (*Perfect*, *Good*, *OK*, *Miss*),
points and streaks.

- **Any dance video**: dance-game videos, kids' choreographies, tutorials, filmed performances.
- **1 to 4 players at a time**, each in their own column, or told apart by coloured PE bibs.
- **Several dancers in the video**: the teacher picks whom to follow, or each player follows a
  different dancer.
- **Like a mirror or as is**, per video; a start and an end to skip intros and title cards.
- **A library of prepared dances**: the moves are studied once, and a video danced in the last
  7 days starts at once, without the network.
- **Results like a party game**: medals, fun titles and a replay of each player's best move as a
  stick figure.
- **Made for the gym**: full screen, readable from a distance, driven with the keyboard, the mouse,
  a gamepad or a presentation remote.
- **Runs on a school laptop**: no dedicated graphics card, no administrator rights.
- **Italian and English.**

## Who it is for

PE teachers whose classes already dance along to videos on a projector, and who want the
students to get feedback on their moves. It is built with Italian schools and a real PE teacher;
the teacher's guide is in Italian.

## Privacy

The players are minors, so privacy is a requirement, not an option:

- **No images are stored.** Each webcam frame is turned into body poses in memory and dropped at
  once. Frames are never written to disk and never shown on screen.
- **Nothing is sent over the internet.** The game uses the network only to download the videos
  the teacher chooses, to update the video download tool when a download fails, and to check
  for (and, if the teacher says yes, download) a new version of the game. There are no accounts,
  no analytics and no telemetry.
- **Only poses and scores, only in memory.** They are gone at the end of the round. The replay of
  the best moves is drawn as stick figures from those poses and is never saved.
- **Player names are never saved.** They are optional and forgotten when the game closes.
- **What stays on the computer:** the poses of the dancers *in the videos* (the choreographies),
  the thumbnails the video sites publish, and the downloaded videos for up to 7 days (at most about
  5 GB; "Libera spazio" in the game menu deletes them).

When reporting a problem, never attach photos or videos of students.

## Download

> **Alpha.** Ballaconme is in its first alpha, given to a few teachers for testing. Expect rough
> edges, and please [tell us about them](#reporting-problems).

Download the latest version from the [Ballaconme page](https://physio.github.io/ballaconme/) (Italian), or the
installer, `Ballaconme_<version>_x64-setup.exe`, from
[GitHub Releases](https://github.com/physio/ballaconme/releases), and follow the
[installation guide](docs/install.md). The installer is not code-signed yet, so Windows
SmartScreen may warn about it: click **More info**, then **Run anyway**.

### System requirements

- Windows 10 or Windows 11, 64-bit. No dedicated graphics card is needed: the game runs on the
  CPU (it is developed on a laptop with an 11th-generation Intel Core i7 and integrated graphics).
- A webcam, built in or USB.
- A projector or a big screen, and speakers.
- An internet connection to download the game and the videos. Once a video is prepared and
  downloaded, the game runs offline.
- About 500 MB of disk space for the game, plus up to about 5 GB for the downloaded videos.

## Teacher's guide

- [Guida rapida per l'insegnante](docs/guida-rapida.md) (Italian): installing, preparing a video,
  the lobby and the settings, the round, the results, the keys, webcam and projector placement,
  privacy notes for families, known limits.
- [Installing on Windows](docs/install.md): the technical details of the installer.

## Reporting problems

Open an issue: [report a bug](https://github.com/physio/ballaconme/issues/new?template=bug_report.yml)
or [suggest an idea](https://github.com/physio/ballaconme/issues/new?template=idea.yml). The forms
are in English and Italian, and you can write in either. **Never attach photos or videos of
students.**

## Videos and content

Ballaconme ships no videos and no music, and is not affiliated with any commercial dance game or
video platform. The teacher chooses the videos, and **is responsible for using only videos they
are allowed to use in class**. The game downloads a video only to study and play it on the
teacher's computer; it never shares, exports or uploads it.

## Building from source

Ballaconme is written in Rust (the engine, a Cargo workspace) and TypeScript (the UI), in a
Tauri v2 desktop shell; it uses ONNX Runtime for pose estimation, and runs ffmpeg and yt-dlp as
separate programs.

- [Contributing](CONTRIBUTING.md): the workflow, the local checks and how to run the app in
  development.
- [Installing on Windows](docs/install.md#for-developers-building-the-installer): building the
  installer; [Releasing](docs/releasing.md): publishing a release.
- [Architecture](docs/architecture.md), [domain model](docs/domain.md),
  [IPC contract](docs/ipc.md) and the [architecture decision records](docs/adr).
- [Alpha testing](docs/alpha-testing.md): how the alpha is tested with teachers.

## Licence

Ballaconme is released under the [MIT licence](LICENSE).

The installer also ships third-party programs, libraries and models under their own licences
(yt-dlp, FFmpeg, DirectML, the Visual C++ runtime and the pose models): see
[`packaging/THIRD_PARTY_NOTICES.txt`](packaging/THIRD_PARTY_NOTICES.txt). Their source archives,
where their licences require it, are attached to every release.
