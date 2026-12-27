# ADR 0030 — The preparation as a game's loading screen, with the time left

- **Status:** Accepted
- **Date:** 2026-12-26

## Context

Preparing a new video takes minutes on a school laptop: the download, the pose models on first
use, then the study of the moves (choreography extraction), which can take about as long as the
video. The preparation screen showed a title, the address, a bar per stage that started again at
each stage, and "Annulla". The first review (#75) asked for the video's picture and the time left
(#99). The game UX audit (#103) found more, seen as a game's **loading screen**:

- nothing had the focus, so Enter did nothing and Escape did not cancel;
- "Annulla" threw minutes of study away at one click;
- a bare bar, with nothing alive to watch;
- the ready screen came in with a cut;
- opening a library dance showed the same screen as a new analysis, though it only loads.

The engine told the stages (`downloading`, `preparingPoseModels`, `extracting`) but not the
video's title or thumbnail until the preparation was over: a new video showed its address only.
In parallel, #137 keeps downloaded videos in a playback cache, so that a cached video skips the
download: the screen must look natural without one.

## Decision

1. **One loading screen, no scrolling.** A 16:9 grid: the title of the screen, the video's
   picture with the **loading dancer** beside it (they take the height the lines leave, so the
   screen fits from 1280×720 to 1920×1080), the video's title, the phase and its detail with the
   time left on the right, one bar, a hint, and "Annulla". Every text uses the type scale (ADR
   0025).
2. **The picture is the published thumbnail, never a frame.** A library dance and a re-analysis
   show the thumbnail the library has already loaded, else the skeleton of the signature pose
   (ADR 0011). A new video shows an empty frame until the engine fetches it. The engine then tells
   the video's title and thumbnail in a new, additive progress event, sent once right after the
   download (or first, for a video taken from the playback cache), before the pose models:
   `{ type: "videoFetched", title, thumbnail }`, with `thumbnail` a `data:image/jpeg;base64,…`
   URL as `load_video_thumbnail` answers, or `null`. To make it, the engine now makes the video
   thumbnail right after the download instead of after the preparation; it still keeps it in the
   store only once the preparation succeeds. It is made once: the same thumbnail is sent and kept.
3. **Loading phases and one bar** (`flow/loading.ts`, pure). The events become a loading phase:
   starting, downloading, the video fetched ("Video pronto"), pose models ("Preparo il
   riconoscimento dei movimenti"), studying ("Studio i passi del ballerino"). The bar spans the
   whole preparation and never goes back, in one of two plans:
   - an **analysis** (a new video, a re-analysis): the download 0–15 %, the pose models 15–20 %,
     the study 20–100 %;
   - a **short load** (a library dance, "Carico il ballo…"): the download 0–90 %, the pose models
     90–100 %.

   A skipped phase simply starts the bar further along. A video in the playback cache (#137,
   ADR 0028) has no download: the engine sends the video fetched first, with its title and
   thumbnail, and the bar starts past the download (at 90 % for a library dance, which is then
   ready at once). A download starting the video's next file keeps the bar where it was. A
   phase of unknown length keeps the bar still with a shine sweeping over it. A library dance that
   must be studied again (its stored cast made by an older version) becomes an analysis: the title
   says so, and only then the bar goes back, to the start of the study.
4. **The time left** (`flow/time-left.ts`, pure) is told for the plan's last phase only: the
   study of an analysis, the download of a short load. Before it, how long the later phases take
   cannot be known (the study's speed depends on the computer and the video), and a time for the
   download alone would read as the time for everything. The estimate:
   - uses the rate of progress, smoothed: the average since the phase started at first, then each
     step's rate weighed by `1 − e^(−Δt / 10 s)`, so a burst or a pause shifts it gradually;
   - gives nothing before 5 % of the phase and 3 s, so the first seconds do not promise wildly;
   - gives nothing while the progress stalls for 15 s, and counts the stall into the rate once it
     moves again;
   - starts afresh with a new phase, progress going back, or the clock going back;
   - counts down with the clock between two events (a one-second timer on the screen), and is
     never negative.

   It is said in round words: "Quasi pronto!" up to 10 s, "Manca meno di un minuto", "Mancano
   circa N minuti" (rounded up, so the video is rather ready early), "Manca più di un'ora";
   "Calcolo quanto manca…" without an estimate.
5. **Something alive.** The loading dancer is a stick figure dancing a loop of four hand-drawn
   poses (`view/loading-dancer.ts`), one SVG group per pose, framed by one box so it keeps its
   place; the stylesheet shows one at a time with `opacity` steps every 450 ms. It costs nothing
   on an integrated GPU and needs no IPC. With `prefers-reduced-motion` it holds its first pose,
   and the bar's shine stops. The poses studied so far were not used: sending them would add
   IPC for little gain.
6. **Keys and cancelling.** "Annulla" is the default selection; the prompt bar shows "↵ Conferma ·
   Esc Annulla". Escape, Backspace, Enter on "Annulla" or a click cancel **at once before the
   study** (a download is quickly done again, and with #137 often not needed), and **ask first
   once the study is under way**, in the in-app game dialog (ADR 0021), "No, continua" selected
   and Escape saying no.
7. **What next time brings.** Under the bar an analysis says "Puoi lasciare l'app aperta e fare
   altro. La prossima volta il video sarà subito pronto nella libreria."; a short load says "I
   passi sono già studiati: manca poco."
8. **Finishing is an event.** When the loading screen gives way to the lobby, the lobby rises in
   (`.screen.arrive`: 360 ms of `opacity` and `transform`); a fade only with reduced motion. The
   sound of it is #117.

## Consequences

- The teacher sees what is being prepared from the end of the download, and how long the study
  still takes once a few seconds of it have run: a 3-minute video on the dev laptop studies at
  a steady rate, so the estimate settles within seconds.
- The IPC grew by one event, additive: without it, a new video's frame stays empty and its address
  shows. `PreparationProgress` lost `Copy` in Rust, since the event carries text.
- The thumbnail is made before the study rather than after it: a preparation cancelled or failed
  during the study has spent a few tens of milliseconds of ffmpeg for nothing.
- During the download of a new video no time is told, only the megabytes. Telling the whole
  preparation's time from the start would need to know how fast this computer studies (a
  benchmark, or what earlier preparations took); left for later.
- The rare library dance studied again sees its bar go back once, with its title changing to the
  analysis's.
- Not verified in the Tauri window itself: the screen is plain DOM and CSS, the same as in the
  browser with the demo engine, where it was checked at 1280×720 and 1920×1080.
