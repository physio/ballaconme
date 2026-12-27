# ADR 0029 — A per-user Windows installer that ships ffmpeg, yt-dlp and the pose models

- **Status:** Accepted. Supersedes item 6 of [ADR 0002](0002-pose-estimation-pipeline.md) ("downloaded on first run"): the installer now ships the pose models, and downloading them on first use is the fallback.
- **Date:** 2026-12-26

## Context

The PE teacher installs the game on a school laptop: Windows 10 or 11, often without
administrator rights, often behind a school proxy, sometimes offline in the gym. Until now a
developer had to install yt-dlp and ffmpeg with winget, and the app downloaded three pose models
(about 46 MB) on first use. The teacher needs one file to double-click, and a game that works
offline once a video is downloaded.

What the app needs at run time, besides its own executable:

- **yt-dlp**, **ffmpeg** and **ffprobe**, run as separate processes (`src-tauri/src/tools.rs`).
- The three **pose models** (RTMPose-s, YOLOX-nano, YOLOX-tiny), ONNX exports published by
  OpenMMLab under MMPose's Apache-2.0 licence.
- **DirectML.dll**: the prebuilt ONNX Runtime library the `ort` crate links imports it (by
  ordinal), even though the app runs the models on the CPU (ADR 0002). Without it next to the
  executable, Windows falls back to the system copy, which older Windows 10 builds lack or ship
  in an older version.
- The **Visual C++ runtime** (`msvcp140.dll` and friends), also imported by ONNX Runtime, and
  missing on a clean Windows installation.
- **WebView2**, built into Windows 11 and installed on Windows 10 by Windows Update since 2021.

yt-dlp breaks whenever a video site changes, sometimes weekly. A copy frozen in the installer
would stop working long before the next release of the game.

## Decision

1. **NSIS installer, per user.** `tauri build` with `apps/desktop/src-tauri/tauri.bundle.conf.json`
   builds `Ballaconme_<version>_x64-setup.exe`, with `installMode: currentUser`: it installs
   `Ballaconme.exe` into `%LOCALAPPDATA%\Ballaconme`, writes only to `HKCU`, runs `asInvoker`
   (no UAC prompt), and
   creates a Start-menu entry and an uninstaller (Settings → Apps). The installer speaks
   Italian or English, following Windows. The version comes from the Cargo workspace:
   `tauri.conf.json` no longer has its own. The plain `tauri.conf.json` keeps `bundle.active:
   false`, so development builds and the Rust CI never need the third-party files.
2. **WebView2: embedded bootstrapper** (`embedBootstrapper`, about 1.8 MB). It installs
   WebView2 per user, without administrator rights, only where it is missing, which needs the
   network once. The offline installer would add about 127 MB to every download for a case
   (Windows 10 without Windows Update) that the school's IT can also fix with Microsoft's
   standalone WebView2 installer, which docs/install.md points to.
3. **The third-party files are fetched, never committed.** `packaging/bundle-inputs.json` pins
   each file with its URL, size and SHA-256 checksum. `scripts/fetch-bundle-inputs.ps1`
   downloads them into a cache (`target/bundle-downloads`), stops at the first checksum that
   differs, and lays them out in `apps/desktop/src-tauri/bundled/` (ignored by git) exactly as
   they are installed: `DirectML.dll` next to the executable, `tools/`, `models/`,
   `licenses/`, `THIRD_PARTY_NOTICES.txt` and the app's `LICENSE.txt`. The bundle maps
   that folder to the installation folder (`"resources": { "bundled/": "" }`). Tests check
   that the pinned models are the ones `media::ModelArchive` knows, and that the pinned yt-dlp
   version is the one the app compares updates with.
4. **ffmpeg: the LGPL shared build** of BtbN/FFmpeg-Builds (release branch 9.1, a month-end
   autobuild, which that project keeps for about two years where it deletes daily builds after
   two weeks). It decodes everything the app needs (H.264, VP9, AV1 through dav1d, WebP and
   the image encoders for thumbnails and snapshots) and contains nothing GPL-only. The shared
   build ships `ffmpeg.exe` and `ffprobe.exe` once with their libraries instead of two 90 MB
   static executables, and keeps the LGPL libraries replaceable.
5. **yt-dlp: the official Windows executable.** yt-dlp itself is under the Unlicense, but the
   executable bundles GPL-3.0-or-later components and is GPL-3.0-or-later as a whole. The app
   only runs it as a separate program, so the MIT licence of the app is unaffected (mere
   aggregation); what the GPL and LGPL require is met by shipping their licence texts and
   notices, and by publishing the corresponding source archives (yt-dlp's source release, the
   FFmpeg commit and the BtbN build scripts that pin every library) next to the installer in
   every GitHub release.
6. **The pose models ship in the installer** (`models/<name>/end2end.onnx`, about 46 MB).
   Their publisher releases them under Apache-2.0, which allows unmodified redistribution
   with the licence and a notice. Their training data carry their own terms
   (the YOLOX detectors were trained on Human-Art, released for non-commercial use);
   Ballaconme is free and non-commercial, and THIRD_PARTY_NOTICES.txt says so for anyone who
   redistributes. `ModelStore::with_shipped_models` takes a model from the installation folder
   first, when it has the expected size, and never writes there; without it (a development
   build, a damaged installation), the existing download with its SHA-256 check remains.
7. **DirectML.dll and the Visual C++ runtime ship next to the executable.** DirectML comes
   from the pinned `Microsoft.AI.DirectML` 1.15.4 package, checked to be byte for byte the
   copy `ort` links against; its licence allows redistribution inside Windows applications.
   The Visual C++ runtime is added by Tauri (`bundleVCRuntime`) from the build machine's
   Visual Studio, as its licence for distributable code allows.
8. **yt-dlp updates itself into the user's folder, on demand.** When a download fails with an
   unexplained error or a refusal (`may_be_fixed_by_an_update`), the first time in a run of
   the app, `media::YtDlpUpdater` copies the yt-dlp in use into
   `<app local data>/tools/staging`, runs `yt-dlp --update` on the copy (yt-dlp downloads the
   latest stable release from its official repository, checks it against the release's
   SHA-256 sums, and honours the project's update locks for old systems), reads the new
   version and, when it is newer, renames the staging folder to `<app local data>/tools/<version>`
   in one step; the download is then tried once more with it. Offline, or when nothing newer
   exists, the first error is reported as before: the game never waits on the update again in
   that run. From then on the newest updated copy is run instead of the shipped one, unless a
   later installation ships a newer yt-dlp (`SHIPPED_YT_DLP_VERSION`). The installation folder
   is never written, and uninstalling with "delete the app data" removes the updated copies.
9. **Releases are built by GitHub Actions.** `.github/workflows/installer.yml` builds the
   installer on `v*` tags, on manual dispatch and on pull requests that change the packaging.
   On a tag it first checks that the tag is the workspace version, then creates a **draft**
   release for it with the installer, the source archives and generated release notes, which
   a maintainer publishes by hand (docs/releasing.md). It prepares the in-app updater of a
   later issue: when the repository has the secrets `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, it adds `tauri.updater.conf.json`
   (`createUpdaterArtifacts`), and attaches the installer's `.sig` and a `latest.json` in the
   static manifest format of the Tauri updater; without them it builds the same installer
   without updater artifacts. The app does not contain the updater plugin yet (it does since
   ADR 0031, which also writes the tag's message as the manifest's notes).
10. **No code signing for now.** The installer is unsigned, so Windows SmartScreen shows
    "Windows protected your PC" for a new download: *More info* → *Run anyway*.
    docs/install.md explains it for the teacher's guide (#30). Signing can be added later
    with a certificate (for example through Azure Trusted Signing or a free open-source
    signing service) via `bundle.windows.signCommand` or `certificateThumbprint`, without
    changing anything else.

## Consequences

- Positive: one double-click, no administrator rights, no winget, and the game works offline
  as soon as it is installed: models, tools and runtime are all in the installer.
- Positive: every third-party byte is pinned by checksum, and the licence obligations of the
  shipped programs are met in the installer and in each release.
- Positive: a broken yt-dlp repairs itself the first time it fails, without a new release of
  the game and without writing to the installation.
- Negative: the installer is large (130 MiB, from 239 MB of third-party files), mostly
  ffmpeg's libraries (159 MB uncompressed), yt-dlp (24 MB, already compressed) and the models.
- Negative: the first failing download of a run takes a few seconds longer while yt-dlp
  checks for an update; the preparation screen shows no separate step for it.
- Negative: SmartScreen warns about every new release until the installer is signed and
  builds a reputation.
- Risk: the DirectML package must follow the `ort` version. The fetch script refuses a DLL
  whose checksum is not the pinned one, which must be the DLL `ort` copies into
  `target/<profile>`; updating `ort` means updating the pin (docs/releasing.md).
- Risk: the school's network may block GitHub, which both the yt-dlp update and the future
  in-app updater need. The game then keeps working with the shipped yt-dlp.

## References

- Issue #28; teacher's guide #30; field test #29.
- docs/install.md, docs/releasing.md, packaging/THIRD_PARTY_NOTICES.txt.
- Tauri: https://v2.tauri.app/distribute/windows-installer/
- yt-dlp licensing and updates: https://github.com/yt-dlp/yt-dlp#release-files
- FFmpeg licensing: https://ffmpeg.org/legal.html
