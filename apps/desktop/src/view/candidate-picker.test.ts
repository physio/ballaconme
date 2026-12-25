// @vitest-environment happy-dom

import { afterEach, describe, expect, it, vi } from "vitest";

import { stringsFor } from "../i18n/strings";
import type { ShownSnapshot } from "../flow/candidate-snapshots";
import { samplePreparedChoreography, sampleThumbnailDataUrl } from "../ipc/fake-engine";
import type { Candidate, PreparedChoreography } from "../ipc/contract";
import {
  CANDIDATES_PER_PAGE,
  CandidatePicker,
  browserRepeat,
  cardsPerPage,
  pageCount,
  pageOfCard,
  pickerOrder,
  snapshotPicture,
} from "./candidate-picker";
import { OPTIONS_EVENT } from "./navigator";

const strings = stringsFor("it");

afterEach(() => {
  vi.useRealTimers();
});

describe("browserRepeat", () => {
  it("ticks every interval until the tick says to stop", () => {
    vi.useFakeTimers();
    let ticks = 0;
    browserRepeat(100, () => {
      ticks += 1;
      return ticks < 3;
    });
    vi.advanceTimersByTime(99);
    expect(ticks).toBe(0);
    vi.advanceTimersByTime(1000);
    expect(ticks).toBe(3);
  });
});

/** A candidate `trackId`, brief when `hidden`, joining `parts`, by re-linking when `automaticJoin`. */
function candidate(
  trackId: number,
  hidden: boolean,
  proposed = false,
  parts: number[] = [],
  automaticJoin = false,
): Candidate {
  return {
    trackId,
    screenTimeSecs: hidden ? 4 : 120,
    proposed,
    hidden,
    poses: [],
    parts,
    automaticJoin,
    stagePosition: null,
    danceSegments: [],
  };
}

/** The sample preparation with `candidates`, the first being the reference dancer. */
function preparedWith(candidates: Candidate[], referenceDancer = candidates[0]!.trackId): PreparedChoreography {
  return { ...samplePreparedChoreography(), candidates, referenceDancer };
}

describe("pickerOrder", () => {
  it("puts the offered candidates first and the brief ones after, each in the engine's order", () => {
    const order = pickerOrder([
      candidate(4, false, true),
      candidate(7, true),
      candidate(2, false),
      candidate(9, true),
    ]);
    expect(order.map((shown) => shown.trackId)).toEqual([4, 2, 7, 9]);
  });

  it("keeps the engine's order when nobody is brief, and gives nothing for no candidates", () => {
    expect(pickerOrder([candidate(1, false, true), candidate(0, false)]).map((c) => c.trackId)).toEqual([
      1, 0,
    ]);
    expect(pickerOrder([])).toEqual([]);
  });
});

describe("pageCount", () => {
  it("fits a row of cards on one page, and more on as many pages as they need", () => {
    expect(pageCount(1)).toBe(1);
    expect(pageCount(CANDIDATES_PER_PAGE)).toBe(1);
    expect(pageCount(CANDIDATES_PER_PAGE + 1)).toBe(2);
    expect(pageCount(30, 6)).toBe(5);
  });

  it("has one page for no cards, or for a count or page size that makes no sense", () => {
    expect(pageCount(0)).toBe(1);
    expect(pageCount(Number.NaN)).toBe(1);
    expect(pageCount(10, 0)).toBe(1);
    expect(pageCount(10, 2.5)).toBe(1);
  });
});

describe("cardsPerPage", () => {
  it("fits as many cards as the row's width holds, gaps included", () => {
    // Six 200 px cards and five 16 px gaps take 1280 px.
    expect(cardsPerPage(1280, 200, 16)).toBe(6);
    expect(cardsPerPage(1279, 200, 16)).toBe(5);
    expect(cardsPerPage(900, 187, 16)).toBe(4);
  });

  it("never shows more than a row of six, however wide the window", () => {
    expect(cardsPerPage(5000, 200, 16)).toBe(CANDIDATES_PER_PAGE);
  });

  it("keeps one card a page when even one does not fit", () => {
    expect(cardsPerPage(120, 200, 16)).toBe(1);
    expect(cardsPerPage(200, 200, 16)).toBe(1);
  });

  it("treats a missing or nonsensical gap as none", () => {
    expect(cardsPerPage(600, 200, Number.NaN)).toBe(3);
    expect(cardsPerPage(600, 200, -10)).toBe(3);
  });

  it("gives the most for sizes not measured yet: a hidden tab measures zero", () => {
    expect(cardsPerPage(0, 200, 16)).toBe(CANDIDATES_PER_PAGE);
    expect(cardsPerPage(1280, 0, 16)).toBe(CANDIDATES_PER_PAGE);
    expect(cardsPerPage(Number.NaN, 200, 16)).toBe(CANDIDATES_PER_PAGE);
    expect(cardsPerPage(1280, Number.POSITIVE_INFINITY, 16)).toBe(CANDIDATES_PER_PAGE);
  });
});

describe("pageOfCard", () => {
  it("puts each card on its page", () => {
    expect(pageOfCard(0, 6)).toBe(0);
    expect(pageOfCard(5, 6)).toBe(0);
    expect(pageOfCard(6, 6)).toBe(1);
    expect(pageOfCard(13, 6)).toBe(2);
  });

  it("gives the first page for no card", () => {
    expect(pageOfCard(-1)).toBe(0);
    expect(pageOfCard(1.5)).toBe(0);
    expect(pageOfCard(3, 0)).toBe(0);
  });
});

describe("CandidatePicker", () => {
  function picker(): {
    picker: CandidatePicker;
    chosen: number[];
    joined: number[][];
    separated: number[];
    tick: () => boolean;
  } {
    const chosen: number[] = [];
    const joined: number[][] = [];
    const separated: number[] = [];
    let tick: () => boolean = () => true;
    const created = new CandidatePicker(
      strings,
      {
        select: (trackId) => chosen.push(trackId),
        join: (trackIds) => joined.push(trackIds),
        separate: (trackId) => separated.push(trackId),
      },
      (_ms, next) => {
        tick = next;
      },
    );
    return { picker: created, chosen, joined, separated, tick: () => tick() };
  }

  function card(shown: CandidatePicker, trackId: number): HTMLButtonElement {
    return shown.root.querySelector<HTMLButtonElement>(`button.candidate[data-track-id="${trackId}"]`)!;
  }

  function control(shown: CandidatePicker, selector: string): HTMLButtonElement {
    return shown.root.querySelector<HTMLButtonElement>(selector)!;
  }

  describe("joining the cards of the same person", () => {
    it("offers to join cards, and joins those the teacher picks", () => {
      const { picker: shown, chosen, joined } = picker();
      shown.update(
        preparedWith([candidate(1, false, true), candidate(2, false), candidate(4, false)]),
        null,
      );
      const same = control(shown, ".candidate-same");
      const bar = shown.root.querySelector<HTMLElement>(".candidate-join-bar")!;
      expect(same.hidden).toBe(false);
      expect(same.textContent).toBe(strings.samePerson);
      expect(same.title).toBe(strings.samePersonHint);
      expect(bar.hidden).toBe(true);

      expect(shown.picking).toBe(false);
      same.click();
      expect(same.hidden).toBe(true);
      expect(bar.hidden).toBe(false);
      expect(shown.picking).toBe(true);
      const confirm = control(shown, ".candidate-join");
      expect(confirm.title, "the hint is the description band's, and the button's tooltip").toBe(
        strings.joinHint,
      );
      expect(confirm.textContent).toBe(strings.joinCandidates(0));
      expect(confirm.disabled).toBe(true);
      expect(card(shown, 1).getAttribute("aria-pressed")).toBe("false");
      expect(card(shown, 1).classList.contains("selected")).toBe(false);

      card(shown, 4).click();
      expect(confirm.textContent).toBe(strings.joinCandidates(1));
      expect(confirm.disabled, "one card is not enough").toBe(true);
      card(shown, 2).click();
      expect(confirm.textContent).toBe(strings.joinCandidates(2));
      expect(confirm.disabled).toBe(false);
      expect(card(shown, 2).classList.contains("picked")).toBe(true);
      expect(card(shown, 2).getAttribute("aria-pressed")).toBe("true");
      expect(chosen, "picking chooses nobody").toEqual([]);

      confirm.click();
      expect(joined).toEqual([[2, 4]]);
      expect(bar.hidden, "back to choosing").toBe(true);
      expect(same.hidden).toBe(false);
      card(shown, 2).click();
      expect(chosen).toEqual([2]);
    });

    it("unpicks a card tapped again, and cancels without joining", () => {
      const { picker: shown, chosen, joined } = picker();
      shown.update(preparedWith([candidate(1, false, true), candidate(2, false)]), null);
      control(shown, ".candidate-same").click();
      card(shown, 1).click();
      card(shown, 2).click();
      card(shown, 2).click();
      expect(control(shown, ".candidate-join").textContent).toBe(strings.joinCandidates(1));
      expect(card(shown, 2).classList.contains("picked")).toBe(false);
      control(shown, ".candidate-join-cancel").click();
      expect(joined).toEqual([]);
      expect(chosen).toEqual([]);
      expect(shown.root.querySelector<HTMLElement>(".candidate-join-bar")!.hidden).toBe(true);
      expect(card(shown, 1).classList.contains("selected"), "the reference dancer shows again").toBe(
        true,
      );
      expect(card(shown, 1).classList.contains("picked")).toBe(false);
    });

    it("lets the teacher join brief candidates once everyone is shown", () => {
      const { picker: shown, joined } = picker();
      shown.update(
        preparedWith([candidate(1, false, true), candidate(2, true), candidate(3, true)]),
        null,
      );
      control(shown, ".candidate-same").click();
      control(shown, ".candidate-toggle").click();
      expect(shown.trackIds).toEqual([1, 2, 3]);
      card(shown, 3).click();
      card(shown, 2).click();
      control(shown, ".candidate-join").click();
      expect(joined).toEqual([[2, 3]]);
    });

    it("shows how many parts a joined card joins, and separates it", () => {
      const { picker: shown, chosen, separated } = picker();
      shown.update(
        preparedWith([candidate(1, false, true, [1, 4, 6]), candidate(2, false)]),
        null,
      );
      const separate = shown.root.querySelectorAll<HTMLButtonElement>(".candidate-separate");
      expect(separate).toHaveLength(1);
      expect(separate[0]!.textContent).toBe(strings.joinedBadge(3));
      expect(separate[0]!.title).toBe(`${strings.joinedCandidate(3)}: ${strings.separateCandidateHint}`);
      expect(separate[0]!.getAttribute("aria-label")).toBe(
        `${strings.separateCandidate}: ${strings.joinedCandidate(3)}`,
      );
      separate[0]!.click();
      expect(separated).toEqual([1]);
      expect(chosen, "separating chooses nobody").toEqual([]);

      control(shown, ".candidate-same").click();
      expect(separate[0]!.hidden, "no separating while picking").toBe(true);
    });

    it("captions a card with the name only, its other facts left to the description band", () => {
      const { picker: shown } = picker();
      shown.update(preparedWith([candidate(1, false, true, [1, 4], true), candidate(2, false)]), null);
      const caption = card(shown, 1).querySelector(".candidate-caption")!;
      expect([...caption.children].map((line) => line.className)).toEqual(["candidate-name"]);
      // "Consigliata" sits on the picture, not in the caption.
      expect(card(shown, 1).querySelector(".candidate-picture .candidate-badge")!.textContent).toBe(
        strings.proposedCandidate,
      );
      // The facts the caption no longer has: for the band, and for assistive technologies.
      const facts = [strings.candidate(1), strings.autoJoinedCandidate(2), strings.candidateScreenTime("2:00")];
      expect(card(shown, 1).getAttribute("aria-description")).toBe(facts.join(" · "));
      expect(card(shown, 2).getAttribute("aria-description")).toBe(
        [strings.candidate(2), strings.candidateScreenTime("2:00")].join(" · "),
      );
    });

    it("tells the facts of the card the selection is on, and none elsewhere", () => {
      const { picker: shown } = picker();
      document.body.append(shown.root);
      shown.update(preparedWith([candidate(1, false, true, [1, 4, 6]), candidate(2, false)]), null);
      expect(shown.selectedFacts()).toBeNull();
      card(shown, 1).focus();
      expect(shown.selectedFacts()).toBe(
        [strings.candidate(1), strings.joinedCandidate(3), strings.candidateScreenTime("2:00")].join(" · "),
      );
      control(shown, ".candidate-same").focus();
      expect(shown.selectedFacts()).toBeNull();
      shown.root.remove();
    });

    it("separates the selected joined card with the options key, and only a joined one", () => {
      const { picker: shown, separated } = picker();
      document.body.append(shown.root);
      shown.update(preparedWith([candidate(1, false, true, [1, 4]), candidate(2, false)]), null);
      const options = (target: HTMLElement) => {
        const event = new CustomEvent(OPTIONS_EVENT, { bubbles: true, cancelable: true });
        target.dispatchEvent(event);
        return event.defaultPrevented;
      };
      expect(card(shown, 1).dataset.promptOptions).toBe("separate");
      expect(card(shown, 2).dataset.promptOptions).toBeUndefined();
      card(shown, 2).focus();
      expect(options(card(shown, 2)), "nothing to separate").toBe(false);
      card(shown, 1).focus();
      expect(options(card(shown, 1))).toBe(true);
      expect(separated).toEqual([1]);
      shown.root.remove();
    });

    it("keeps the join badge out of the arrows' way and the selection where it is on a click", () => {
      const { picker: shown } = picker();
      shown.update(preparedWith([candidate(1, false, true, [1, 4]), candidate(2, false)]), null);
      const badge = control(shown, ".candidate-separate");
      expect(badge.tabIndex).toBe(-1);
      expect(badge.dataset.navSkip).toBe("");
      const press = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
      badge.dispatchEvent(press);
      expect(press.defaultPrevented).toBe(true);
    });

    it("tells a card re-linking joined across camera cuts, and separates it like any other", () => {
      const { picker: shown, separated } = picker();
      shown.update(
        preparedWith([candidate(1, false, true, [1, 4, 6], true), candidate(2, false, false, [2, 5])]),
        null,
      );
      expect(card(shown, 1).getAttribute("aria-description")).toContain(strings.autoJoinedCandidate(3));
      expect(card(shown, 2).getAttribute("aria-description")).toContain(strings.joinedCandidate(2));
      const separate = shown.root.querySelectorAll<HTMLButtonElement>(".candidate-separate");
      expect(separate).toHaveLength(2);
      expect(separate[0]!.title).toContain(strings.autoJoinedCandidate(3));
      separate[0]!.click();
      expect(separated).toEqual([1]);
    });

    it("blocks every card and action while the engine joins or separates", () => {
      const { picker: shown, chosen, separated } = picker();
      const prepared = preparedWith([candidate(1, false, true, [1, 4]), candidate(2, false)]);
      shown.update(prepared, null, true);
      expect(card(shown, 2).disabled).toBe(true);
      expect(control(shown, ".candidate-same").disabled).toBe(true);
      expect(control(shown, ".candidate-separate").disabled).toBe(true);
      expect(shown.root.querySelector(".candidate-status")!.textContent).toBe(
        strings.regroupingCandidates,
      );
      card(shown, 2).click();
      control(shown, ".candidate-separate").click();
      expect(chosen).toEqual([]);
      expect(separated).toEqual([]);
      shown.update(prepared, null, false);
      expect(card(shown, 2).disabled).toBe(false);
      expect(shown.root.querySelector<HTMLElement>(".candidate-status")!.hidden).toBe(true);
    });

    it("stops picking when the candidates change, keeping everyone shown after a join", () => {
      const { picker: shown } = picker();
      const before = preparedWith([candidate(1, false, true), candidate(2, true), candidate(3, true)]);
      shown.update(before, null);
      control(shown, ".candidate-toggle").click();
      control(shown, ".candidate-same").click();
      card(shown, 2).click();
      shown.update(before, null, true);
      shown.update(
        preparedWith([candidate(1, false, true), candidate(2, false, false, [2, 3]), candidate(5, true)]),
        null,
      );
      expect(shown.root.querySelector<HTMLElement>(".candidate-join-bar")!.hidden).toBe(true);
      expect(shown.trackIds, "everyone stays shown").toEqual([1, 2, 5]);
      expect(card(shown, 2).classList.contains("picked")).toBe(false);
    });
  });

  describe("pages of cards", () => {
    /** `count` offered candidates, tracks 0 to `count - 1`. */
    function many(count: number, referenceDancer = 0): PreparedChoreography {
      return preparedWith(
        Array.from({ length: count }, (_, trackId) => candidate(trackId, false, trackId === 0)),
        referenceDancer,
      );
    }

    it("shows one row of cards at a time, with arrows and the page when there are more", () => {
      const { picker: shown } = picker();
      shown.update(many(CANDIDATES_PER_PAGE + 2), null);
      expect(shown.trackIds).toHaveLength(CANDIDATES_PER_PAGE + 2);
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3, 4, 5]);
      expect(control(shown, ".candidate-page-arrow.next").disabled).toBe(false);
      expect(control(shown, ".candidate-page-arrow.next").classList.contains("inactive")).toBe(false);
      expect(control(shown, ".candidate-page").textContent).toBe(strings.candidatesPage(1, 2));
      control(shown, ".candidate-page-arrow.next").click();
      expect(shown.trackIdsOnPage).toEqual([6, 7]);
      expect(control(shown, ".candidate-page").textContent).toBe(strings.candidatesPage(2, 2));
      // Past the last page, back to the first.
      control(shown, ".candidate-page-arrow.next").click();
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3, 4, 5]);
      control(shown, ".candidate-page-arrow.previous").click();
      expect(shown.trackIdsOnPage).toEqual([6, 7]);
    });

    it("keeps the arrows' place but makes them unreachable when the cards fit one row", () => {
      const { picker: shown } = picker();
      shown.update(many(CANDIDATES_PER_PAGE), null);
      for (const selector of [".candidate-page-arrow.previous", ".candidate-page-arrow.next"]) {
        const arrow = control(shown, selector);
        expect(arrow.hidden, selector).toBe(false);
        expect(arrow.classList.contains("inactive"), selector).toBe(true);
        expect(arrow.disabled, selector).toBe(true);
        expect(arrow.getAttribute("aria-hidden"), selector).toBe("true");
      }
      expect(control(shown, ".candidate-page").hidden).toBe(true);
    });

    /** Pretends the row is `rowWidth` pixels wide and each card `cardWidth`, as the browser lays them out. */
    function measured(shown: CandidatePicker, rowWidth: number, cardWidth: number): void {
      const track = shown.root.querySelector<HTMLElement>(".candidate-track")!;
      Object.defineProperty(track, "clientWidth", { configurable: true, get: () => rowWidth });
      track.style.columnGap = "16px";
      for (const slot of shown.root.querySelectorAll<HTMLElement>(".candidate-slot")) {
        Object.defineProperty(slot, "offsetWidth", {
          configurable: true,
          get: () => (slot.hidden ? 0 : cardWidth),
        });
      }
    }

    it("shows fewer cards a page when the row is too narrow for six, rather than squeezing them", () => {
      const { picker: shown } = picker();
      shown.update(many(CANDIDATES_PER_PAGE), null);
      measured(shown, 900, 187);
      shown.fitToRow();
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3]);
      expect(control(shown, ".candidate-page").textContent).toBe(strings.candidatesPage(1, 2));
      expect(control(shown, ".candidate-page-arrow.next").disabled).toBe(false);
      control(shown, ".candidate-page-arrow.next").click();
      expect(shown.trackIdsOnPage).toEqual([4, 5]);
      // Wide again: one page of six.
      measured(shown, 1400, 187);
      shown.fitToRow();
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3, 4, 5]);
      expect(control(shown, ".candidate-page").hidden).toBe(true);
    });

    it("keeps the reference dancer on show when the cards a page change", () => {
      const { picker: shown } = picker();
      shown.update(many(CANDIDATES_PER_PAGE, 5), null);
      measured(shown, 600, 187);
      shown.fitToRow();
      expect(shown.trackIdsOnPage).toEqual([3, 4, 5]);
    });

    it("keeps the selected card on show when the cards a page change", () => {
      const { picker: shown } = picker();
      document.body.append(shown.root);
      shown.update(many(CANDIDATES_PER_PAGE), null);
      card(shown, 4).focus();
      measured(shown, 400, 187);
      shown.fitToRow();
      expect(shown.trackIdsOnPage).toEqual([4, 5]);
      shown.root.remove();
    });

    it("changes nothing while the row is not on show, and measures zero", () => {
      const { picker: shown } = picker();
      shown.update(many(CANDIDATES_PER_PAGE + 1), null);
      measured(shown, 0, 0);
      shown.fitToRow();
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3, 4, 5]);
    });

    it("opens on the page of the reference dancer", () => {
      const { picker: shown } = picker();
      shown.update(many(14, 13), null);
      expect(shown.trackIdsOnPage).toEqual([12, 13]);
    });

    it("pages through everyone once everyone is shown", () => {
      const { picker: shown } = picker();
      const candidates = [
        ...Array.from({ length: 4 }, (_, trackId) => candidate(trackId, false, trackId === 0)),
        ...Array.from({ length: 5 }, (_, at) => candidate(10 + at, true)),
      ];
      shown.update(preparedWith(candidates), null);
      expect(control(shown, ".candidate-page-arrow.next").disabled).toBe(true);
      control(shown, ".candidate-toggle").click();
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3, 10, 11]);
      control(shown, ".candidate-page-arrow.next").click();
      expect(shown.trackIdsOnPage).toEqual([12, 13, 14]);
      // Showing fewer again goes back to the only page left.
      control(shown, ".candidate-toggle").click();
      expect(shown.trackIdsOnPage).toEqual([0, 1, 2, 3]);
    });
  });

  it("puts every action on one line under the row of cards, and nothing between them", () => {
    const { picker: shown } = picker();
    shown.update(samplePreparedChoreography(), null);
    const parts = [...shown.root.children].map((child) => child.className);
    expect(parts).toEqual(["candidates-legend", "candidate-row", "candidate-actions"]);
    const actions = shown.root.querySelector(".candidate-actions")!;
    for (const selector of [".candidate-same", ".candidate-join-bar", ".candidate-toggle", ".candidate-page", ".candidate-status"]) {
      expect(actions.querySelector(selector), selector).not.toBeNull();
    }
    const row = shown.root.querySelector(".candidate-row")!;
    const [previous, track, next] = [...row.children];
    expect(row.children).toHaveLength(3);
    expect(previous!.classList.contains("previous")).toBe(true);
    expect(track!.className).toBe("candidate-track");
    expect(next!.classList.contains("next")).toBe(true);
  });

  it("lists the candidates in the engine's order and reports clicks", () => {
    const { picker: shown, chosen } = picker();
    shown.update(samplePreparedChoreography(), null);
    expect(shown.trackIds).toEqual([3, 0]);
    shown.root.querySelectorAll<HTMLButtonElement>("button.candidate")[1]!.click();
    expect(chosen).toEqual([0]);
  });

  it("keeps its cards while the candidates stay the same", () => {
    const { picker: shown } = picker();
    const prepared = samplePreparedChoreography();
    shown.update(prepared, null);
    const first = shown.root.querySelector("button");
    shown.update({ ...prepared, referenceDancer: 0 }, null);
    expect(shown.root.querySelector("button")).toBe(first);
  });

  it("hides itself for a single candidate, and shows nothing for none", () => {
    const { picker: shown } = picker();
    const prepared = samplePreparedChoreography();
    shown.update({ ...prepared, candidates: prepared.candidates.slice(0, 1) }, null);
    expect(shown.root.hidden).toBe(true);
    shown.update({ ...prepared, candidates: [] }, null);
    expect(shown.root.hidden).toBe(true);
    expect(shown.trackIds).toEqual([]);
  });

  it("hides the brief candidates until the teacher asks to show everyone", () => {
    const { picker: shown, chosen } = picker();
    shown.update(samplePreparedChoreography(), null);
    const toggle = shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!;
    expect(shown.trackIds).toEqual([3, 0]);
    expect(toggle.hidden).toBe(false);
    expect(toggle.textContent).toBe(strings.showEveryoneCandidates(1));
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(toggle.title).toBe(strings.briefCandidatesHint);

    toggle.click();
    expect(shown.trackIds).toEqual([3, 0, 5]);
    expect(toggle.textContent).toBe(strings.showFewerCandidates);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    const revealed = shown.root.querySelector<HTMLButtonElement>('button[data-track-id="5"]')!;
    expect(revealed.textContent).toContain(strings.candidate(3));
    revealed.click();
    expect(chosen).toEqual([5]);

    toggle.click();
    expect(shown.trackIds).toEqual([3, 0]);
  });

  it("numbers the offered candidates first, whether everyone is shown or not", () => {
    const { picker: shown } = picker();
    shown.update(preparedWith([candidate(1, false, true), candidate(2, true), candidate(3, false)]), null);
    const name = (trackId: number) =>
      shown.root.querySelector(`button[data-track-id="${trackId}"] .candidate-name`)!.textContent;
    expect(shown.trackIds).toEqual([1, 3]);
    expect(name(1)).toBe(strings.candidate(1));
    expect(name(3)).toBe(strings.candidate(2));
    expect(name(2)).toBe(strings.candidate(3));
  });

  it("always shows the reference dancer, even a brief one, and offers no toggle without others", () => {
    const { picker: shown } = picker();
    const candidates = [candidate(1, false, true), candidate(2, true)];
    shown.update(preparedWith(candidates, 2), null);
    expect(shown.trackIds).toEqual([1, 2]);
    expect(shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.hidden).toBe(true);
  });

  it("offers no toggle when nobody is brief", () => {
    const { picker: shown } = picker();
    shown.update(preparedWith([candidate(1, false, true), candidate(2, false)]), null);
    expect(shown.trackIds).toEqual([1, 2]);
    expect(shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.hidden).toBe(true);
  });

  it("shows the picker with the toggle when everyone else is brief", () => {
    const { picker: shown } = picker();
    shown.update(preparedWith([candidate(1, false, true), candidate(2, true), candidate(3, true)]), null);
    expect(shown.root.hidden).toBe(false);
    expect(shown.trackIds).toEqual([1]);
    expect(shown.root.querySelector(".candidate-toggle")!.textContent).toBe(
      strings.showEveryoneCandidates(2),
    );
  });

  it("hides everyone brief again for another video", () => {
    const { picker: shown } = picker();
    shown.update(samplePreparedChoreography(), null);
    shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.click();
    expect(shown.trackIds).toEqual([3, 0, 5]);
    shown.update(samplePreparedChoreography(), null);
    expect(shown.trackIds).toEqual([3, 0]);
  });

  it("keeps everyone shown while the teacher picks among them", () => {
    const { picker: shown } = picker();
    const prepared = samplePreparedChoreography();
    shown.update(prepared, null);
    shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.click();
    shown.update(prepared, 5);
    shown.update({ ...prepared, referenceDancer: 5 }, null);
    expect(shown.trackIds).toEqual([3, 0, 5]);
  });

  it("keeps animating until it has been on the page and left it", () => {
    const { picker: shown, tick } = picker();
    shown.update(samplePreparedChoreography(), null);
    expect(tick()).toBe(true);
    document.body.append(shown.root);
    expect(tick()).toBe(true);
    shown.root.remove();
    expect(tick()).toBe(false);
  });

  describe("candidate snapshots", () => {
    const picture: ShownSnapshot = { dataUrl: sampleThumbnailDataUrl(), highlight: null };
    const framed: ShownSnapshot = {
      dataUrl: sampleThumbnailDataUrl(),
      highlight: { left: 0.25, top: 0.125, width: 0.5, height: 0.75 },
    };

    function cards(shown: CandidatePicker): HTMLButtonElement[] {
      return [...shown.root.querySelectorAll<HTMLButtonElement>("button.candidate")];
    }

    it("shows skeletons while the snapshots load", () => {
      const { picker: shown } = picker();
      shown.update(samplePreparedChoreography(), null);
      for (const card of cards(shown)) {
        expect(card.dataset.picture).toBe("loading");
        expect(card.querySelector("canvas")).not.toBeNull();
        expect(card.querySelector("img")).toBeNull();
      }
    });

    it("shows each candidate's snapshot instead of their skeleton once it comes", () => {
      const { picker: shown, chosen } = picker();
      shown.update(samplePreparedChoreography(), null);
      shown.showSnapshots(new Map([[3, picture]]));
      const [first, second] = cards(shown);
      expect(first!.dataset.picture).toBe("snapshot");
      expect(first!.querySelector("canvas")).toBeNull();
      const image = first!.querySelector<HTMLImageElement>("img.candidate-snapshot-image")!;
      expect(image.src).toBe(picture.dataUrl);
      expect(image.alt).toBe("");
      expect(first!.querySelector(".candidate-highlight")).toBeNull();
      expect(second!.dataset.picture).toBe("loading");
      expect(second!.querySelector("canvas")).not.toBeNull();
      first!.click();
      expect(chosen, "the card stays a button").toEqual([3]);
    });

    it("keeps the skeleton of a candidate without a snapshot", () => {
      const { picker: shown } = picker();
      shown.update(samplePreparedChoreography(), null);
      shown.showSnapshots(new Map([[3, null]]));
      const [first] = cards(shown);
      expect(first!.dataset.picture).toBe("skeleton");
      expect(first!.querySelector("canvas")).not.toBeNull();
      expect(first!.querySelector("img")).toBeNull();
    });

    it("frames the candidate when others are close by", () => {
      const frame = snapshotPicture(framed, () => undefined);
      const mark = frame.querySelector<HTMLElement>(".candidate-highlight")!;
      expect(mark.style.left).toBe("25%");
      expect(mark.style.top).toBe("12.5%");
      expect(mark.style.width).toBe("50%");
      expect(mark.style.height).toBe("75%");
    });

    it("keeps the frame inside the picture", () => {
      const frame = snapshotPicture(
        { dataUrl: picture.dataUrl, highlight: { left: -0.1, top: 0, width: 1.5, height: 1 } },
        () => undefined,
      );
      const mark = frame.querySelector<HTMLElement>(".candidate-highlight")!;
      expect(mark.style.left).toBe("0%");
      expect(mark.style.width).toBe("100%");
    });

    it("falls back to the skeleton when the picture cannot be shown, for good", () => {
      const { picker: shown } = picker();
      const prepared = samplePreparedChoreography();
      shown.update(prepared, null);
      const snapshots = new Map([[3, picture]]);
      shown.showSnapshots(snapshots);
      const [first] = cards(shown);
      first!.querySelector("img")!.dispatchEvent(new Event("error"));
      expect(first!.dataset.picture).toBe("skeleton");
      expect(first!.querySelector("canvas")).not.toBeNull();
      shown.update({ ...prepared, referenceDancer: 0 }, null);
      shown.showSnapshots(snapshots);
      expect(first!.querySelector("img")).toBeNull();
    });

    it("gives the snapshots loaded before to cards made later", () => {
      const { picker: shown } = picker();
      shown.showSnapshots(new Map([[0, picture]]));
      shown.update(samplePreparedChoreography(), null);
      const [, second] = cards(shown);
      expect(second!.dataset.picture).toBe("snapshot");
    });

    it("goes back to the skeletons when the snapshots are forgotten", () => {
      const { picker: shown } = picker();
      shown.update(samplePreparedChoreography(), null);
      shown.showSnapshots(new Map([[3, picture]]));
      shown.showSnapshots(new Map());
      const [first] = cards(shown);
      expect(first!.dataset.picture).toBe("loading");
      expect(first!.querySelector("canvas")).not.toBeNull();
      expect(first!.querySelector("img")).toBeNull();
    });
  });
});
