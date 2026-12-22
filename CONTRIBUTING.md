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
- Domain crates are pure: no I/O and no dependencies on ONNX Runtime, ffmpeg, yt-dlp or Tauri.
  Infrastructure is reached through ports (traits) implemented by adapters.
- Prefer validated, immutable value objects over raw primitives.
- Record significant decisions as ADRs in [docs/adr](docs/adr).

## Tests

Every function comes with unit tests in the same pull request, covering:

- the **best case**: typical valid input;
- the **worst case**: invalid, degenerate or failing input, and error paths;
- the **edge cases**: boundaries, empty inputs, zero, NaN, low-confidence keypoints, timing limits.

Name tests after the behaviour they verify, e.g. `judges_miss_when_no_player_pose_in_window`.

## Content and privacy

- Never commit videos, audio, model weights or choreographies extracted from third-party videos.
- Webcam frames must never be written to disk or sent over the network.
