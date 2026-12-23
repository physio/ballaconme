# ADR 0005 — Reference mirroring belongs to the choreography

- **Status:** Accepted
- **Date:** 2026-12-23

## Context

Players copy a reference dancer either like a mirror (they move the arm they see on their side of
the screen) or as is (they use the same arm as the dancer). The comparison must know which, or a
student who dances perfectly scores MISS. Until now the reference mirroring was a round setting:
the UI sent it with every `start_round`, defaulting to "as is", and a checkbox on the ready
screen set it for one round only. But it depends on the video, not on the round: every group that
dances the same video copies it the same way, and the teacher should not have to remember to tick
a box every time.

We also wanted a good default without asking. The only data the app keeps are poses: no frames,
no on-screen cues.

## Decision

1. **The reference mirroring is part of the cast** (`choreography::Cast`), next to the reference
   dancer. `ReferenceMirroring` moves from `scoring` to `choreography` (`scoring` re-exports it).
   Changing it does not change the poses, the choreography or the dance segments.
2. **The default is "like a mirror", for every video**, with no keypoint heuristic:
   - students facing a projected dancer who faces them copy like a mirror, and the target videos
     (dance-game coaches, stage performances, groups dancing for the camera) show the dancer from
     the front; dance-game coaches are choreographed mirrored for that reason;
   - a dancer facing the camera looks the same whether they mean to be mirrored or copied as is:
     that is the choreographer's intent, which no pose reveals;
   - the facing direction is measurable from keypoints, but it only separates front from back
     views, and a back view fits neither choice (the reference would have to be flipped without
     swapping sides), so it would not choose either.
3. **The teacher switches it** on the ready screen with `select_reference_mirroring`, which saves
   the cast in the choreography store, like `select_reference_dancer`. The next preparation of the
   video starts with it.
4. **`start_round` takes it from the cast.** The `mirroring` field of the round settings is
   removed from the IPC contract, so there is one source of truth; a request that still sends it
   is rejected like any unknown field.
5. **Storage.** The cast file gains an optional `reference_mirroring` field (`"mirrored"` or
   `"as_is"`) without a new format version: a file without it gets the default and keeps its
   poses (no extraction again), and older builds ignore it. An unknown value makes the file
   corrupted, so a third choice later needs a new format version.

## Alternatives considered

- **Keep it a round setting.** Simple, but the teacher must set it again for every round and
  every group, and a forgotten checkbox silently ruins the scores.
- **A per-round override on top of the stored choice.** Two sources of truth for one fact, and
  the UI would have to keep them in step. Not needed: switching the stored choice is instant.
- **Guess from the facing direction.** It cannot tell a mirrored coach from an unmirrored tutor,
  and for back views neither choice is right.
- **Bump the format version.** It would force every stored video to be extracted again (one to
  two minutes each on a school laptop) to add a field that has a sensible default.

## Consequences

- Rounds now compare like a mirror unless the teacher switches it off: the right choice for
  dance-game videos, which were previously judged as is by default.
- Dancers seen from the back are judged wrongly either way. A third choice ("from behind": flip
  without swapping sides) can be added later, with a new format version.
