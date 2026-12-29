# Contributing

## Workflow

1. Every change starts from an **issue** with a type label, a context label and a milestone.
2. Create a branch named `<type>/<issue-number>-<short-slug>`, e.g. `feat/12-joint-angles`.
3. Commit using [Conventional Commits](https://www.conventionalcommits.org/):
   `feat(scoring): add lag tolerance window`, `fix(media): …`, `docs: …`, `test: …`, `chore: …`.
4. Open a pull request that references the issue (`Closes #12`) and squash-merge it once CI passes.
   The PR may be merged right away by its author: while there is a single developer, the PR is a
   record of the work, not a review gate.

## Design rules

- Follow the domain model in [docs/domain.md](docs/domain.md) and use its ubiquitous language.
- Crates under `crates/core` are pure: no I/O, no clock and no dependencies on ONNX Runtime, ffmpeg,
  yt-dlp or Tauri. Infrastructure is reached through ports (traits) implemented in `crates/adapters`.
  Clippy enforces this via `crates/core/clippy.toml`.

## Local checks

Run the same checks as CI before pushing:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The desktop UI (`apps/desktop`) needs Node.js 22.12 or later:

```sh
cd apps/desktop
npm ci
npm run typecheck   # also checks the IPC contract fixtures against contract.ts
npm test            # Vitest
npm run tauri dev   # opens the app, with the UI reloaded on change
npm run dev         # the UI alone in a browser: open http://localhost:1420/?demo
```

With `?demo`, a pretend engine (`src/demo/demo-engine.ts`, left out of production builds) fakes
a preparation and a round with random judgements and a waving skeleton, so that the screens can be
tried without the engine, a camera or a video. The judgement emoji and the miss run length are
in `src/feedback/emoji.ts`; every UI text, in Italian and English, is in `src/i18n/strings.ts`.

`npm run tauri dev` builds the engine in the dev profile, which optimizes the dependencies and the
per-frame crates (`media`, `body`) so that the live poses keep up with the players; the first
build takes a few minutes longer. During a round, **F3** shows the capture-to-pose latency in a
corner of the skeleton panel.

After changing the IPC DTOs in Rust, regenerate the fixtures with
`BALLACONME_UPDATE_IPC_FIXTURES=1 cargo test -p desktop`, then follow [docs/ipc.md](docs/ipc.md).

The tests of the ffmpeg frame decoder run the real `ffmpeg` and `ffprobe` on tiny clips they
generate. Put both on the `PATH` (on Windows: `winget install --id Gyan.FFmpeg -e`), or point
`BALLACONME_FFMPEG` and `BALLACONME_FFPROBE` at them. Without them those tests pass without
checking anything; CI sets `BALLACONME_REQUIRE_FFMPEG` so that they fail there instead.
- Prefer validated, immutable value objects over raw primitives.
- Record significant decisions as ADRs in [docs/adr](docs/adr).

The landing page is in `site/`. It needs Node.js only:

```sh
node --test site/build.test.mjs
node site/build.mjs   # writes site/dist, with the latest release
```

## Continuous integration

CI (`.github/workflows/ci.yml`) runs two jobs on Windows: the Rust job (format, Clippy with
warnings as errors, and every test, the desktop crate included) and the UI job (type check, Vitest
and build). The Rust job builds with `--profile ci`, defined in the root `Cargo.toml`: the dev
profile without any optimization and with less debug info. CI only checks and tests, so it does not
need the optimized dependencies of the dev profile, which make a cold build about three times
slower. To reproduce a CI failure locally, add `--profile ci` to the clippy and test commands above.

`Swatinem/rust-cache` caches the dependencies (not the workspace crates). Its key covers
`rust-toolchain.toml`, `Cargo.lock`, the members' manifests and, through the `key` input, the root
`Cargo.toml`. A run with a new key builds every dependency (about 5 minutes) and saves the cache; a
run that finds its key restores it and only builds the workspace crates. A pull request reads the
caches of `main` and saves its own only when it changes the key.

## Tests

Every function comes with unit tests in the same pull request, covering:

- the **best case**: typical valid input;
- the **worst case**: invalid, degenerate or failing input, and error paths;
- the **edge cases**: boundaries, empty inputs, zero, NaN, low-confidence keypoints, timing limits.

Name tests after the behaviour they verify, e.g. `judges_miss_when_no_player_pose_in_window`.

## Content and privacy

- Never commit videos, audio, model weights or choreographies extracted from third-party videos.
- Webcam frames must never be written to disk or sent over the network.
