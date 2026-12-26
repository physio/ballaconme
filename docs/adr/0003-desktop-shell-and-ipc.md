# ADR 0003 — Desktop shell and IPC contract

- **Status:** Accepted
- **Date:** 2026-12-23

## Context

ADR 0001 chose Tauri v2 for the desktop app: the engine is Rust, the UI is TypeScript in the
system `WebView2`. The UI plays the reference video in a `<video>` element on the projector and
draws the overlays (countdown, judgements, score, streak, player skeletons); the engine downloads
the video, extracts the choreography, films the players and judges their moves.

The engine side (#51) and the UI side (#52) are built in parallel, by different people, on top
of the shell. They need a contract that is complete enough to work against without talking, and
that cannot drift apart unnoticed. Three constraints shape it:

- **Privacy.** The players are minors. Camera frames never leave the engine's memory: they must
  not cross the IPC boundary, be written to disk or be sent over the network.
- **Timing.** The UI owns playback; the engine stamps each camera frame with the playback clock
  (see `docs/architecture.md`). Playback reports must reach the engine in the order the
  `<video>` element produced them, and round events must reach the UI in the order the round
  produced them.
- **School laptops.** CPU only, integrated graphics, limited install rights. The UI must stay
  light, and the app must work offline once the video and the models are downloaded.

## Decision

### Layout

- `apps/desktop` holds the UI (TypeScript + Vite, plain DOM and Canvas, no framework) and
  `apps/desktop/src-tauri` the Rust crate `desktop`, a member of the Cargo workspace. It is the
  composition root: it wires the core crates and the adapters, and is checked by the workspace
  `fmt`, `clippy` and `test` steps like every other crate.
- No UI framework: the UI has a handful of screens and one animated overlay. A framework would add
  weight and build steps without solving a problem we have. This can be revisited if the UI
  grows.

### The IPC contract

The full contract, with every command, event, payload and ordering guarantee, is in
[`docs/ipc.md`](../ipc.md). Its shape:

- **Commands** (UI → engine) are Tauri commands with one request object. Long-running ones
  (`prepare_choreography`, `start_round`) take a **Tauri channel** for their events.
- **Events** (engine → UI) go through those channels, not through Tauri's global event bus:
  - a channel delivers messages in order, which the round needs;
  - it exists from the moment the command is invoked, so no event is lost between the start of a
    round and the UI subscribing to it, as can happen with `listen`;
  - its lifetime is the command's: no global listeners to clean up, no events of a previous round
    reaching the next one.
- **Errors** are one object, `{ code, message }`: a stable `camelCase` code the UI switches on,
  and an English explanation for logs.
- **Wire conventions:** command names `snake_case` (Tauri's), payload fields `camelCase`, unions
  tagged by a `type` field, times in seconds in fields ending in `Secs`, optional request fields
  may be left out, response and event fields are always present (`null` when empty).
- **Only poses, judgements and scores cross it.** Players are sent as 17 keypoints each, never as
  pixels. There is no command that returns or streams an image.

### Guarding against drift

The Rust DTOs (`src-tauri/src/ipc`) are the source of truth; the TypeScript types
(`src/ipc/contract.ts`) are written by hand, for readable discriminated unions and comments. They
are tied together by **fixtures**:

1. A Rust test builds a sample of every command's arguments and results, every event variant and
   every error code from the Rust DTOs, and compares their JSON with the checked-in
   `src/ipc/contract.fixtures.ts`. It fails when they differ, and rewrites the file when run with
   `BALLACONME_UPDATE_IPC_FIXTURES=1`. It also checks, through serde, that every Rust variant has
   a sample, and that every sample reads back as the value it was written from.
2. The fixtures file declares each group of samples with `satisfies` a mapped type over the
   TypeScript contract (`SamplesByType<RoundEvent>`, `CommandSamples`, `ErrorSamples`…).
   `tsc --noEmit` therefore fails when a field is renamed, added or retyped on one side only,
   when a variant or command exists on one side only, or when a required field is missing.
3. Rust tests check that the commands registered with Tauri and those granted in the capability
   are exactly the contract's command names.

Generating the TypeScript types from Rust (`ts-rs`, `specta`) was considered. It removes the
hand-written types, but adds a code generator to the build, produces less readable types, and still
cannot check that serde's actual output matches what the generator assumed. The fixtures check
the real JSON, need no extra dependency, and also give the UI realistic samples for its tests.

### Security

- **Capabilities.** The main window may call the seven commands of the contract (each has its own
  `allow-…` permission, generated from the command list by `build.rs`) and set full screen.
  Nothing else: no file system, shell, HTTP, dialog or event plugins.
- **CSP.** Scripts, styles and fonts come from the app only; IPC goes through `ipc:`; media come
  from the app or the asset protocol; no frames, objects, forms or remote content. The
  development CSP additionally allows inline styles and Vite's WebSocket on `localhost:1420`.
- **The local video.** The `<video>` element plays the downloaded copy through Tauri's **asset
  protocol**, enabled with the `protocol-asset` feature and **scoped to `$APPCACHE/videos/**`**,
  the engine's video cache: the UI cannot read any other file through it. The engine returns the
  absolute path of the copy; the UI turns it into a URL with `convertFileSrc`. The asset
  protocol serves byte ranges, so the video can be sought without loading it whole. The engine
  must keep the pose models and the choreography store outside `videos/` (on Windows,
  `$APPCACHE` and `$APPLOCALDATA` are the same folder).
- **Full screen.** The UI toggles it with F11 (and leaves it with Escape) through the window API,
  so that the whole window, not just an element, fills the projector. Since ADR 0027 the window
  starts full screen and Escape never leaves it: it is "back".

### CI

A `ui` job on `windows-latest` installs the locked npm dependencies, type-checks (which checks
the fixtures) and runs Vitest. The Rust job builds and tests the `desktop` crate with the rest of
the workspace; it needs no front-end build, because debug builds load the UI from the
development server. No installer is produced yet (`bundle.active` is `false`).

## Consequences

- Positive: the engine and the UI can be built and tested in parallel against one written
  contract, each with fakes: `RecordingSink` and the stub commands on the Rust side, `FakeEngine`
  and the fixtures on the TypeScript side.
- Positive: drift between Rust and TypeScript fails CI with an error that points at the field.
- Positive: the window can only reach the contract's commands and the video cache.
- Negative: a contract change touches four places (Rust DTOs, `contract.ts`, the regenerated
  fixtures, `docs/ipc.md`). The tests point at the first three; the last is on the reviewer.
- Negative: the Tauri crate adds a few hundred dependencies and some minutes to a cold CI build.
- Risk: Tauri channels and the asset protocol are assumed to keep their v2 behaviour. Both are
  wrapped (`EventSink`, `videoSource`) so that a change stays local.

## References

- Tauri v2 channels: https://v2.tauri.app/develop/calling-frontend/#channels
- Tauri v2 capabilities: https://v2.tauri.app/security/capabilities/
- Tauri v2 asset protocol and CSP: https://v2.tauri.app/security/csp/
