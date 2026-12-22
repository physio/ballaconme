# Ballaconme

**Dance like the dancer in the video — the webcam keeps the score.**

Ballaconme is an open-source dance game built for school physical-education classes.
Paste the URL of a video with at least one dancer: the app learns the choreography,
then a webcam tracks the players (2, up to 4 at a time) and scores them in real time,
with feedback overlaid on the video (*PERFECT!*, *GOOD!*, *OK*, *MISS*).

> Early stage: the project is being designed. See the issues and milestones for progress.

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
