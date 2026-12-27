import { describe, expect, it } from "vitest";

import { BIB_COLOURS, ERROR_CODES } from "../ipc/contract";
import { JUDGEMENT_LEVELS } from "../feedback/emoji";
import { FUN_TITLES } from "../round/fun-title";
import {
  DEFAULT_LANGUAGE,
  LANGUAGES,
  UI_ERROR_CODES,
  chooseLanguage,
  isLanguage,
  otherLanguage,
  stringsFor,
} from "./strings";

describe("stringsFor", () => {
  it("gives every language its own texts", () => {
    expect(stringsFor("it").language).toBe("it");
    expect(stringsFor("en").language).toBe("en");
    expect(stringsFor("it").start).not.toBe(stringsFor("en").start);
  });

  it("explains every error code of the contract and of the UI, in every language", () => {
    for (const language of LANGUAGES) {
      const errors = stringsFor(language).errors;
      for (const code of UI_ERROR_CODES) {
        expect(errors[code], `${language}: ${code}`).toMatch(/\S/);
      }
      expect(Object.keys(errors).sort()).toEqual([...UI_ERROR_CODES].sort());
    }
    expect(UI_ERROR_CODES).toEqual(expect.arrayContaining([...ERROR_CODES]));
  });

  it("explains each error in a full sentence, never with the raw code", () => {
    for (const language of LANGUAGES) {
      for (const code of UI_ERROR_CODES) {
        expect(stringsFor(language).errors[code]).not.toBe(code);
        expect(stringsFor(language).errors[code]).toMatch(/[.!]$/);
      }
    }
  });

  it("words the replay of the best moves kindly, in every language", () => {
    for (const language of LANGUAGES) {
      const replay = stringsFor(language).replay;
      for (const text of [replay.title, replay.solo, replay.dancer, replay.you, replay.skip]) {
        expect(text, language).toMatch(/\S/);
      }
      expect(replay.named("Anna"), language).toContain("Anna");
      expect(replay.numbered(3), language).toContain("3");
    }
    expect(stringsFor("it").replay.named("Anna")).toBe("Ecco la mossa migliore di Anna!");
  });

  it("fills in the numbers of parametrised texts", () => {
    expect(stringsFor("it").player(2)).toBe("Giocatore 2");
    expect(stringsFor("en").downloadedOf("1 MB", "2 MB")).toBe("1 MB of 2 MB");
    expect(stringsFor("it").candidate(3)).toBe("Ballerino 3");
    expect(stringsFor("it").autoJoinedCandidate(3)).toBe("🔗 3 inquadrature unite");
    expect(stringsFor("en").autoJoinedCandidate(2)).toBe("🔗 2 shots joined");
    expect(stringsFor("en").candidateScreenTime("2:30")).toBe("On screen for 2:30");
    expect(stringsFor("it").showEveryoneCandidates(3)).toBe("Mostra tutti (3)");
    expect(stringsFor("en").showEveryoneCandidates(1)).toBe("Show everyone (1)");
    expect(stringsFor("it").playbackPosition("1:05", "3:00")).toBe("1:05 di 3:00");
    expect(stringsFor("en").playbackPosition("1:05", "3:00")).toBe("1:05 of 3:00");
    expect(stringsFor("it").developerLatency(21, 25, 40)).toBe(
      "Latenza posa 21 ms · media 25 · max 40",
    );
    expect(stringsFor("en").developerLatency(21, 25, 40)).toBe(
      "Pose latency 21 ms · mean 25 · worst 40",
    );
  });

  it("describes a library entry in each language", () => {
    const it_ = stringsFor("it");
    const en = stringsFor("en");
    expect(it_.libraryPeople(1, 1)).toBe("1 ballerino");
    expect(it_.libraryPeople(3, 2)).toBe("Segue il Ballerino 2 di 3");
    expect(en.libraryPeople(1, 1)).toBe("1 dancer");
    expect(en.libraryPeople(4, 1)).toBe("Follows Dancer 1 of 4");
    expect(it_.libraryParts(0)).toBe("Nessuna parte da ballare trovata");
    expect(it_.libraryParts(1)).toBe("1 parte da ballare");
    expect(it_.libraryParts(5)).toBe("5 parti da ballare");
    expect(en.libraryParts(0)).toBe("No parts to dance found");
    expect(en.libraryParts(1)).toBe("1 part to dance");
    expect(en.libraryParts(2)).toBe("2 parts to dance");
    expect(it_.libraryMirror(true)).toBe("Specchio acceso");
    expect(en.libraryMirror(false)).toBe("Mirror off");
    expect(it_.libraryDuration("3:00")).toBe("Durata 3:00");
    expect(en.libraryPreparedOn("23 December 2026")).toBe("Prepared on 23 December 2026");
    expect(it_.libraryDancedToday).toBe("Ballato oggi");
    expect(en.libraryDancedYesterday).toBe("Danced yesterday");
    expect(it_.libraryDancedDaysAgo(3)).toBe("Ballato 3 giorni fa");
    expect(en.libraryDancedOn("23 December 2026")).toBe("Danced on 23 December 2026");
    expect(it_.libraryConfirmDelete("Waka")).toContain("«Waka»");
    expect(en.libraryConfirmDelete("Waka")).toContain("“Waka”");
  });

  it("names the library grid's pages and its options in each language", () => {
    const it_ = stringsFor("it");
    const en = stringsFor("en");
    expect(it_.libraryPage(2, 4)).toBe("Pagina 2 di 4");
    expect(en.libraryPage(1, 1)).toBe("Page 1 of 1");
    for (const strings of [it_, en]) {
      for (const text of [
        strings.libraryOptions,
        strings.libraryOptionsClose,
        strings.libraryPreviousPage,
        strings.libraryNextPage,
      ]) {
        expect(text, strings.language).toMatch(/\S/);
      }
    }
    // The empty library points at the address field, the only thing to do then.
    expect(it_.libraryEmpty).toContain("Incolla");
    expect(en.libraryEmpty).toContain("Paste");
  });

  it("tells how long analysing again takes and which choices were carried over", () => {
    const it_ = stringsFor("it");
    const en = stringsFor("en");
    for (const cached of [true, false]) {
      expect(it_.libraryConfirmReanalyse("Waka", "3:20", cached)).toContain("«Waka»");
      expect(it_.libraryConfirmReanalyse("Waka", "3:20", cached)).toContain("(3:20)");
      expect(en.libraryConfirmReanalyse("Waka", "3:20", cached)).toContain("“Waka”");
      expect(en.libraryConfirmReanalyse("Waka", "3:20", cached)).toContain("(3:20)");
    }
    expect(it_.reanalysingTitle).not.toBe(it_.preparingTitle);
    expect(en.reanalysingTitle).not.toBe(en.preparingTitle);
    expect(it_.carriedOverJoinsDropped(1)).toBe(
      "Un'unione di carte non è stata ritrovata: controlla le carte dello stesso ballerino",
    );
    expect(it_.carriedOverJoinsDropped(2)).toMatch(/^2 unioni/);
    expect(en.carriedOverJoinsDropped(1)).toMatch(/^A join of cards was/);
    expect(en.carriedOverJoinsDropped(3)).toMatch(/^3 joins of cards were/);
  });

  it("calls the candidates dancers, Ballerino N and Dancer N, and never people", () => {
    expect(stringsFor("it").candidate(2)).toBe("Ballerino 2");
    expect(stringsFor("en").candidate(2)).toBe("Dancer 2");
    expect(stringsFor("it").ownDancers).toBe("Ognuno segue un ballerino diverso");
    expect(stringsFor("it").restedThroughout).toBe("Il tuo ballerino non balla in questa parte del video");
    /** Every text of `value`, the parametrised ones filled in with a few sample arguments. */
    const texts = (value: unknown): string[] => {
      if (typeof value === "string") {
        return [value];
      }
      if (typeof value === "function") {
        const samples: unknown[][] = [[2, 3], [["Luca"]], [["Luca", "Anna"]], ["1:00", "2:00"]];
        return samples.flatMap((args) => {
          try {
            const text: unknown = (value as (...args: unknown[]) => unknown)(...args);
            return typeof text === "string" ? [text] : [];
          } catch {
            return [];
          }
        });
      }
      return value !== null && typeof value === "object" ? Object.values(value).flatMap(texts) : [];
    };
    const italian = texts(stringsFor("it"));
    const english = texts(stringsFor("en"));
    expect(italian.length).toBeGreaterThan(100);
    expect(italian.filter((text) => /\bperson[ae]\b/i.test(text))).toEqual([]);
    expect(english.filter((text) => /\b(person|people)\b/i.test(text))).toEqual([]);
    expect(italian).toContain("Il ballerino seguito da Luca non balla in questa parte del video: Luca starà a guardare. Cambia il ballerino da seguire o dove iniziare e finire.");
  });

  it("tells the teacher that a refused download keeps the saved moves", () => {
    expect(stringsFor("it").errors.downloadRefused).toContain("restano salvati");
    expect(stringsFor("en").errors.downloadRefused).toContain("stay saved");
  });
});

describe("bib colours", () => {
  it("names every bib colour in every language", () => {
    for (const language of LANGUAGES) {
      const names = BIB_COLOURS.map((colour) => stringsFor(language).bibColours[colour]);
      expect(names.every((name) => /\S/.test(name)), language).toBe(true);
      expect(new Set(names).size, language).toBe(BIB_COLOURS.length);
    }
    expect(stringsFor("it").bibColours.yellow).toBe("Gialla");
    expect(stringsFor("en").bibColours.blue).toBe("Blue");
  });
});

describe("players and places", () => {
  it("counts players in both languages", () => {
    expect(stringsFor("it").playerCount(1)).toBe("1 giocatore");
    expect(stringsFor("it").playerCount(4)).toBe("4 giocatori");
    expect(stringsFor("en").playerCount(1)).toBe("1 player");
    expect(stringsFor("en").playerCount(3)).toBe("3 players");
  });

  it("names the places of the ranking", () => {
    expect([1, 2, 3, 4].map(stringsFor("it").place)).toEqual(["1°", "2°", "3°", "4°"]);
    expect([1, 2, 3, 4].map(stringsFor("en").place)).toEqual(["1st", "2nd", "3rd", "4th"]);
  });

  it("names unusual places the English way", () => {
    expect([11, 12, 13, 21, 22, 101, 0].map(stringsFor("en").place)).toEqual([
      "11th",
      "12th",
      "13th",
      "21st",
      "22nd",
      "101st",
      "0th",
    ]);
  });
});

describe("chooseLanguage", () => {
  it("keeps the language chosen last time", () => {
    expect(chooseLanguage("en", ["it-IT"])).toBe("en");
    expect(chooseLanguage("it", ["en-US"])).toBe("it");
  });

  it("follows an English system when nothing was chosen", () => {
    expect(chooseLanguage(null, ["en-US", "it"])).toBe("en");
    expect(chooseLanguage(undefined, ["EN"])).toBe("en");
  });

  it("defaults to Italian otherwise", () => {
    expect(DEFAULT_LANGUAGE).toBe("it");
    expect(chooseLanguage(null, [])).toBe("it");
    expect(chooseLanguage(null, ["de-DE", "en"])).toBe("it");
    expect(chooseLanguage("fr", ["it-IT"])).toBe("it");
    expect(chooseLanguage("", ["english"])).toBe("it");
  });
});

describe("isLanguage and otherLanguage", () => {
  it("recognises only the languages of the UI", () => {
    expect(isLanguage("it")).toBe(true);
    expect(isLanguage("en")).toBe(true);
    expect(isLanguage("EN")).toBe(false);
    expect(isLanguage(null)).toBe(false);
  });

  it("switches between the two languages", () => {
    expect(otherLanguage("it")).toBe("en");
    expect(otherLanguage("en")).toBe("it");
  });
});

describe("player names and results", () => {
  it("labels each player's name and bib field in both languages", () => {
    expect(stringsFor("it").playerNameLabel(3)).toBe("Nome del giocatore 3");
    expect(stringsFor("en").playerNameLabel(3)).toBe("Name of player 3");
    expect(stringsFor("it").bibLabel(2)).toBe("Pettorina del giocatore 2");
    expect(stringsFor("en").bibLabel(2)).toBe("Bib of player 2");
  });

  it("tells the teacher that names stay on this computer", () => {
    expect(stringsFor("it").playerNamesHint).toContain("solo su questo computer");
    expect(stringsFor("en").playerNamesHint).toContain("this computer only");
  });

  it("says how long a name may be", () => {
    expect(stringsFor("it").errors.nameTooLong).toContain("20");
    expect(stringsFor("en").errors.nameTooLong).toContain("20");
  });

  it("announces the winner", () => {
    expect(stringsFor("it").winner("Anna")).toBe("Vince Anna!");
    expect(stringsFor("en").winner("Anna")).toBe("Anna wins!");
  });

  it("names the end of the round and the results sequence's keys as games do, in each language", () => {
    const italian = stringsFor("it");
    const english = stringsFor("en");
    expect([italian.roundFinished, italian.resultsNext, italian.resultsSkip, italian.otherDance]).toEqual([
      "Fine!",
      "Avanti ▶",
      "Salta ▶▶",
      "Altro ballo",
    ]);
    expect([english.roundFinished, english.resultsNext, english.resultsSkip, english.otherDance]).toEqual([
      "Finish!",
      "Next ▶",
      "Skip ▶▶",
      "Another dance",
    ]);
  });

  it("announces a tie with every name, as a list of the language", () => {
    expect(stringsFor("it").tie(["Anna", "Luca"])).toBe("Pari merito: Anna e Luca!");
    expect(stringsFor("it").tie(["Anna", "Luca", "Sara"])).toBe("Pari merito: Anna, Luca e Sara!");
    expect(stringsFor("en").tie(["Anna", "Luca", "Sara"])).toBe("A tie: Anna, Luca and Sara!");
  });

  it("waits kindly for a player who is not there, and says who did not play", () => {
    expect(stringsFor("it").waitingForPlayer).toBe("Ti aspetto!");
    expect(stringsFor("en").waitingForPlayer).toBe("Waiting for you!");
    expect(stringsFor("it").didNotPlay).toBe("Non ha giocato");
    expect(stringsFor("en").didNotPlay).toBe("Did not play");
  });

  it("says how many moves the camera saw a player in", () => {
    expect(stringsFor("it").seenMoves(18, 24)).toBe("In pista per 18 mosse su 24");
    expect(stringsFor("en").seenMoves(18, 24)).toBe("On the floor for 18 of 24 moves");
  });

  it("names every judgement level and fun title in every language", () => {
    for (const language of LANGUAGES) {
      const strings = stringsFor(language);
      for (const level of JUDGEMENT_LEVELS) {
        expect(strings.levels[level], `${language}: ${level}`).toMatch(/\S/);
      }
      for (const title of FUN_TITLES) {
        expect(strings.funTitles[title], `${language}: ${title}`).toMatch(/\S/);
      }
      expect(new Set(FUN_TITLES.map((title) => strings.funTitles[title])).size).toBe(FUN_TITLES.length);
    }
  });
});

describe("the texts of the pause menu and the ready screen", () => {
  it("names the pause menu's choices as classic games do, in each language", () => {
    const it_ = stringsFor("it");
    const en = stringsFor("en");
    expect([it_.resume, it_.restart, it_.quit]).toEqual(["Riprendi", "Ricomincia", "Esci"]);
    expect([en.resume, en.restart, en.quit]).toEqual(["Resume", "Restart", "Quit"]);
  });

  it("never mentions a Stop button, which rounds no longer have", () => {
    for (const language of LANGUAGES) {
      const texts = stringsFor(language);
      for (const text of [texts.cameraFailedHint, texts.prompts.pause, texts.prompts.resume]) {
        expect(text, language).not.toMatch(/stop/i);
      }
    }
  });

  it("warns that quitting loses the round's points before asking for a yes", () => {
    expect(stringsFor("it").quitWarning).toContain("punti");
    expect(stringsFor("en").quitWarning).toContain("points");
    expect(stringsFor("it").quitYes).toMatch(/^Sì/);
    expect(stringsFor("en").quitNo).toMatch(/^No/);
  });

  it("sums the dance trim up from what was typed, start, end or both", () => {
    const it_ = stringsFor("it");
    const en = stringsFor("en");
    expect(it_.trimSummary("0:30", "2:40")).toBe("Da 0:30 a 2:40");
    expect(it_.trimSummary("0:30", "")).toBe("Da 0:30");
    expect(it_.trimSummary("", "2:40")).toBe("Fino a 2:40");
    expect(en.trimSummary("0:30", "2:40")).toBe("From 0:30 to 2:40");
    expect(en.trimSummary("", "90")).toBe("Until 90");
  });

  it("names the lobby's actions on a player card after the player", () => {
    expect(stringsFor("it").addPlayerLabel(3)).toBe("Aggiungi il giocatore 3");
    expect(stringsFor("it").removePlayerLabel(2)).toBe("Togli il giocatore 2");
    expect(stringsFor("en").addPlayerLabel(4)).toBe("Add player 4");
    expect(stringsFor("en").removePlayerLabel(2)).toBe("Remove player 2");
  });

  it("lists the settings tabs to check on the lobby's settings entry", () => {
    expect(stringsFor("it").settingsToCheck(["Chi seguiamo", "Webcam"])).toBe("Da controllare: Chi seguiamo, Webcam");
    expect(stringsFor("en").settingsToCheck(["Mirror"])).toBe("To check: Mirror");
  });

  it("names every tab of the dance settings, in every language", () => {
    for (const language of LANGUAGES) {
      const tabs = stringsFor(language).settingsTabs;
      expect(Object.keys(tabs).sort(), language).toEqual(["follow", "mirror", "players", "trim", "webcam"]);
      for (const label of Object.values(tabs)) {
        expect(label, language).toMatch(/\S/);
      }
    }
    expect(stringsFor("it").settingsTabs.follow).toBe("Chi seguiamo");
  });

  it("promises a download before analysing again only when the video is not in the playback cache", () => {
    const it_ = stringsFor("it");
    const en = stringsFor("en");
    expect(it_.libraryConfirmReanalyse("Waka", "3:20", false)).toBe(
      "Analizzare di nuovo «Waka»? Il video viene scaricato di nuovo e lo studio dei passi dura circa quanto il video (3:20). Le tue scelte (chi seguire, specchio, carte unite) restano dove possibile.",
    );
    expect(it_.libraryConfirmReanalyse("Waka", "3:20", true)).toBe(
      "Analizzare di nuovo «Waka»? Il video è già su questo computer: lo studio dei passi dura circa quanto il video (3:20). Le tue scelte (chi seguire, specchio, carte unite) restano dove possibile.",
    );
    expect(it_.libraryConfirmReanalyse("Waka", "3:20", true)).not.toMatch(/scaric/i);
    expect(en.libraryConfirmReanalyse("Waka", "3:20", true)).not.toMatch(/download/i);
    expect(en.libraryConfirmReanalyse("Waka", "3:20", false)).toContain("downloaded again");
  });

  it("never promises a download again on leaving the lobby: the video stays ready (ADR 0028)", () => {
    expect(stringsFor("it").leaveLobbyWarning).toBe(
      "Lo ritrovi nella libreria, pronto da ballare: il video resta su questo computer per 7 giorni.",
    );
    expect(stringsFor("en").leaveLobbyWarning).toBe(
      "You will find it in the library, ready to dance: the video stays on this computer for 7 days.",
    );
    for (const language of ["it", "en"] as const) {
      expect(stringsFor(language).leaveLobbyWarning, language).not.toMatch(/scaric|download/i);
    }
  });

  it("names the app version for the game menu, as it is told", () => {
    expect(stringsFor("it").appVersion("0.1.0")).toBe("Versione 0.1.0");
    expect(stringsFor("en").appVersion("0.1.0")).toBe("Version 0.1.0");
    expect(stringsFor("it").appVersion("0.1.0-alpha.1")).toBe("Versione 0.1.0-alpha.1");
  });

  it("asks before leaving the lobby with the safe answer first, in every language", () => {
    expect(stringsFor("it").leaveLobbyQuestion).toBe("Tornare alla libreria?");
    expect(stringsFor("it").leaveLobbyNo).toBe("No, resta");
    expect(stringsFor("en").leaveLobbyYes).toBe("Yes, back to the library");
  });
});
