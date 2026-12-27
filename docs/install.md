# Installing Ballaconme on Windows

This page is the technical base of the teacher's guide (#30). The decisions behind it are in
[ADR 0029](adr/0029-windows-installer.md).

## What you need

- A Windows 10 or Windows 11 laptop, 64-bit. No dedicated graphics card is needed.
- No administrator rights: the game installs for the current Windows user only.
- An internet connection to download the installer and the videos. Once a video is
  downloaded and prepared, the game runs without the network while the video stays in the
  playback cache.
- A webcam (built in or USB) and, ideally, a projector.

## Install

1. Download `Ballaconme_<version>_x64-setup.exe` from the project's
   [Releases page](https://github.com/physio/ballaconme/releases) (about 135 MB).
2. Double-click it. Windows may warn that the file comes from the internet: see
   [SmartScreen](#windows-protected-your-pc) below.
3. Follow the installer. It speaks Italian on an Italian Windows, asks for no administrator
   password, installs into `%LOCALAPPDATA%\Ballaconme` and adds **Ballaconme** to the Start
   menu. Leave the last page's box ticked to get a desktop shortcut too.
4. Start **Ballaconme** from the Start menu. The game opens in full screen.

Everything the game needs is in the installer: the video download tool (yt-dlp), the video
tool (ffmpeg), the pose models and the runtime libraries. Nothing else needs to be installed.

### Windows protected your PC

The installer is not signed with a code-signing certificate yet, so Windows SmartScreen may
show a blue window, **"Windows protected your PC"**, the first time:

1. Click **More info** (*Ulteriori informazioni*).
2. Click **Run anyway** (*Esegui comunque*).

Some schools block unsigned programs entirely through their IT policy; the school's IT can
then allow the installer, or install it for the teacher. A signed installer is planned.

### WebView2

The game draws its screens with Microsoft Edge WebView2, which Windows 11 always has and
Windows 10 receives through Windows Update. When it is missing, the installer downloads and
installs it for the current user, which needs the internet once. On a Windows 10 laptop
without internet at install time, install Microsoft's **Evergreen Standalone Installer**
for WebView2 (x64) from <https://developer.microsoft.com/microsoft-edge/webview2/> first.

## Where the game keeps its files

| Folder | What |
|---|---|
| `%LOCALAPPDATA%\Ballaconme` | The game, its tools (`tools\`), pose models (`models\`) and licences. Replaced by every installation. |
| `%LOCALAPPDATA%\io.github.physio.ballaconme` | What the game keeps: the prepared choreographies (pose data only), updated copies of yt-dlp (`tools\`), and the playback cache (`videos\`): downloaded videos, kept for 7 days after they were last danced and 5 GB at most, so that a class can dance them again offline. The game menu's "Libera spazio" empties it. |

Webcam images are never written to disk and never sent anywhere.

## Updating the video download tool

Video sites change often, and the video download tool (yt-dlp) then stops working. When a
download fails in a way a newer yt-dlp may fix, the game updates it by itself, once per run,
from yt-dlp's official releases, and tries again; it takes a few more seconds. The updated
copy goes into the game's data folder, never into the installation. Without internet the game
simply reports the download error, as before.

A new version of the game also brings a newer yt-dlp.

## Updating the game

When the computer is online, the game checks at start-up whether a newer version is published
on the Releases page, and asks on its home screen whether to install it ("Sì, aggiorna", "Più
tardi", "Salta questa versione"); the game menu's **Cerca aggiornamenti** checks by hand. The
update is verified with the project's signature, installs for the current user without
administrator rights, and the game opens again by itself; the prepared choreographies are
kept. Only the update manifest and the installer are downloaded: nothing about the players or
the use of the game is sent. Without a network, or when the school's network blocks GitHub,
the game says nothing at start-up: install the new version over the old one by hand. See
[ADR 0031](adr/0031-in-app-updates.md).

## Uninstall

Settings → Apps → Installed apps → **Ballaconme** → Uninstall. The uninstaller asks whether
to delete the game's data too: choose it to remove the prepared choreographies, the cached
videos and the updated yt-dlp as well.

## Licences

The installer ships third-party programs and models under their own licences: see
`THIRD_PARTY_NOTICES.txt` and the `licenses` folder in the installation folder.

## For developers: building the installer

On Windows, with the Rust toolchain, Node.js and Visual Studio's C++ build tools:

```powershell
# Downloads and verifies the pinned third-party files into apps/desktop/src-tauri/bundled
powershell -ExecutionPolicy Bypass -File scripts/fetch-bundle-inputs.ps1
cd apps/desktop
npm ci
npx tauri build --config src-tauri/tauri.bundle.conf.json
# -> target/release/bundle/nsis/Ballaconme_<version>_x64-setup.exe
```

The versions and checksums of the third-party files are pinned in
`packaging/bundle-inputs.json`; to update one, change its URL, size and checksum there (and
`SHIPPED_YT_DLP_VERSION` for yt-dlp, `media::ModelArchive` for a model: tests check they
agree). Releases are built by GitHub Actions: see [releasing.md](releasing.md).
