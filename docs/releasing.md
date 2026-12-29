# Releasing Ballaconme

Releases are built by the **Windows installer** workflow (`.github/workflows/installer.yml`) and
published by hand. See [ADR 0029](adr/0029-windows-installer.md) for the decisions behind it.

## Steps

1. **Bump the version** in the root `Cargo.toml` (`[workspace.package] version`), following
   semantic versioning, and in `apps/desktop/package.json`. The app and the installer take
   their version from the workspace; `tauri.conf.json` has none. Run `cargo check` so that
   `Cargo.lock` follows, and merge the change through a pull request like any other.
2. **Tag the merge commit** on `main` with an annotated tag, and push the tag. The tag's
   message is what installed copies show in the update dialog (ADR 0031): a subject line, then
   a body of one to three short sentences **in Italian, for the teachers**, about what changes
   for them. The body becomes the `notes` of `latest.json`; the dialog shows its first lines,
   without Markdown or links, at most 160 characters.

   ```sh
   git switch main && git pull
   git tag -a v0.2.0 -m "Ballaconme 0.2.0" \
     -m "Il gioco ti chiede se aggiornarlo quando esce una nuova versione."
   git push origin v0.2.0
   ```

3. **Wait for the workflow.** It checks that the tag is the workspace version, fetches and
   verifies the pinned third-party files, builds the installer and creates a **draft**
   release for the tag, with:
   - `Ballaconme_<version>_x64-setup.exe`, the installer;
   - `sources/`: the source archives of yt-dlp, FFmpeg and the FFmpeg build scripts, which
     the GPL and LGPL require to be offered next to the binaries;
   - with the updater signing key only: the installer's `.sig` and `latest.json` (check that
     both are there: without them installed copies never see this release);
   - release notes generated from the pull requests merged since the previous release.
4. **Check the draft**: install it on a Windows laptop, as a user without administrator
   rights if possible, and play a round. Edit the notes if needed (the GitHub notes only:
   `latest.json` keeps the tag's message). Check the update from the previous release too:
   start the previous version installed, Esc → **Cerca aggiornamenti**, once the draft is
   published (next step).
5. **Publish the draft** on GitHub (Releases → the draft → Edit → Publish release), with
   **"Set as the latest release"** checked and **"Set as a pre-release" unchecked**, alphas
   included (see below). From that moment installed copies offer it at their next start.

A failed workflow can be re-run: it refreshes the assets of the existing draft. The workflow
can also be started by hand (Actions → Windows installer → Run workflow) to build an
installer as a workflow artifact without any release.

## How installed copies find a release

The game asks `https://github.com/physio/ballaconme/releases/latest/download/latest.json`
(`plugins.updater.endpoints` in `tauri.conf.json`) at start-up when online, and when the teacher
chooses **Cerca aggiornamenti** in the game menu ([ADR 0031](adr/0031-in-app-updates.md)).
GitHub resolves `latest` to the newest release that is **published and not a pre-release**:

- a **draft** is invisible to installed copies (and its files cannot be downloaded by them);
- a release marked **pre-release** is invisible too, forever: nobody is offered it;
- publishing a release makes it the offered one at once, if it is marked as the latest.

**Release policy.** Until there is a stable channel, every release, alphas included
(`v0.1.0-alpha.2`), is published as a normal release, marked as the latest: the version number
already says it is an alpha. Never publish an older line after a newer one (a fix for 0.1 after
0.2): it would become the latest release, and installed copies, which never go back to an
older version, would see nothing newer than what they have, whatever came after.

Versions compare by semantic versioning precedence: `0.1.0-alpha.1` < `0.1.0-alpha.2` <
`0.1.0-alpha.10` < `0.1.0-beta.1` < `0.1.0` < `0.1.1`. Build metadata (`+…`) does not count.
The game never offers the version it has, nor an older one.

`latest.json` follows the static manifest format of the Tauri updater:

```json
{
  "version": "0.2.0",
  "notes": "Il gioco ti chiede se aggiornarlo quando esce una nuova versione.",
  "pub_date": "2027-01-15T10:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<content of the .sig file>",
      "url": "https://github.com/physio/ballaconme/releases/download/v0.2.0/Ballaconme_0.2.0_x64-setup.exe"
    }
  }
}
```

The installed copy downloads the installer, verifies its signature with the public key and
checks that the signature names the announced version (`requireSignedVersion`), then runs it
passively (`/P /UPDATE /R`): a per-user installation without administrator rights, after which
the game starts again by itself.

## The landing page

[The landing page](https://physio.github.io/ballaconme/) offers the latest release (ADR 0032).
Publishing a release rebuilds it (Actions → **Landing page**): check that its button names the new
version. If it does not, start the workflow by hand on `main`. Do the same after unpublishing or
deleting a release.

The `github-pages` environment (Settings → Environments) must allow deployments from the `main`
branch and from `v*` tags: a release event runs on its tag.

The address of the feedback form is `FEEDBACK_FORM_URL` in `site/build.mjs`. To see the page
locally, run `node site/build.mjs` and open `site/dist/index.html`.

## The updater signing key

Every update is verified with a signature. The key pair is made **once**, by the product
owner. It exists: its key id is `7842F8272D0E115A`, its public key is in `tauri.conf.json` (a
test of the desktop crate checks the id), and the two secrets below are set. How it was made,
for a key pair that ever has to be replaced:

```sh
cd apps/desktop
npx tauri signer generate -w ballaconme-updater.key
```

It asks for a password and writes the private key (`ballaconme-updater.key`) and the public
key (`ballaconme-updater.key.pub`). Then:

1. Store the private key file's content **and** its password in the product owner's password
   manager. Losing either means installed copies can never update themselves again.
2. Add two repository secrets (Settings → Secrets and variables → Actions):
   - `TAURI_SIGNING_PRIVATE_KEY`: the content of the private key file;
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password.
3. Put the content of the `.pub` file in `apps/desktop/src-tauri/tauri.conf.json`,
   `plugins.updater.pubkey`, the only place it lives, through a pull request. Releases built
   from then on trust it.
4. Delete the key files from the disk. **Never commit the private key**, and never paste it
   anywhere else.

Without the secrets the workflow builds the same installer without `.sig` or `latest.json`:
installed copies then see nothing. A copy built with one public key accepts only installers
signed by the matching private key; changing the key pair later strands every copy installed
before the change (their teachers have to install the next version by hand).

## Trying an update locally

A development build asks another manifest when `BALLACONME_UPDATE_ENDPOINT` is set (release
builds ignore it):

1. Make a throwaway key pair in a temporary folder outside the repository
   (`npx tauri signer generate -w <temp>/test.key`), and put its public key in
   `tauri.conf.json` **without committing it** (put the project's key back afterwards: a test
   checks it).
2. Build version A as a debug installer: `npx tauri build --debug --config
   src-tauri/tauri.bundle.conf.json --config '{"version":"0.1.0-alpha.1"}'`, and install it.
3. Build version B the same way with `"version":"0.1.0-alpha.2"`, `--config
   src-tauri/tauri.updater.conf.json` and `TAURI_SIGNING_PRIVATE_KEY`/`_PASSWORD` set to the
   throwaway key: it writes the installer and its `.sig`.
4. Serve a `latest.json` for B and the installer from a local server
   (`python -m http.server` in a folder holding both), and start A with
   `BALLACONME_UPDATE_ENDPOINT=http://127.0.0.1:8000/latest.json`.

## Code signing

The installer is not code-signed: Windows SmartScreen warns about it (see
[install.md](install.md#windows-protected-your-pc)). To sign later, configure
`bundle.windows.certificateThumbprint` (a certificate on the build machine) or
`bundle.windows.signCommand` (a signing service) in `tauri.bundle.conf.json`, and give the
workflow the credentials as secrets. Nothing else changes.

## Updating a third-party file

Change its entry in `packaging/bundle-inputs.json` (URL, size, SHA-256), and:

- for yt-dlp, `SHIPPED_YT_DLP_VERSION` in `apps/desktop/src-tauri/src/tools.rs`;
- for a pose model, its `media::ModelArchive`;
- for DirectML, the version `ort` links against (`dllSha256` must be the DLL `ort` copies
  into `target/<profile>`);
- the versions in `packaging/THIRD_PARTY_NOTICES.txt`.

`cargo test` checks that the manifest and the code agree; the fetch script refuses any file
whose checksum differs.
