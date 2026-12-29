# Alpha testing

How the first alpha (`0.1.0-alpha.1`, #142) goes to a few teachers, what to ask them to try, and
how to collect what they find. The release steps are in [releasing.md](releasing.md); the
teachers' own guide is [guida-rapida.md](guida-rapida.md) (Italian).

## Who gets the alpha

- **Three to five PE teachers** the product owner knows personally and can call, starting with
  the teacher the game is built with. A small group keeps every report readable and every tester
  reachable for a follow-up question.
- Teachers who **already dance with videos on a projector** in class: they know the lesson the
  game must fit into.
- A mix of computers: at least one **school laptop** (integrated graphics, Windows 10, managed by
  the school's IT) and one personal laptop on Windows 11. A school laptop that blocks unsigned
  programs is a finding too.
- At least one tester who will play a **real round with a class**, and at least one with a
  gamepad or a presentation remote.

The alpha has a public [landing page](https://physio.github.io/ballaconme/) (ADR 0032), which says
that it is a test version, how to install it and how to report problems. It may be found by search
engines, so testers beyond this group can turn up. Send each tester the link to the page.

## What to ask testers to try

Go through this checklist with the testers; the guide explains each step in Italian. Each item is
a yes, a no or a note.

### Install and start

- [ ] Download the installer from the release page and install it without administrator rights.
- [ ] Get past the "PC protetto da Windows" warning ("Ulteriori informazioni" → "Esegui comunque"),
      or note that the school blocks it.
- [ ] Start the game from the Start menu: it opens in full screen.
- [ ] Get the game onto the projector ("Duplica", or "Estendi" and moving the window with F11).

### Preparing videos

- [ ] Prepare a video the class already dances to; note its length and how long the preparation
      took.
- [ ] Prepare a video with several dancers, and choose whom to follow.
- [ ] Prepare a video with an intro or title cards, and set a start and an end.
- [ ] Close the game, open it again and dance a video from the library: it starts at once with
      the "Pronto" mark, also without the network.

### Playing

- [ ] A round with 2 players by column.
- [ ] A round with 3 or 4 players, if the room allows it.
- [ ] A round with coloured bibs ("Dalla pettorina").
- [ ] A video where each player follows a different dancer.
- [ ] Mirror on and mirror off: do the scores match what the players did?
- [ ] Pause, "Riprendi", "Ricomincia" and "Esci" during a round.
- [ ] The results, the replay, "Balla ancora" and "Cambia giocatori".
- [ ] The keyboard only, then a gamepad or a presentation remote if available.

### In the gym

- [ ] Webcam position that worked: height, distance, how many players fit.
- [ ] Light: windows, ceiling lights, any trouble seeing the players.
- [ ] Readability from the back of the gym: the judgements, the scores, the menus.
- [ ] How the students reacted: what they liked, what confused them, whether the scores felt fair.

### Housekeeping

- [ ] "Libera spazio" in the game menu.
- [ ] Uninstall, answering yes to deleting the game's data.

## How to collect feedback

- **Issue forms**, in English or Italian: [bug report](https://github.com/physio/ballaconme/issues/new?template=bug_report.yml)
  and [idea](https://github.com/physio/ballaconme/issues/new?template=idea.yml). Ask testers to
  give the version (at the foot of the game menu: Escape on the home screen) and the Windows
  version, and the video address when a video misbehaves.
- **Testers without a GitHub account** use the online form linked from the landing page, or send
  their notes by message or email to the product owner, who files them as issues, in English, with the tester's words quoted where they help.
- **A short call after the first lesson** with each tester: what they did, what went wrong, what
  they would change. File one issue per finding.
- **Privacy, always:** never ask for, accept or file photos or videos of students, or their full
  names. A screenshot with nobody in front of the webcam is fine. If one arrives by mistake,
  delete it and do not attach it to an issue. Observations from a class are written down, never
  recorded.
- Label what comes in (`type: bug` or `type: feature`, a context label, a milestone), and keep
  the alpha's findings together with a milestone or a tracking issue so that the next release can
  say what changed.

## Known limits to state in the release notes

- **The installer is not code-signed**: Windows SmartScreen warns about it ("More info" → "Run
  anyway"), and some school computers block it.
- **Windows only** (10 and 11, 64-bit).
- **The first preparation of a video takes about as long as the video.** Dancing it again within
  7 days starts at once.
- **Gamepads and presentation remotes have not been tried on hardware** yet.
- **Readability on a projector** from the back of a gym has not been checked yet.
- **Bib colours** have been tuned on synthetic images only; red and orange are the closest pair.
  Players by column are the safe choice.
- **Dancers seen from the back** are judged wrongly, with the mirror on or off.
- **With an extended desktop** the game opens on the laptop's screen; it has to be moved to the
  projector at each start.
- **Video sites change often**: a download may fail or be refused for a few minutes. The game
  updates its video download tool by itself when a download fails.
- **Updates**: the game offers newer versions by itself (or Esc → Cerca aggiornamenti), but a
  school network that blocks GitHub blocks them too: then install the next version over it by
  hand; the prepared dances are kept.

Edit this list for the actual release: drop what later pull requests fix, and add what the clean-PC test of #142 finds.
