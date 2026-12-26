# Releasing Ballaconme

Releases are built by the **Windows installer** workflow (`.github/workflows/installer.yml`) and
published by hand. See [ADR 0029](adr/0029-windows-installer.md) for the decisions behind it.

## Steps

1. **Bump the version** in the root `Cargo.toml` (`[workspace.package] version`), following
   semantic versioning, and in `apps/desktop/package.json`. The app and the installer take
   their version from the workspace; `tauri.conf.json` has none. Run `cargo check` so that
   `Cargo.lock` follows, and merge the change through a pull request like any other.
2. **Tag the merge commit** on `main` and push the tag:

   ```sh
   git switch main && git pull
   git tag -a v0.2.0 -m "Ballaconme 0.2.0"
   git push origin v0.2.0
   ```

3. **Wait for the workflow.** It checks that the tag is the workspace version, fetches and
   verifies the pinned third-party files, builds the installer and creates a **draft**
   release for the tag, with:
   - `Ballaconme_<version>_x64-setup.exe`, the installer;
   - `sources/`: the source archives of yt-dlp, FFmpeg and the FFmpeg build scripts, which
     the GPL and LGPL require to be offered next to the binaries;
   - with the updater signing key only: the installer's `.sig` and `latest.json`;
   - release notes generated from the pull requests merged since the previous release.
4. **Check the draft**: install it on a Windows laptop, as a user without administrator
   rights if possible, and play a round. Edit the notes if needed.
5. **Publish the draft** on GitHub (Releases → the draft → Edit → Publish release).

A failed workflow can be re-run: it refreshes the assets of the existing draft. The workflow
can also be started by hand (Actions → Windows installer → Run workflow) to build an
installer as a workflow artifact without any release.

## The updater signing key

The in-app update prompt (a later issue, with the Tauri updater plugin) checks every update
with a signature. The workflow already produces it when the repository has two secrets:

- `TAURI_SIGNING_PRIVATE_KEY`: the private key, made once with `npx tauri signer generate`;
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password.

Never commit the key; keep a copy in a password manager: an app released with a public key can
only be updated by installers signed with its private key. Without the secrets the workflow
builds the same installer without updater artifacts.

`latest.json` follows the static manifest format of the Tauri updater:

```json
{
  "version": "0.2.0",
  "notes": "https://github.com/physio/ballaconme/releases/tag/v0.2.0",
  "pub_date": "2027-01-15T10:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<content of the .sig file>",
      "url": "https://github.com/physio/ballaconme/releases/download/v0.2.0/Ballaconme_0.2.0_x64-setup.exe"
    }
  }
}
```

Once a release is published, `https://github.com/physio/ballaconme/releases/latest/download/latest.json`
always points to the newest one's manifest: that is the endpoint the updater will use.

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
