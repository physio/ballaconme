# ADR 0017 — Let each player follow their own reference dancer

- **Status:** Accepted; points 4, 5 and 8 amended on 2026-12-26 (#135, see the note at the end)
- **Date:** 2026-12-24

## Context

Some reference videos show several dancers with different parts: a duo where one dances while the
other waits, a couple mirroring each other, a group whose members take turns. Until now every
player of a round copied the one reference dancer, so in a duo the students on the other side of
the room copied someone they were not facing, and nobody could dance the second part. The teacher
wants each player, by zone or bib, to follow their own dancer, while the round stays one round:
one playback, one countdown, one ranking.

## Decision

1. **Dancer line-up** (`DancerLineup`, in `choreography`): the candidate each player follows, from
   player 1, 1 to 4 of them, the same one possibly more than once. Without a line-up every player
   follows the reference dancer, exactly as before. A joined candidate (ADR 0015) is one dancer.
2. **A part per player** (`Part`, `PlayerParts`, in `session`): the choreography of the player's
   dancer and its own dance segments, the dance trim applied to each. The **round segments** are
   the union of every part's segments; the moves are cut from them. The playback clock, the moves,
   the lag tolerance (ADR 0007) and the judging delay stay shared, so the engine keeps one round,
   one pose watermark and one set of round events. All parts must come from one video.
3. **Resting moves.** A move counts for a player when its middle lies in one of their part's
   segments. A move outside their part (their dancer is off stage, waiting, or not yet in the
   video) is a resting move: no outcome, no event, no points, and their streak and miss run stay as
   they are, so no emoji or cue fires (ADR 0010). A move of their part in which their dancer has
   only gaps has no outcome for them either, as a move without reference poses had before.
4. **Line-up proposal, in the UI.** The engine sends each candidate's **stage position** (the
   lower median of the x of the centre of their body box over their poses), and the ready screen
   proposes a line-up from it: the reference dancer and the next offered candidates in ranking
   order, as many as there are players, ordered from left to right. Like a mirror, player 1 (on the
   players' left, zone 1) follows the dancer on the left of the video; as is, the order is
   reversed. With fewer dancers than players, neighbours share a dancer (player *i* of *n* follows
   dancer ⌊*i*·*k*/*n*⌋ of *k*). The proposal follows the number of players, the reference dancer
   and the mirroring until the teacher changes a player's dancer.
5. **Stored with the cast.** The line-up of the last round started is kept with the cast, in an
   optional `dancer_lineup` field written only when there is one, so the format stays version 2
   and older files read as everyone following the reference dancer. A round where everyone follows
   the reference dancer clears it. `start_round` saves it after the round has started, only when it
   changed, and reports a store failure in `RoundStarted.storeProblems` without stopping the round.
6. **Following the candidates.** The line-up follows joins and separations, track stitching of a
   stored cast and the choice carry-over of a re-analysis, like the reference dancer: a player
   whose dancer was joined follows the joined candidate, and a player whose dancer is no candidate
   any more follows the reference dancer. A re-analysis reports how many players' dancers were not
   found again (`CarriedOver.playerDancersDropped`).
7. **IPC, additive.** `StartRoundRequest.dancers` (one track id per player, `invalidSettings` for
   another count, `invalidRequest` for somebody who is no candidate), `PreparedChoreography.
   dancerLineup`, `Candidate.stagePosition`, `CarriedOver.playerDancersDropped` and
   `RoundStarted.storeProblems`. No new command: the line-up is chosen on the ready screen and only
   reaches the engine with the round.
8. **UI.** The default stays as simple as before: a single switch, "Each player follows a different
   person", shown only with two players or more and a video with several people. Switched on, each
   player row gets a choice of the candidates by the picker's numbering, with a small candidate
   snapshot (held in memory only, ADR 0013). The results keep one ranking and say when the players
   danced different parts, and whom each one followed.

## Alternatives considered

- **One round per dancer**, each with its own players: rounds would need their own playback and
  countdown, and the class would get several rankings for one dance.
- **Judge every move for every player**, a resting player's moves as MISS or unseen: a player whose
  dancer waits would be punished for waiting, or see their seen-move count drop for nothing.
- **Cut each player's moves from their own segments:** the moves of two parts would overlap and
  drift, and the round would need one judging schedule per player.
- **Propose the line-up in the engine:** the proposal depends on the number of players and on the
  mirroring, which the teacher changes on the ready screen; computing it there avoids a round trip
  per change, and the engine only sends the stage positions it alone can compute.
- **Order dancers by their mean position:** a dancer who crosses the stage once would be placed
  in the middle; the median places them where they stand most.

## Consequences

- A duo or a group with different parts can be danced by the whole class at once, and the teacher
  sets it up with one switch in the usual case.
- Players who follow different dancers may dance a different number of moves; the ranking stays
  one, and the results say that the parts were different.
- With a dance trim and players following different dancers, each part keeps only its dancer's
  dance segments inside the trim, **as detected**: cut at the trim where they cross it, but not
  stretched to it. A part starts at its dancer's first dance segment inside the trim and ends at
  their last one, so a player whose dancer enters late, or leaves early, rests before their dancer
  enters and after they leave, with resting moves, instead of being judged from the trim's start
  against poses their dancer never made (#123). The ready screen says nothing about such a partial
  rest: it is one more stretch of the part where their dancer is off stage, as in any duo with
  different parts, and the results already show who danced fewer moves. A player
  whose dancer has none there (or never dances at all) is a **resting player**: every move of the
  round is a resting move for them, so they get no outcome, no event, no points and no emoji, as
  when their dancer is off stage, instead of being judged on moves their dancer never makes
  (#120). `RoundStarted.restingPlayers` names them; the results list them apart from the ranking,
  kindly ("Your dancer does not dance in this part of the video"), without a replay, and the
  ready screen warns the teacher beforehand, from each candidate's own dance segments
  (`Candidate.danceSegments`): one line in the lobby, and a note with an attention badge to check
  on the "Inizio e fine" settings tab (ADR 0022), badged again whenever the resting players change.
- When **every player follows the same dancer** (a single dancer, the reference dancer by
  default), the teacher's trim still overrides detection, as it always did: the first dance
  segment inside the trim begins at its start and the last ends at its end, and with none inside,
  the part dances the whole trim. There is nobody else to dance then, so detection that starts
  late is more likely to miss the dancer than to show them entering, and the teacher who set the
  trim knows where the dance starts. With several dancers, a dancer on stage at the trim's start
  starts their part there anyway, while stretching every part would make a late dancer's player
  dance moves their dancer never made. The price: a dancer whose dancing is detected a moment
  after the trim's start loses the first move or so. Stretching only the round segments, and not
  the parts, was rejected: the moves it adds would be resting moves for everyone. The rule
  follows the parts: players who follow the same dancer have the same part.
- Only when **no** part has a dance segment inside the trim does the trim alone say where dancing
  is: every part, not just the reference dancer's, dances the whole trim, as the single reference
  dancer always did. Detection then found nobody dancing where the teacher said dancing is, so
  the teacher's trim wins over it, the round is never empty, and no player is favoured over
  another. Refusing the round was rejected: it would stop a class for a detection miss the
  teacher already worked around, and a round of one dancer would lose the trim override it has
  always had.
- The engine derives one choreography and its dance segments per dancer of the line-up when the
  round starts: a few milliseconds each.

## Note (2026-12-26, #135): each player follows their own dancer by default

Testing the release, the product owner found the switch too far away: to give each player their
own dancer, the teacher opened the dance settings, turned on "Ognuno segue una persona diversa",
went back to the lobby and chose there. Videos with several dancers are the ones where a class
wants it, so it is now the default:

- **Own dancers by default.** Whenever two players or more dance a video that shows several
  dancers (two candidates or more that are not brief), every player card shows its dancer from
  the start, as the line-up proposal of point 4, changed on the card with ◀ ▶; a second player
  joining gets theirs at once. With one player, or one candidate, nothing changes. A video whose
  only other candidates are brief starts with everyone following the reference dancer: the
  proposal would give everyone the same dancer anyway.
- **Everyone following the same dancer stays a choice**, on the "Chi seguiamo" tab ("Ognuno segue
  un ballerino diverso": No), for a single coach or a teacher who prefers one reference. It is
  **remembered** with the line-up (point 5), with no new field: `start_round` now keeps the
  line-up as given, even when it gives every player the same dancer, and the ready screen sends
  the reference dancer for every player when the teacher chose No. A kept line-up of one dancer
  for everyone reads back as that choice, and everyone follows the reference dancer then, even
  one chosen since; any other kept line-up gives each player their own; no kept line-up (never
  danced by several players, or a cast stored before this change, when such a choice cleared
  it) gets the default. A line-up where the teacher gave every card the same dancer reads back
  as the same choice. A round without a line-up still clears it; a round of **one player** now
  leaves it as it is, since it says nothing about whom several players follow.
- **Wording.** The UI calls the candidates dancers: "Ballerino N" ("Dancer N") instead of
  "Persona N", on the cards, the cyclers, the results ("Ha seguito: Ballerino 2"), the notes
  and the warnings ("Il tuo ballerino non balla in questa parte del video").

The storage format and the IPC messages keep their shape; only what a kept line-up of one dancer
means is new. Older files hold one only when the teacher gave every card the same dancer other
than the reference dancer, which now reads as everyone following the reference dancer.
