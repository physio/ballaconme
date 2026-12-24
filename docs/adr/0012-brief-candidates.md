# ADR 0012 — Hide the candidates seen only briefly, relative to the video

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ADR 0004 tracks everyone in a reference video and offers the teacher every candidate on screen
for at least 2 s. ADR 0009 joins the tracks one dancer is split into, so what is left below a
few seconds is really other people: passers-by, the audience, a poster seen in one shot. In a
hands-on test the teacher still found such people in the picker: in a 3-minute video, a person
seen for 4 seconds is no choice at all, only noise between the teacher and the start button.

A fixed minimum does not fit every video: 4 s is a lot of a 15 s clip and nothing in a
3-minute song. Raising the ranking's own minimum would also drop those tracks from the cast for
good, against ADR 0004 (track everyone, select later), and could drop a teacher's earlier
choice.

## Decision

1. **A screen time threshold relative to the video** (`ScreenTimeThreshold`, a validated value
   object in `choreography`): the **screen time share** (10 % by default) of the **dance time**,
   at least the **screen time floor** (5 s by default), and never more than the dance time
   itself, so that in a clip shorter than the floor a person seen throughout still passes. It is
   rounded to the millisecond, and a candidate exactly at the threshold passes. In a 3-minute
   video it is 18 s; in a 30 s clip, 5 s.
2. **The dance time** is the total length of the dance segments of the **proposed candidate's**
   choreography, or the video duration when none is detected. It is measured on the proposed
   candidate, not on the reference dancer, so that choosing another reference dancer never
   changes who is hidden.
3. **Screen time is measured over the whole video**, not only inside the dance time. The dance
   time comes from one person's dance segments; a camera cut that splits the dancer into two
   tracks would leave the second part almost no screen time inside the first part's segments,
   and hide a real alternative. The dance time only sets the scale. This is the conservative
   choice: it never hides more than measuring inside the dance time would.
4. **Brief candidates** (`BriefCandidates`) are the candidates below the threshold, except the
   proposed candidate and the reference dancer: at least one candidate is always offered, and a
   teacher's earlier choice never disappears. They **stay in the cast** and in the store; nothing
   is dropped.
5. **IPC and UI.** Each candidate of `PreparedChoreography` carries `hidden` (additive). The
   ready screen shows the offered candidates, numbered first, and a small "Show everyone (N)"
   toggle that reveals the brief ones after them, numbered after the offered; it starts hidden
   for every prepared video. The picker shows as before whenever the cast has two candidates or
   more, so the toggle stays reachable when only one is offered.
6. **The library entry counts the offered candidates only**, and numbers the reference dancer
   among them, as the ready screen does.

## Alternatives considered

- **Raise the ranking's minimum screen time.** Simplest, but it is absolute, so it cannot fit
  both a clip and a song, and it drops the tracks from the cast, so a teacher who needs one
  cannot get it back without extracting again.
- **Measure screen time inside the dance time only.** It would also hide a presenter seen only
  during the intro, but it hides the second half of a dancer split by a camera cut (#22), and
  depends on the proposed candidate's segments being right.
- **Use the reference dancer's dance segments.** Who is hidden would change every time the
  teacher picks someone else.
- **Hide the brief candidates in the UI only, from `screenTimeSecs` and `durationSecs`.** The
  library count would then disagree with the ready screen, and the rule would live in two
  languages.

## Consequences

- A single-dancer video now offers one card plus "Show everyone (N)" when stray people were
  tracked, instead of several cards.
- In a filmed performance with many camera cuts, each fragment of the dancer may fall below the
  threshold and be hidden behind the toggle until camera cuts are handled (#22).
- The library's candidate count can change for casts stored before this rule, without any
  migration: it is computed when listing.
- The defaults are a first guess, to be tuned on real videos.
