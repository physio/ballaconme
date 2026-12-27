# ADR 0031 — Ask to update when a new version is published on GitHub

- **Status:** Accepted
- **Date:** 2026-12-27

## Context

The first alpha goes to a few PE teachers, who install it once with the per-user installer
(ADR 0029) and then forget about it. Fixes would never reach them unless the game tells them.
The product owner asked (#138) that installed copies notice a new version published on GitHub
Releases and **ask the teacher** whether to update.

What constrains it:

- A gym often has no network, or a school network that blocks GitHub. The game must never
  complain about it, and must keep working with the version it has.
- A class is watching the projector. Nothing may interrupt a preparation, a round or the
  results, and a stray key press by a student must not start an update.
- The players are minors. Nothing about them, or about how the game is used, may leave the
  computer.
- The teacher has no administrator rights on a school laptop: the installer is per user and
  runs `asInvoker`.
- An update replaces the program the school trusts: it must come from the project, verified.
- The release workflow (ADR 0029, item 9) already writes a `latest.json` manifest in the static
  format of the Tauri updater and signs the installer when the repository has the updater key.

## Decision

1. **The Tauri updater plugin, driven from Rust.** `tauri-plugin-updater` is registered, and
   three commands of the IPC contract (docs/ipc.md) use it: `check_for_update`,
   `install_update` (with a progress channel) and `cancel_update`. The UI never calls the
   plugin's own JavaScript API, so the window's capability still grants only the contract's
   commands, full screen and closing, and the UI's logic stays behind a port (`Updater`) that
   the tests fake and the demo engine pretends (`?demo&update=available|failing|broken|offline`).
   `AppUpdates` (`src-tauri/src/updates.rs`) keeps the update the last check found and the
   download in progress, which `cancel_update` aborts.
2. **One endpoint, the latest published release.** `plugins.updater.endpoints` is
   `https://github.com/physio/ballaconme/releases/latest/download/latest.json`. GitHub resolves
   `latest` to the newest release that is **published and not marked as a pre-release**; drafts
   and pre-releases are invisible to it, and a draft's assets cannot be downloaded by anyone
   else anyway. So publishing a release is what makes installed copies see it, in one step.
3. **Release policy: alphas are published as normal releases.** While there is no stable
   channel, every release, alpha or not, is published as a normal release ("Set as the latest
   release", *not* "Set as a pre-release"): the version itself (`0.1.0-alpha.2`) says it is an
   alpha. A release marked as a pre-release reaches nobody. When a stable channel exists, the
   channels get their own manifests (for example a second endpoint, or a `latest.json` per
   channel on a fixed-tag release), decided then. The other options were weaker:
   - publishing the manifest on a fixed-tag release (`updater`) that the workflow rewrites
     would let alphas stay pre-releases, but the manifest would go live before the maintainer
     publishes the release, pointing at an installer nobody can download yet;
   - GitHub Pages or another host adds a moving part and a second place to keep in step.
4. **Versions compare by semantic versioning precedence.** The engine's comparator
   (`updates::is_newer`) offers a release only when it is newer than the installed version by
   `semver` precedence (`Version::cmp_precedence`): `0.1.0-alpha.2` > `0.1.0-alpha.1`,
   `0.1.0` > `0.1.0-alpha.2`, `alpha.10` > `alpha.2`, and build metadata does not count (the
   plugin's default comparison would count it). Never a downgrade. The UI compares the skipped
   version with the same rules (`update/version.ts`).
5. **Signed, and signed for that version.** The plugin verifies the installer against the
   public key in `tauri.conf.json` (`plugins.updater.pubkey`, the only place it lives) before
   anything runs. `requireSignedVersion` is on: the signature's trusted comment must name the
   version the manifest announces, so a tampered manifest cannot pair a newer number with an
   older, validly signed installer. The Tauri CLI writes the version into the signature when
   it builds the updater artifacts. The private key and its password live only in the product
   owner's password manager and in the GitHub Actions secrets `TAURI_SIGNING_PRIVATE_KEY` and
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (docs/releasing.md); a copy installed with one public
   key accepts only installers signed by its private key.
6. **Installed passively, per user, then the game starts again.** `windows.installMode` is
   `passive`: the plugin runs the downloaded NSIS installer with `/P /UPDATE /R`, a progress bar
   with no questions; the installer is the per-user one, so it needs no administrator rights.
   The app exits as the installer starts (the plugin's `std::process::exit`, after Tauri's
   clean-up) and the installer starts the new version when it is done (`/R`). Elsewhere than on
   Windows the app restarts itself. Full screen needs nothing special: the window is gone before
   the installer shows, and the new version opens in full screen or not as the teacher left it
   (ADR 0027, remembered on this computer). The progress screen of the game covers the download
   only.
7. **When it checks.** At start-up, once per start, only when the computer says it is online
   (`navigator.onLine`), with a 15 s timeout; any failure is silent (logged for developers only).
   By hand, from the game menu's **"Cerca aggiornamenti"** (ADR 0027), at any time: the menu says
   "Hai già l'ultima versione (X)", "Non riesco a controllare: sei offline?" (no network, or
   offline) or "Non riesco a controllare gli aggiornamenti adesso" (no manifest, a manifest
   without this platform), and closes for the offer when there is one.
8. **The update offer is a game dialog on the home screen only.** "È disponibile la versione
   X.Y.Z", a summary of the notes (the first lines, without Markdown or links, at most 160
   characters), "Aggiornare ora?" with the installed version, and three answers one a line:
   **"Sì, aggiorna"**, **"Più tardi"** (offered again at the next start) and **"Salta questa
   versione"** (kept in the page's local storage, `ballaconme.skippedUpdate`, on this computer
   only; it is no player data; only a newer version is offered at start-up from then on, while a
   check by hand still offers it). Offered by the game, "Più tardi" is selected and back says
   it, so a stray Enter or Escape installs nothing; asked by the teacher, "Sì, aggiorna" is
   selected. An update found during a preparation, the lobby, a round or the results waits for
   the home screen, and so does one found while another dialog or menu of the home screen is
   open. Nothing installs anywhere but on the home screen.
9. **The progress, and failures.** "Sì, aggiorna" covers the stage with the update progress:
   the version, one bar, the megabytes and **"Annulla"** (back cancels too, prompt "Esc
   Annulla"); once downloaded and verified, "Installo la nuova versione…" with no key at all.
   A failed download, a signature that does not match or an installer that cannot start keeps
   the installed version, and the game says so kindly, with the version that stays: the network
   ("controlla la connessione e riprova più tardi dal menu") or anything else.
10. **Privacy.** Only two kinds of request leave the computer: the manifest, at a fixed address
    without the installed version, and, if the teacher says yes, the installer it names. They
    carry the plugin's user agent and nothing about the players, the dances or the use of the
    game. No telemetry.
11. **A development build can ask another manifest.** `BALLACONME_UPDATE_ENDPOINT` replaces the
    endpoint in development builds (`debug_assertions`), so that an update can be tried end to
    end with a local server (http is allowed there by the plugin). Release builds ignore the
    variable: the code that reads it is compiled out, and they accept https only.
12. **Release notes for the dialog.** The workflow writes the release tag's annotation (its
    body, after the subject line) as the manifest's `notes`, so the teacher reads a sentence or
    two in Italian written for them, not a link. Without a body, the dialog shows no notes.

## Consequences

- Positive: fixes reach the teachers without anyone telling them, with one question asked at a
  calm moment, and never in the middle of a lesson.
- Positive: an update is verified against the project's key and bound to its version; nothing
  runs that the project did not sign for that release.
- Positive: offline and blocked networks cost nothing: the game says nothing at start-up.
- Negative: the full installer (about 130 MiB) is downloaded for every update; there are no
  smaller patches.
- Negative: every alpha is "the latest release" on GitHub, so the repository's front page
  points visitors to an alpha. Acceptable while there is nothing stable.
- Risk: losing the private key (or its password) means installed copies can never update
  again by themselves; the teachers would have to install the next version by hand. Hence the
  password-manager copy.
- Risk: a school network that blocks GitHub blocks the updates too; the teacher's guide tells
  them to update by hand from the download page then.

## References

- Issue #138; installer and release workflow #28 (ADR 0029); teacher's guide #30.
- docs/releasing.md, docs/ipc.md, docs/guida-rapida.md.
- Tauri updater: https://v2.tauri.app/plugin/updater/
- GitHub, linking to the latest release:
  https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases
- Semantic versioning, precedence: https://semver.org/#spec-item-11
