# Ballaconme

**Dance like the dancer in the video — the webcam keeps the score.**

Ballaconme is an open-source dance game built for school physical-education classes.
Paste the URL of a video with at least one dancer: the app learns the choreography,
then a webcam tracks the players (2, up to 4 at a time) and scores them in real time,
with feedback overlaid on the video (*PERFECT!*, *GOOD!*, *OK*, *MISS*).

> Early stage: the project is being designed. See the [issues](https://github.com/physio/ballaconme/issues)
> and [milestones](https://github.com/physio/ballaconme/milestones) for progress.

## Documentation

- [Architecture](docs/architecture.md): how the pieces fit together
- [Domain model](docs/domain.md): ubiquitous language and bounded contexts
- [ADR 0001](docs/adr/0001-language-and-stack.md): why Rust, ONNX Runtime and Tauri
- [ADR 0002](docs/adr/0002-pose-estimation-pipeline.md): the pose estimation pipeline
- [ADR 0003](docs/adr/0003-desktop-shell-and-ipc.md): the desktop shell and its IPC contract
- [ADR 0004](docs/adr/0004-track-everyone-select-later.md): tracking everyone and choosing the reference dancer
- [IPC contract](docs/ipc.md): every command and event between the UI and the engine
- [Contributing](CONTRIBUTING.md): workflow, commit conventions, testing rules

## Principles

- **Everything runs locally.** Webcam frames are never stored or sent anywhere.
  Players are minors: this is a requirement, not an option.
- **No content included.** Ballaconme ships no videos or music and is not affiliated with any
  commercial dance game. Videos belong to their owners; the app only keeps the extracted
  pose data (the choreography), never the video itself.
- **Your own choreographies.** A teacher will be able to record a choreography with the webcam
  and use it as the reference, no video platform needed.

## License

[MIT](LICENSE)
