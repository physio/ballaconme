/**
 * The choice of the reference dancer on the ready screen: one card per candidate, with their
 * candidate snapshot (a small picture cut from the prepared video, framed when others are close
 * by) once it is loaded, and an animated skeleton drawn from keypoints until then, or when there
 * is none.
 */

import type { ShownSnapshot } from "../flow/candidate-snapshots";
import type { Candidate, PreparedChoreography } from "../ipc/contract";
import { formatClock } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { SkeletonCanvas } from "../overlay/skeleton";
import {
  THUMBNAIL_STEP_MS,
  drawThumbnail,
  thumbnailBounds,
  thumbnailPose,
  type Bounds,
} from "../overlay/thumbnail";
import { button, el, setMessage } from "./dom";
import { onBack, onOptions } from "./navigator";

/**
 * Calls `tick` every `ms` milliseconds until it returns `false`, like `setInterval`.
 * Replaceable in tests.
 */
export type Repeat = (ms: number, tick: () => boolean) => void;

/** The browser's `setInterval`. */
export const browserRepeat: Repeat = (ms, tick) => {
  const handle = globalThis.setInterval(() => {
    if (!tick()) {
      globalThis.clearInterval(handle);
    }
  }, ms);
};

/** The colour of the thumbnails' skeletons. */
export const THUMBNAIL_COLOR = "#2fd8ff";

/** A share in [0, 1] as a CSS percentage. */
function percent(share: number): string {
  return `${Math.min(Math.max(share, 0), 1) * 100}%`;
}

/**
 * The picture of a candidate snapshot, with a frame around the candidate when it has a highlight:
 * the rest of the picture is dimmed.
 */
export function snapshotPicture(snapshot: ShownSnapshot, onError: () => void): HTMLElement {
  const frame = el("div", "candidate-snapshot");
  const image = el("img", "candidate-snapshot-image");
  image.alt = "";
  image.decoding = "async";
  image.draggable = false;
  image.addEventListener("error", onError);
  image.src = snapshot.dataUrl;
  frame.append(image);
  if (snapshot.highlight !== null) {
    const { left, top, width, height } = snapshot.highlight;
    const mark = el("div", "candidate-highlight");
    mark.style.left = percent(left);
    mark.style.top = percent(top);
    mark.style.width = percent(width);
    mark.style.height = percent(height);
    frame.append(mark);
  }
  return frame;
}

/** What a candidate card asks of the picker. */
interface CardActions {
  /** The card was clicked: chosen as the reference dancer, or picked to join. */
  click(trackId: number): void;
  /** The joined card's "separate" button was clicked. */
  separate(trackId: number): void;
}

/**
 * One candidate: their picture (with "Consigliata" on it for the proposed one), and their name
 * under it. How long they are on screen and how many parts they join are told by the description
 * band when the card is selected (`facts`): less text on the card, in large type (ADR 0025). A
 * card the teacher or the engine joined from several parts carries "🔗 N ✕" in its corner, which
 * separates it again, as O (the options key) does on the selected card. The picture takes the
 * height the row leaves (see `styles.css`), so that the card never grows past the tab.
 */
class CandidateCard {
  /** The card and, for a joined candidate, its "separate" button below it. */
  readonly root = el("div", "candidate-slot");
  /** What the description band says when the card is selected: name, parts joined, screen time. */
  readonly facts: string;
  readonly button: HTMLButtonElement;
  private readonly separate: HTMLButtonElement | undefined;
  private readonly canvas = el("canvas", "candidate-skeleton");
  private readonly bounds: Bounds | null;
  /** The candidate snapshot on show, instead of the skeleton, or `undefined`. */
  private snapshot: ShownSnapshot | null | undefined;
  private picture: HTMLElement | undefined;
  /** A snapshot whose picture could not be shown: the skeleton shows instead. */
  private broken: ShownSnapshot | undefined;

  constructor(
    strings: Strings,
    readonly candidate: Candidate,
    number: number,
    actions: CardActions,
  ) {
    this.button = el("button", "candidate");
    this.button.type = "button";
    this.button.dataset.trackId = String(candidate.trackId);
    this.button.addEventListener("click", () => actions.click(candidate.trackId));
    this.bounds = thumbnailBounds(candidate.poses);
    this.canvas.setAttribute("aria-hidden", "true");
    const check = el("span", "candidate-check", "✓");
    check.setAttribute("aria-hidden", "true");
    const picture = el("span", "candidate-picture");
    picture.append(this.canvas);
    if (candidate.proposed) {
      picture.append(el("span", "candidate-badge", strings.proposedCandidate));
    }
    const facts = [strings.candidate(number)];
    const joined =
      candidate.parts.length === 0
        ? null
        : candidate.automaticJoin
          ? strings.autoJoinedCandidate(candidate.parts.length)
          : strings.joinedCandidate(candidate.parts.length);
    if (joined !== null) {
      facts.push(joined);
    }
    facts.push(strings.candidateScreenTime(formatClock(candidate.screenTimeSecs)));
    this.facts = facts.join(" · ");
    const caption = el("span", "candidate-caption");
    caption.append(el("span", "candidate-name", strings.candidate(number)));
    this.button.setAttribute("aria-description", this.facts);
    this.button.append(check, picture, caption);
    this.root.append(this.button);
    if (joined !== null) {
      // O separates the selected card; the badge does it for the mouse and touch.
      this.button.dataset.promptOptions = "separate";
      this.separate = button("candidate-separate", strings.joinedBadge(candidate.parts.length), () =>
        actions.separate(candidate.trackId),
      );
      this.separate.title = `${joined}: ${strings.separateCandidateHint}`;
      this.separate.setAttribute("aria-label", `${strings.separateCandidate}: ${joined}`);
      this.separate.tabIndex = -1;
      this.separate.dataset.navSkip = "";
      // A click keeps the selection where it is, as the library tiles' "⋯" does.
      this.separate.addEventListener("mousedown", (event) => event.preventDefault());
      this.root.append(this.separate);
    }
  }

  /** Separates the card's parts, if it joins several and they can be separated now. */
  separateParts(): boolean {
    if (this.separate === undefined || this.separate.hidden || this.separate.disabled) {
      return false;
    }
    this.separate.click();
    return true;
  }

  /** Whether the card is listed: shown, or on another page of the picker. */
  listed = true;

  /** Whether the card is on show, on the page shown. */
  get shown(): boolean {
    return !this.root.hidden;
  }

  /** Lists the card or not, and shows it when listed and on the page shown. */
  show(listed: boolean, onPage = true): void {
    this.listed = listed;
    this.root.hidden = !listed || !onPage;
    this.button.hidden = this.root.hidden;
  }

  /**
   * Shows whether the candidate is the reference dancer, is being made it (`selecting`), or, while
   * the teacher picks the cards to join (`picked` is not `null`), whether it is picked. Nothing can
   * be clicked while the engine is busy with a choice (`busy`).
   */
  update(referenceDancer: number, selecting: number | null, picked: ReadonlySet<number> | null, busy: boolean): void {
    const chosen = this.candidate.trackId === referenceDancer;
    const pressed = picked === null ? chosen : picked.has(this.candidate.trackId);
    this.button.classList.toggle("selected", picked === null && chosen);
    this.button.classList.toggle("picked", picked !== null && pressed);
    this.button.classList.toggle("pending", this.candidate.trackId === selecting);
    this.button.setAttribute("aria-pressed", String(pressed));
    this.button.disabled = busy;
    if (this.separate) {
      this.separate.hidden = picked !== null;
      this.separate.disabled = busy;
    }
  }

  /**
   * Shows `snapshot` instead of the skeleton; the skeleton while it is `undefined` (loading) or
   * `null` (none), or when the picture cannot be shown.
   */
  showSnapshot(snapshot: ShownSnapshot | null | undefined): void {
    const showing = snapshot !== undefined && snapshot === this.broken ? null : snapshot;
    if (showing === this.snapshot && this.button.dataset.picture !== undefined) {
      return;
    }
    this.snapshot = showing;
    this.button.dataset.picture =
      showing === undefined ? "loading" : showing === null ? "skeleton" : "snapshot";
    const shown = this.picture ?? this.canvas;
    if (showing === undefined || showing === null) {
      this.picture = undefined;
      if (shown !== this.canvas) {
        shown.replaceWith(this.canvas);
      }
      return;
    }
    this.picture = snapshotPicture(showing, () => {
      this.broken = showing;
      this.showSnapshot(null);
    });
    shown.replaceWith(this.picture);
  }

  /** Draws the pose of animation step `step`, unless the snapshot shows instead. */
  draw(step: number): void {
    if (this.picture !== undefined) {
      return;
    }
    const context = this.canvas.getContext("2d") as SkeletonCanvas | null;
    if (!context) {
      return;
    }
    const ratio = window.devicePixelRatio || 1;
    const width = Math.round(this.canvas.clientWidth * ratio);
    const height = Math.round(this.canvas.clientHeight * ratio);
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    drawThumbnail(
      context,
      thumbnailPose(this.candidate.poses, step),
      this.bounds,
      width,
      height,
      THUMBNAIL_COLOR,
    );
  }
}

/**
 * The order of the picker's cards, and of their numbers: the offered candidates first, then the
 * brief ones (`hidden`), each in the engine's order. The offered keep their numbers whether
 * everyone is shown or not, the same numbers as the choreography library's.
 */
export function pickerOrder(candidates: readonly Candidate[]): Candidate[] {
  return [
    ...candidates.filter((candidate) => !candidate.hidden),
    ...candidates.filter((candidate) => candidate.hidden),
  ];
}

/** The most candidate cards a page of the picker shows: one row of a 16:9 stage. */
export const CANDIDATES_PER_PAGE = 6;

/**
 * How many candidate cards a page shows: as many as fit side by side in a row `rowWidth` pixels
 * wide, each `cardWidth` wide with `gap` between them, from 1 to `CANDIDATES_PER_PAGE`. The cards
 * keep a width that holds their name and their join badge on one line, so a narrow window gets
 * fewer cards a page rather than narrower ones. Sizes not measured yet (zero, negative or not
 * finite) give the most.
 */
export function cardsPerPage(rowWidth: number, cardWidth: number, gap: number): number {
  if (!Number.isFinite(rowWidth) || !Number.isFinite(cardWidth) || rowWidth <= 0 || cardWidth <= 0) {
    return CANDIDATES_PER_PAGE;
  }
  const between = Number.isFinite(gap) && gap > 0 ? gap : 0;
  const fit = Math.floor((rowWidth + between) / (cardWidth + between));
  return Math.min(Math.max(fit, 1), CANDIDATES_PER_PAGE);
}

/** How many pages `count` cards take, `perPage` a page: at least one. */
export function pageCount(count: number, perPage = CANDIDATES_PER_PAGE): number {
  if (!Number.isFinite(count) || count <= 0 || !Number.isInteger(perPage) || perPage <= 0) {
    return 1;
  }
  return Math.ceil(count / perPage);
}

/** The page the card at `index` is on, `perPage` a page; the first for an index that is no card. */
export function pageOfCard(index: number, perPage = CANDIDATES_PER_PAGE): number {
  if (!Number.isInteger(index) || index < 0 || !Number.isInteger(perPage) || perPage <= 0) {
    return 0;
  }
  return Math.floor(index / perPage);
}

/** What the picker asks of the flow. */
export interface CandidatePickerActions {
  /** Makes the candidate `trackId` the reference dancer. */
  select(trackId: number): void;
  /** Joins the candidates `trackIds`, which the teacher says are one person. */
  join(trackIds: number[]): void;
  /** Separates the joined candidate `trackId` again into its parts. */
  separate(trackId: number): void;
}

/**
 * The candidates for the reference dancer, shown when there is more than one. Brief candidates
 * stay hidden, unless one is the reference dancer, until the teacher asks to show everyone.
 *
 * When the teacher sees that several cards show the same person (after a camera cut, for
 * example), "Same person" turns the cards into check boxes: the teacher taps the cards of that
 * person and joins them, or cancels. A joined card says how many parts it joins, and can be
 * separated again.
 *
 * It fills the height its tab leaves it and never more (issue #127): one row of cards between the
 * page arrows, which keep their place, then one line of actions ("È lo stesso ballerino" or "Unisci"
 * and "Annulla", "Mostra tutti", the page, the status). The pictures shrink with the row; the
 * cards keep their width, and a page shows as many as fit (`cardsPerPage`).
 */
export class CandidatePicker {
  readonly root = el("fieldset", "candidates");
  private readonly row = el("div", "candidate-row");
  /** The cards of the page on show, between the arrows. */
  private readonly track = el("div", "candidate-track");
  /** How many cards a page shows, from the width of the row. */
  private perPage = CANDIDATES_PER_PAGE;
  private readonly toggle: HTMLButtonElement;
  private readonly samePerson: HTMLButtonElement;
  /** The arrows to the previous and next page of cards, at both ends of the row. */
  private readonly previousPage: HTMLButtonElement;
  private readonly nextPage: HTMLButtonElement;
  private readonly pageLabel = el("span", "candidate-page");
  /** The page of cards on show, from 0. */
  private page = 0;
  private readonly joinBar = el("span", "candidate-join-bar");
  private readonly joinConfirm: HTMLButtonElement;
  private readonly joinCancel: HTMLButtonElement;
  private readonly status = el("p", "candidate-status");
  private cards: CandidateCard[] = [];
  private shownCandidates: readonly Candidate[] | undefined;
  private referenceDancer: number | null = null;
  private selecting: number | null = null;
  private busy = false;
  /** Whether the engine was joining or separating candidates at the last update. */
  private regrouping = false;
  private showEveryone = false;
  /** The cards picked to join, while the teacher picks them, or `null`. */
  private picked: Set<number> | null = null;
  private snapshots: ReadonlyMap<number, ShownSnapshot | null> = new Map();
  private step = 0;
  private attached = false;
  /** Whether the selection was on the picker last, even if a disabled card lost it since. */
  private selectionHere = false;

  constructor(
    private readonly strings: Strings,
    private readonly actions: CandidatePickerActions,
    repeat: Repeat = browserRepeat,
  ) {
    this.toggle = button("candidate-toggle", "", () => {
      this.showEveryone = !this.showEveryone;
      this.layout();
      this.draw();
    });
    this.toggle.title = strings.briefCandidatesHint;
    this.previousPage = button("candidate-page-arrow previous", "◀", () => this.turnPage(-1));
    this.previousPage.setAttribute("aria-label", strings.previousCandidates);
    this.nextPage = button("candidate-page-arrow next", "▶", () => this.turnPage(1));
    this.nextPage.setAttribute("aria-label", strings.nextCandidates);
    this.samePerson = button("secondary small candidate-same", strings.samePerson, () => {
      this.picked = new Set();
      this.refresh();
      // Picking cards: the selection goes to the first card.
      this.cards.find((card) => card.shown)?.button.focus();
    });
    this.samePerson.title = strings.samePersonHint;
    this.joinConfirm = button("secondary small candidate-join", "", () => this.join());
    this.joinConfirm.title = strings.joinHint;
    this.joinCancel = button("secondary small candidate-join-cancel", strings.cancelJoin, () =>
      this.cancelPicking(),
    );
    this.joinBar.append(this.joinConfirm, this.joinCancel);
    this.row.dataset.navWrap = "";
    this.row.append(this.previousPage, this.track, this.nextPage);
    this.root.addEventListener("focusin", () => {
      this.selectionHere = true;
    });
    this.root.addEventListener("focusout", (event) => {
      const next = event.relatedTarget;
      if (next instanceof Node && !this.root.contains(next)) {
        this.selectionHere = false;
      }
    });
    // Back while picking the cards to join cancels the picking.
    onBack(this.root, () => this.cancelPicking());
    // The options key on a joined card separates it.
    onOptions(this.row, () => {
      const active = document.activeElement;
      return this.cards.find((card) => card.button === active)?.separateParts() ?? false;
    });
    // One line of actions under the row, whatever the mode: the row takes the rest.
    const actionsRow = el("div", "candidate-actions");
    actionsRow.append(this.samePerson, this.joinBar, this.toggle, this.pageLabel, this.status);
    this.root.append(el("legend", "candidates-legend", strings.candidatesLegend), this.row, actionsRow);
    repeat(THUMBNAIL_STEP_MS, () => this.tick());
    // The window's width, and the tab coming into view, decide how many cards a page shows.
    if (typeof ResizeObserver !== "undefined") {
      new ResizeObserver(() => this.fitToRow()).observe(this.track);
    }
  }

  /** Whether the teacher is picking the cards to join. */
  get picking(): boolean {
    return this.picked !== null;
  }

  /**
   * The facts of the card the selection is on (its name, the parts it joins, how long it is on
   * screen), for the description band; `null` when the selection is on no card.
   */
  selectedFacts(): string | null {
    const active = document.activeElement;
    return this.cards.find((card) => card.button === active)?.facts ?? null;
  }

  /**
   * Shows as many cards a page as fit the row's width (`cardsPerPage`), keeping the selected card,
   * else the reference dancer, else the first card on show, on the page shown. Nothing changes
   * while the row is not on show (another tab, or no candidates to choose from).
   */
  fitToRow(): void {
    const shown = this.cards.filter((card) => card.shown);
    const width = this.track.clientWidth;
    const cardWidth = shown[0]?.root.offsetWidth ?? 0;
    if (width <= 0 || cardWidth <= 0) {
      return;
    }
    const gap = Number.parseFloat(getComputedStyle(this.track).columnGap);
    const perPage = cardsPerPage(width, cardWidth, gap);
    if (perPage === this.perPage) {
      return;
    }
    const anchor =
      shown.find((card) => card.button === document.activeElement) ??
      shown.find((card) => card.candidate.trackId === this.referenceDancer) ??
      shown[0];
    this.perPage = perPage;
    const at = anchor === undefined ? -1 : this.listedCards().indexOf(anchor);
    this.page = pageOfCard(at, perPage);
    this.layout();
    this.draw();
  }

  /** The track ids of the candidates listed (on any page), in order. */
  get trackIds(): number[] {
    return this.cards.filter((card) => card.listed).map((card) => card.candidate.trackId);
  }

  /** The track ids of the candidates on the page shown, in order. */
  get trackIdsOnPage(): number[] {
    return this.cards.filter((card) => card.shown).map((card) => card.candidate.trackId);
  }

  /** Shows the previous (`-1`) or next (`1`) page of cards, wrapping around. */
  private turnPage(step: -1 | 1): void {
    const listed = this.cards.filter((card) => card.listed).length;
    const pages = pageCount(listed, this.perPage);
    this.page = (this.page + step + pages) % pages;
    this.layout();
    this.draw();
  }

  /**
   * Shows the candidates of `prepared`, the one being made the reference dancer (`selecting`), and
   * whether the engine is joining or separating candidates (`regrouping`). New candidates (another
   * video, or candidates joined or separated) end the picking of cards to join.
   */
  update(prepared: PreparedChoreography, selecting: number | null, regrouping = false): void {
    const rebuilt = prepared.candidates !== this.shownCandidates;
    // The cards are drawn afresh: the selection, if it was on the picker, goes to the chosen one.
    const hadSelection = rebuilt && this.holdsSelection();
    if (rebuilt) {
      this.shownCandidates = prepared.candidates;
      // Candidates joined or separated keep everyone shown; another preparation hides them.
      this.showEveryone = this.regrouping && this.showEveryone;
      this.picked = null;
      this.cards = pickerOrder(prepared.candidates).map(
        (candidate, index) =>
          new CandidateCard(this.strings, candidate, index + 1, {
            click: (trackId) => this.click(trackId),
            separate: (trackId) => this.actions.separate(trackId),
          }),
      );
      this.track.replaceChildren(...this.cards.map((card) => card.root));
      this.page = -1;
    }
    this.root.hidden = prepared.candidates.length < 2;
    this.referenceDancer = prepared.referenceDancer;
    this.selecting = selecting;
    this.regrouping = regrouping;
    this.busy = selecting !== null || regrouping;
    for (const card of this.cards) {
      card.showSnapshot(this.snapshots.get(card.candidate.trackId));
    }
    this.refresh();
    if (rebuilt) {
      this.draw();
    }
    if (hadSelection && !this.root.contains(document.activeElement)) {
      const chosen = this.cards.find((card) => card.candidate.trackId === this.referenceDancer);
      (chosen?.button ?? this.samePerson).focus();
    }
    setMessage(
      this.status,
      regrouping ? this.strings.regroupingCandidates : selecting === null ? "" : this.strings.selectingCandidate,
    );
  }

  /** A click on the card `trackId`: picks it to join, or chooses it as the reference dancer. */
  private click(trackId: number): void {
    if (this.busy) {
      return;
    }
    if (this.picked === null) {
      this.actions.select(trackId);
      return;
    }
    if (this.picked.has(trackId)) {
      this.picked.delete(trackId);
    } else {
      this.picked.add(trackId);
    }
    this.refresh();
  }

  /** Whether the selection is on the picker, or was until a card was disabled or drawn afresh. */
  private holdsSelection(): boolean {
    const active = document.activeElement;
    if (active !== null && active !== document.body) {
      return this.root.contains(active);
    }
    return this.selectionHere;
  }

  /**
   * Stops picking the cards to join, back on "È lo stesso ballerino". Returns whether the teacher
   * was picking.
   */
  private cancelPicking(): boolean {
    if (this.picked === null) {
      return false;
    }
    this.picked = null;
    this.refresh();
    this.samePerson.focus();
    return true;
  }

  /** Joins the cards picked, when there are two or more. */
  private join(): void {
    if (this.picked === null || this.picked.size < 2 || this.busy) {
      return;
    }
    const trackIds = this.cards
      .map((card) => card.candidate.trackId)
      .filter((trackId) => this.picked?.has(trackId));
    this.picked = null;
    this.refresh();
    this.samePerson.focus();
    this.actions.join(trackIds);
  }

  /** Shows the cards, the picking of cards to join and the toggle as they stand. */
  private refresh(): void {
    const picking = this.picked !== null;
    for (const card of this.cards) {
      card.update(this.referenceDancer ?? -1, this.selecting, this.picked, this.busy);
    }
    this.row.classList.toggle("picking", picking);
    // Picking is a mode: back cancels it, as the prompt bar says.
    if (picking) {
      this.root.dataset.prompts = "join";
    } else {
      delete this.root.dataset.prompts;
    }
    this.joinBar.hidden = !picking;
    this.samePerson.hidden = picking;
    this.samePerson.disabled = this.busy;
    const count = this.picked?.size ?? 0;
    this.joinConfirm.textContent = this.strings.joinCandidates(count);
    this.joinConfirm.disabled = count < 2 || this.busy;
    this.layout();
  }

  /** The brief candidates hidden unless the teacher asks to show everyone: never the reference dancer. */
  private briefCards(): CandidateCard[] {
    return this.cards.filter((card) => card.candidate.hidden && card.candidate.trackId !== this.referenceDancer);
  }

  /** The cards listed, on any page, in order. */
  private listedCards(): CandidateCard[] {
    const brief = this.briefCards();
    return this.cards.filter((card) => this.showEveryone || !brief.includes(card));
  }

  /**
   * Hides the brief candidates, but for the reference dancer, unless the teacher asked to show
   * everyone, and offers the toggle when there is someone to show or hide.
   */
  private layout(): void {
    const brief = this.briefCards();
    const listed = this.listedCards();
    const pages = pageCount(listed.length, this.perPage);
    if (this.page < 0) {
      // Drawn afresh: the page of the reference dancer.
      const chosen = listed.findIndex((card) => card.candidate.trackId === this.referenceDancer);
      this.page = pageOfCard(chosen, this.perPage);
    }
    this.page = Math.min(Math.max(this.page, 0), pages - 1);
    for (const card of this.cards) {
      const at = listed.indexOf(card);
      card.show(at >= 0, pageOfCard(at, this.perPage) === this.page);
    }
    // The arrows keep their place on a single page, so that the cards keep theirs.
    for (const arrow of [this.previousPage, this.nextPage]) {
      arrow.classList.toggle("inactive", pages < 2);
      arrow.disabled = pages < 2;
      arrow.setAttribute("aria-hidden", String(pages < 2));
    }
    setMessage(this.pageLabel, pages < 2 ? "" : this.strings.candidatesPage(this.page + 1, pages));
    this.toggle.hidden = brief.length === 0;
    this.toggle.textContent = this.showEveryone
      ? this.strings.showFewerCandidates
      : this.strings.showEveryoneCandidates(brief.length);
    this.toggle.setAttribute("aria-expanded", String(this.showEveryone));
  }

  /**
   * Shows the candidate snapshots loaded so far, by `trackId`: `null` for a candidate without one,
   * missing while loading. The cards show skeletons meanwhile.
   */
  showSnapshots(snapshots: ReadonlyMap<number, ShownSnapshot | null>): void {
    this.snapshots = snapshots;
    for (const card of this.cards) {
      card.showSnapshot(snapshots.get(card.candidate.trackId));
    }
  }

  /** Moves the thumbnails on by one pose; `false` once the picker left the page for good. */
  private tick(): boolean {
    if (this.root.isConnected) {
      this.attached = true;
    } else if (this.attached) {
      return false;
    }
    this.step += 1;
    this.draw();
    return true;
  }

  private draw(): void {
    if (this.root.hidden) {
      return;
    }
    for (const card of this.cards) {
      card.draw(this.step);
    }
  }
}
