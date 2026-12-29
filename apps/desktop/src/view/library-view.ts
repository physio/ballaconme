/**
 * The choreography library on the home screen as a **library grid** (ADR 0024): the videos
 * prepared before, in the library order (the last danced first, then the most recently prepared),
 * as large **tiles** (the video thumbnail, or the skeleton
 * of the signature pose, the length and the title, and a "Pronto" mark when its video is in the
 * playback cache, ready to dance without a download), four columns of two rows a page. The arrow
 * keys move the selection across tiles and pages (`library-grid.ts`), PageUp and PageDown flip
 * pages, ◀ ▶ do it for the mouse and touch, and the page on show is named ("Pagina 1 di 3"). The
 * selected tile's facts show in large type under the grid.
 *
 * Enter, Space or a click on a tile dances it. The rare actions live in the tile's **options
 * menu**, opened with O or the context-menu key, the "⋯" button of the tile, a right click or a
 * long press: copy the link, analyse again, delete. Analysing again and deleting ask first, in a
 * game dialog with the safe answer selected (never a browser dialog); closing the menu or saying
 * no selects the tile again, and a deleted tile's place goes to the one after it. The address is
 * never shown, except to copy it by hand when the clipboard refuses it. A search field shows when
 * the library is long. With the shared data, the library's tabs (`library-tabs.ts`) take the
 * title's place: this view is "I miei balli".
 *
 * The grid is drawn afresh at each change (a thumbnail loaded, a deletion): the selection stays on
 * the same tile.
 */

import type { LibraryEntry } from "../ipc/contract";
import { showsSearch, visibleEntries, type LibraryState } from "../flow/library";
import { formatClock, formatDate, formatLastDanced } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import { button, el, setMessage } from "./dom";
import {
  LIBRARY_GRID,
  indexAfterRemoval,
  moveInGrid,
  pageCount,
  pageOf,
  pageRange,
  pageAfterTurn,
  turnPageFrom,
} from "./library-grid";
import type { Direction } from "./navigation";
import { onBack, onMove, onOptions } from "./navigator";
import { skeletonFigure } from "./skeleton-figure";
import { LibraryTabs } from "./library-tabs";
import type { LibraryTab } from "../flow/community";

/** What the library asks of the flow. */
export interface LibraryActions {
  pick(entry: LibraryEntry): void;
  setQuery(query: string): void;
  askToDelete(videoSourceId: string): void;
  confirmDelete(): void;
  cancelDelete(): void;
  askToReanalyse(videoSourceId: string): void;
  confirmReanalyse(): void;
  cancelReanalyse(): void;
  copyLink(videoSourceId: string): void;
  /** Shows another tab of the library (ADR 0033); says whether it switched. None without tabs. */
  selectTab?(tab: LibraryTab): boolean;
}

/** What the library asks of the screen around it. */
export interface LibraryHost {
  /**
   * Whether the library may still take the selection by itself, to select a tile once the
   * entries are loaded: only while the teacher has not done anything on the screen.
   */
  mayTakeSelection(): boolean;
  /** Selects something outside the grid: the library has no tile left to select. */
  selectOutside(): void;
}

/**
 * The picture of an entry: its video thumbnail once loaded, the skeleton of its signature pose
 * when it has none, or an empty frame while loading or when it has neither.
 */
export function entryPicture(entry: LibraryEntry, thumbnail: string | null | undefined): HTMLElement {
  const frame = el("div", "library-entry-picture");
  if (typeof thumbnail === "string") {
    const image = el("img", "library-entry-thumbnail");
    image.alt = "";
    image.decoding = "async";
    image.draggable = false;
    image.src = thumbnail;
    frame.append(image);
    frame.dataset.picture = "thumbnail";
    return frame;
  }
  const figure =
    thumbnail === null && entry.signaturePose !== null
      ? skeletonFigure(entry.signaturePose, "library-entry-skeleton")
      : null;
  if (figure !== null) {
    frame.append(figure);
    frame.dataset.picture = "skeleton";
    return frame;
  }
  frame.dataset.picture = thumbnail === undefined ? "loading" : "none";
  return frame;
}

/** How an entry is named: its title, or its address when it has none. */
export function entryName(entry: LibraryEntry): string {
  return entry.title ?? entry.videoUrl;
}

/**
 * The facts of an entry, in the order the teacher reads them, at `nowMs`. A video danced says when
 * it was last danced, in place of when it was prepared, so that the line stays as short.
 */
export function entryDetails(entry: LibraryEntry, strings: Strings, nowMs: number = Date.now()): string[] {
  const details = [
    strings.libraryDuration(formatClock(entry.durationSecs)),
    strings.libraryPeople(entry.candidateCount, entry.referenceDancerRank),
    strings.libraryMirror(entry.mirroring === "mirrored"),
    strings.libraryParts(entry.danceSegmentCount),
  ];
  const danced = entry.lastDancedAt === null ? "" : formatLastDanced(entry.lastDancedAt, nowMs, strings);
  if (danced !== "") {
    details.push(danced);
    return details;
  }
  const date = entry.extractedAt === null ? "" : formatDate(entry.extractedAt, strings);
  if (date !== "") {
    details.push(strings.libraryPreparedOn(date));
  }
  return details;
}

/** The game dialog of the library on show: a tile's options menu, or one of its questions. */
type LibraryDialog =
  | { readonly kind: "options"; readonly entry: LibraryEntry }
  | { readonly kind: "delete"; readonly entry: LibraryEntry; readonly deleting: boolean }
  | { readonly kind: "reanalyse"; readonly entry: LibraryEntry };

/** What tells one dialog on show from the next, so that it is drawn afresh only when it changes. */
function dialogKey(dialog: LibraryDialog | null, state: LibraryState): string {
  if (dialog === null) {
    return "";
  }
  const id = dialog.entry.videoSourceId;
  switch (dialog.kind) {
    case "options": {
      const link = state.link?.videoSourceId === id ? String(state.link.copied) : "";
      return `options:${id}:${link}`;
    }
    case "delete":
      return `delete:${id}:${dialog.deleting}`;
    case "reanalyse":
      return `reanalyse:${id}`;
  }
}

/** The library section of the home screen. */
export class LibraryView {
  readonly root = el("section", "library");
  private readonly heading = el("h2", "library-title");
  /** The library's tabs, in place of the title when this computer has the shared data. */
  readonly tabs: LibraryTabs;
  private readonly pageLabel = el("span", "library-page");
  private readonly search = el("input", "library-search");
  private readonly status = el("p", "library-status");
  private readonly error = el("p", "error");
  private readonly grid = el("ul", "library-grid");
  private readonly previousPage: HTMLButtonElement;
  private readonly nextPage: HTMLButtonElement;
  private readonly detailsTitle = el("strong", "library-details-title");
  private readonly detailsFacts = el("p", "library-details-facts");
  private readonly dialog = el("div", "dialog-backdrop library-dialog");
  private readonly actions: LibraryActions;
  private readonly host: LibraryHost;
  private strings: Strings;
  private state: LibraryState;
  /** The page of the grid on show, from 0. */
  private page = 0;
  /** The search the grid was drawn for, to start a new one on the first page. */
  private shownQuery = "";
  /** The entry whose options menu is open, or `null`: the questions are the flow's. */
  private optionsFor: string | null = null;
  /** What the dialog on show is, to draw it afresh only when it changes. */
  private shownDialog = "";
  /** The tile that opened the dialog on show, and where it was, to select again once it closes. */
  private dialogFrom: { readonly videoSourceId: string; readonly index: number } | null = null;
  /** The entry to select once the grid shows it, `""` for the first tile, or `null`. */
  private wanted: string | null = null;

  constructor(strings: Strings, state: LibraryState, actions: LibraryActions, host: LibraryHost) {
    this.strings = strings;
    this.state = state;
    this.actions = actions;
    this.host = host;
    this.tabs = new LibraryTabs("mine", (tab) => actions.selectTab?.(tab) ?? false);
    this.tabs.root.hidden = true;
    this.search.type = "search";
    this.search.autocomplete = "off";
    this.search.spellcheck = false;
    this.search.addEventListener("input", () => actions.setQuery(this.search.value));
    // Back in the search field empties it first.
    onBack(this.search, () => {
      if (this.search.value === "") {
        return false;
      }
      this.search.value = "";
      actions.setQuery("");
      return true;
    });

    this.previousPage = this.pageArrow("library-page-arrow previous", "◀", -1);
    this.nextPage = this.pageArrow("library-page-arrow next", "▶", 1);
    // The grid is never an invisible stop of the Tab key.
    this.grid.tabIndex = -1;
    // Its tiles have options (O), as the prompt bar says.
    this.grid.dataset.promptOptions = "";
    onMove(this.grid, (direction) => this.move(direction));
    onOptions(this.grid, () => {
      const tile = this.selectedTile();
      return tile !== null && this.openOptions(tile);
    });
    // A right click, a long press, Shift+F10 or the context-menu key on a tile: its options.
    this.root.addEventListener("contextmenu", (event) => {
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest("input") != null) {
        // A text field keeps its own menu, to paste.
        return;
      }
      event.preventDefault();
      const id = target?.closest<HTMLElement>(".library-tile")?.dataset.videoSourceId;
      if (id !== undefined && this.dialog.hidden) {
        this.tileButton(id)?.focus({ preventScroll: true });
        this.openOptions(id);
      }
    });
    // The facts follow the selection.
    this.root.addEventListener("focusin", () => this.showDetails());
    this.root.addEventListener("focusout", (event) => {
      if (!this.root.contains(event.relatedTarget as Node | null) && event.relatedTarget !== null) {
        this.clearDetails();
      }
    });

    const header = el("div", "library-header");
    header.append(this.heading, this.tabs.root, this.pageLabel, this.search);
    const board = el("div", "library-board");
    const middle = el("div", "library-middle");
    middle.append(this.grid, this.status);
    board.append(this.previousPage, middle, this.nextPage);
    const details = el("div", "library-details");
    details.setAttribute("aria-live", "polite");
    details.append(this.detailsTitle, this.detailsFacts);
    const bottom = el("div", "library-bottom");
    bottom.append(details);

    this.dialog.dataset.navScope = "";
    this.dialog.hidden = true;
    onBack(this.dialog, () => this.dismissDialog());
    this.dialog.addEventListener("click", (event) => {
      // A click or a tap beside the dialog closes it, saying no.
      if (event.target === this.dialog) {
        this.dismissDialog();
      }
    });
    this.root.append(header, this.error, board, bottom, this.dialog);
    this.update(strings, state);
  }

  update(strings: Strings, state: LibraryState): void {
    this.strings = strings;
    this.state = state;
    this.heading.textContent = strings.libraryTitle;
    this.tabs.update(strings);
    this.search.placeholder = strings.librarySearch;
    this.search.setAttribute("aria-label", strings.librarySearch);
    this.search.hidden = !showsSearch(state);
    if (this.search.value !== state.query) {
      this.search.value = state.query;
    }
    setMessage(this.error, state.error === null ? "" : strings.errors[state.error]);
    this.root.setAttribute("aria-busy", String(state.loading));
    this.previousPage.setAttribute("aria-label", strings.libraryPreviousPage);
    this.nextPage.setAttribute("aria-label", strings.libraryNextPage);
    if (this.optionsFor !== null && this.indexOf(this.optionsFor) < 0) {
      this.optionsFor = null;
    }

    const entries = visibleEntries(state);
    if (state.query !== this.shownQuery) {
      // A new search starts on the first page.
      this.shownQuery = state.query;
      this.page = 0;
    }
    const hadFocus = this.selectedTile();
    const selectedAt = hadFocus === null ? -1 : this.indexOf(hadFocus);
    if (selectedAt >= 0) {
      // The selected tile may have moved (a deletion before it): follow it to its page.
      this.page = pageOf(selectedAt, LIBRARY_GRID);
    }
    this.page = Math.min(this.page, pageCount(entries.length, LIBRARY_GRID) - 1);
    this.drawGrid();
    if (hadFocus !== null) {
      this.tileButton(hadFocus)?.focus({ preventScroll: true });
    }
    setMessage(this.status, this.statusText(entries.length));
    this.drawDialog();
    this.takeWanted();
    this.showDetails();
  }

  /** Shows the library's tabs in place of its title, or the title alone (no shared data). */
  showTabs(shown: boolean): void {
    this.tabs.root.hidden = !shown;
    this.heading.hidden = shown;
  }

  /**
   * Selects the tile of `videoSourceId` (the video danced last, coming back from it, on the first
   * page since the library lists it first), or the first tile for `null`, or when it is not in the
   * grid: once the library is loaded (at once when it is not loading), unless the teacher did
   * something on the screen in the meantime.
   */
  selectEntry(videoSourceId: string | null): void {
    this.wanted = videoSourceId ?? "";
    this.takeWanted();
  }

  /**
   * Flips to the previous (`-1`) or next (`1`) page, wrapping around, keeping the selected tile's
   * row and column. Returns whether there was another page to show.
   */
  turnPage(step: -1 | 1): boolean {
    const count = visibleEntries(this.state).length;
    if (!this.dialog.hidden || pageCount(count, LIBRARY_GRID) < 2) {
      return false;
    }
    const selected = this.selectedTile();
    const index = selected === null ? -1 : this.indexOf(selected);
    const target = index < 0 ? null : turnPageFrom(count, index, step, LIBRARY_GRID);
    if (target !== null) {
      this.selectIndex(target, step);
      return true;
    }
    this.showPage(pageAfterTurn(count, this.page, step, LIBRARY_GRID), step);
    return true;
  }

  /** The `videoSourceId` of the tile that has the focus, or `null`. */
  private selectedTile(): string | null {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !this.grid.contains(active)) {
      return null;
    }
    return active.closest<HTMLElement>(".library-tile")?.dataset.videoSourceId ?? null;
  }

  /** Where the entry `videoSourceId` is among the entries shown, or -1. */
  private indexOf(videoSourceId: string): number {
    return visibleEntries(this.state).findIndex((entry) => entry.videoSourceId === videoSourceId);
  }

  /** The button of the tile of `videoSourceId`, if it is on the page shown. */
  private tileButton(videoSourceId: string): HTMLButtonElement | null {
    const tile = [...this.grid.querySelectorAll<HTMLElement>(".library-tile")].find(
      (item) => item.dataset.videoSourceId === videoSourceId,
    );
    return tile?.querySelector<HTMLButtonElement>(".library-tile-button") ?? null;
  }

  /** Moves the selection from the selected tile in `direction`; `false` when it leaves the grid. */
  private move(direction: Direction): boolean {
    const selected = this.selectedTile();
    const index = selected === null ? -1 : this.indexOf(selected);
    const count = visibleEntries(this.state).length;
    const next = moveInGrid(count, index, direction, LIBRARY_GRID);
    if (next.kind === "leave") {
      return false;
    }
    const from = pageOf(index, LIBRARY_GRID);
    const to = pageOf(next.index, LIBRARY_GRID);
    const forward = direction === "right" || direction === "down";
    this.selectIndex(next.index, to === from ? undefined : forward ? 1 : -1);
    return true;
  }

  /** Selects the tile at `index` of the entries shown, flipping to its page (sliding `step`). */
  private selectIndex(index: number, step?: -1 | 1): void {
    const entry = visibleEntries(this.state)[index];
    if (entry === undefined) {
      return;
    }
    const page = pageOf(index, LIBRARY_GRID);
    if (page !== this.page) {
      this.showPage(page, step ?? (page > this.page ? 1 : -1));
    }
    this.tileButton(entry.videoSourceId)?.focus({ preventScroll: true });
  }

  /** Shows `page`, the tiles sliding in from the side of `step`. */
  private showPage(page: number, step: -1 | 1): void {
    if (page === this.page) {
      return;
    }
    this.page = page;
    this.drawGrid();
    this.grid.classList.remove("turn-next", "turn-previous");
    // Reading the layout restarts the slide when the class comes back.
    void this.grid.offsetWidth;
    this.grid.classList.add(step === 1 ? "turn-next" : "turn-previous");
    this.showDetails();
  }

  /** A ◀ or ▶ arrow for the mouse and touch: the keys flip pages without it. */
  private pageArrow(className: string, text: string, step: -1 | 1): HTMLButtonElement {
    const arrow = button(className, text, () => void this.turnPage(step));
    arrow.tabIndex = -1;
    arrow.dataset.navSkip = "";
    // A click keeps the selection on the tile, which follows to the new page.
    arrow.addEventListener("mousedown", (event) => event.preventDefault());
    return arrow;
  }

  private statusText(shown: number): string {
    const { state, strings } = this;
    if (state.entries === null) {
      return state.loading ? strings.libraryLoading : "";
    }
    if (state.entries.length === 0) {
      return strings.libraryEmpty;
    }
    return shown === 0 ? strings.libraryNoMatch : "";
  }

  /** Draws the tiles of the page on show, the page's name and the arrows; tells the prompt bar of pages. */
  private drawGrid(): void {
    const strings = this.strings;
    const entries = visibleEntries(this.state);
    const { start, end } = pageRange(entries.length, this.page, LIBRARY_GRID);
    this.grid.replaceChildren(...entries.slice(start, end).map((entry) => this.tile(entry)));
    this.grid.hidden = entries.length === 0;
    const pages = pageCount(entries.length, LIBRARY_GRID);
    const several = pages > 1;
    this.grid.dataset.page = String(this.page);
    setMessage(this.pageLabel, several ? strings.libraryPage(this.page + 1, pages) : "");
    this.previousPage.classList.toggle("inactive", !several);
    this.nextPage.classList.toggle("inactive", !several);
    this.previousPage.disabled = !several;
    this.nextPage.disabled = !several;
    if (several) {
      this.root.dataset.promptPages = "pages";
    } else {
      delete this.root.dataset.promptPages;
    }
  }

  /** One tile: a button that dances the entry, and its "⋯" button for the mouse and touch. */
  private tile(entry: LibraryEntry): HTMLLIElement {
    const strings = this.strings;
    const name = entryName(entry);
    const item = el("li", "library-tile");
    item.dataset.videoSourceId = entry.videoSourceId;
    const busy = this.state.deleting !== null;
    const play = button("library-tile-button", "", () => this.actions.pick(entry));
    play.dataset.action = "dance";
    play.disabled = busy;
    play.setAttribute("aria-label", `${strings.libraryDance}: ${name}`);
    const picture = entryPicture(entry, this.state.thumbnails[entry.videoSourceId]);
    picture.append(el("span", "library-tile-length", formatClock(entry.durationSecs)));
    if (entry.cachedBytes !== null) {
      // In the playback cache: dancing it needs no download (ADR 0028).
      const ready = el("span", "library-tile-ready", strings.libraryReady);
      ready.setAttribute("aria-hidden", "true");
      picture.append(ready);
      play.setAttribute("aria-label", `${strings.libraryDance}: ${name}, ${strings.libraryReadyHint}`);
    }
    const title = el("strong", "library-tile-title", name);
    title.title = name;
    play.append(picture, title);
    const options = button("library-tile-options", "⋯", () => {
      play.focus({ preventScroll: true });
      this.openOptions(entry.videoSourceId);
    });
    options.dataset.action = "options";
    options.dataset.navSkip = "";
    options.tabIndex = -1;
    options.disabled = busy;
    options.setAttribute("aria-label", `${strings.libraryOptions}: ${name}`);
    options.addEventListener("mousedown", (event) => event.preventDefault());
    item.append(play, options);
    return item;
  }


  /** The facts of the selected tile, under the grid; nothing while the selection is elsewhere. */
  private showDetails(): void {
    const id = this.selectedTile() ?? (this.dialog.hidden ? null : this.dialogFrom?.videoSourceId ?? null);
    const entry = id === null ? undefined : visibleEntries(this.state).find((shown) => shown.videoSourceId === id);
    if (entry === undefined) {
      // A tile drawn afresh loses the focus for a moment: its facts stay until it is selected again.
      const active = document.activeElement;
      const lost = active === null || active === document.body;
      if (!lost || this.grid.childElementCount === 0) {
        this.clearDetails();
      }
      return;
    }
    this.detailsTitle.textContent = entryName(entry);
    this.detailsFacts.textContent = entryDetails(entry, this.strings).join(" · ");
  }

  /** Empties the facts under the grid: the selection left it. */
  private clearDetails(): void {
    this.detailsTitle.textContent = "";
    this.detailsFacts.textContent = "";
  }

  /** Opens the options menu of the tile `videoSourceId`. Returns whether it opened. */
  private openOptions(videoSourceId: string): boolean {
    if (!this.dialog.hidden || this.state.deleting !== null || this.indexOf(videoSourceId) < 0) {
      return false;
    }
    this.optionsFor = videoSourceId;
    this.drawDialog();
    return true;
  }

  /** Closes the dialog on show, saying no to a question. Returns whether one was open. */
  private dismissDialog(): boolean {
    const { state } = this;
    if (state.confirming !== null) {
      if (state.deleting === null) {
        this.actions.cancelDelete();
      }
      return true;
    }
    if (state.confirmingReanalysis !== null) {
      this.actions.cancelReanalyse();
      return true;
    }
    if (this.optionsFor !== null) {
      this.optionsFor = null;
      this.drawDialog();
      return true;
    }
    return false;
  }

  /** The dialog the library shows, from the flow's questions and the options menu. */
  private currentDialog(): LibraryDialog | null {
    const { state } = this;
    const find = (id: string | null): LibraryEntry | undefined =>
      id === null ? undefined : (state.entries ?? []).find((entry) => entry.videoSourceId === id);
    const deleting = find(state.confirming);
    if (deleting !== undefined) {
      return { kind: "delete", entry: deleting, deleting: state.deleting === deleting.videoSourceId };
    }
    const reanalysing = find(state.confirmingReanalysis);
    if (reanalysing !== undefined) {
      return { kind: "reanalyse", entry: reanalysing };
    }
    const options = find(this.optionsFor);
    return options === undefined ? null : { kind: "options", entry: options };
  }

  /** Draws the dialog afresh when it changes, and selects the tile again once it closes. */
  private drawDialog(): void {
    const dialog = this.currentDialog();
    const key = dialogKey(dialog, this.state);
    if (key === this.shownDialog) {
      return;
    }
    const opening = this.shownDialog === "" && dialog !== null;
    const active = document.activeElement;
    const action = active instanceof HTMLElement && this.dialog.contains(active) ? active.dataset.action : undefined;
    this.shownDialog = key;
    if (dialog === null) {
      this.dialog.hidden = true;
      this.dialog.replaceChildren();
      this.backToTile();
      return;
    }
    if (opening) {
      const id = dialog.entry.videoSourceId;
      this.dialogFrom = { videoSourceId: id, index: Math.max(this.indexOf(id), 0) };
    }
    if (dialog.kind !== "options") {
      // A question replaces the menu: saying no goes back to the tile.
      this.optionsFor = null;
    }
    const box =
      dialog.kind === "options"
        ? this.optionsMenu(dialog.entry)
        : dialog.kind === "delete"
          ? this.deleteQuestion(dialog.entry, dialog.deleting)
          : this.reanalyseQuestion(dialog.entry);
    this.dialog.replaceChildren(box);
    // The options menu closes; a question says no.
    this.dialog.dataset.prompts = dialog.kind === "options" ? "menu" : "question";
    this.dialog.hidden = false;
    const byHand = box.querySelector<HTMLInputElement>(".library-entry-url");
    const same = action === undefined ? null : box.querySelector<HTMLElement>(`[data-action="${action}"]`);
    const target = byHand ?? (same !== null && !(same as HTMLButtonElement).disabled ? same : null);
    (target ?? box.querySelector<HTMLElement>("[data-nav-default]"))?.focus({ preventScroll: true });
  }

  /** Once the dialog closes: the tile that opened it, or the one that took its place. */
  private backToTile(): void {
    const from = this.dialogFrom;
    this.dialogFrom = null;
    if (from === null) {
      return;
    }
    const at = this.indexOf(from.videoSourceId);
    const index = at >= 0 ? at : indexAfterRemoval(visibleEntries(this.state).length, from.index);
    if (index === null) {
      this.host.selectOutside();
      return;
    }
    this.selectIndex(index);
  }

  /** A game dialog for `entry`, titled `title`. */
  private gameDialog(className: string, role: "dialog" | "alertdialog", title: string): HTMLElement {
    const box = el("div", `game-dialog ${className}`);
    box.setAttribute("role", role);
    box.setAttribute("aria-modal", "true");
    const heading = el("h3", "game-dialog-title", title);
    heading.id = `library-dialog-title`;
    box.setAttribute("aria-labelledby", heading.id);
    box.append(heading);
    return box;
  }

  /**
   * The options menu of `entry`: copy its link (shown to copy by hand when the clipboard refuses),
   * analyse it again, delete it, or close. Copying the link is selected: it changes nothing.
   */
  private optionsMenu(entry: LibraryEntry): HTMLElement {
    const strings = this.strings;
    const box = this.gameDialog("library-options", "dialog", entryName(entry));
    box.append(el("p", "game-dialog-text library-options-facts", entryDetails(entry, strings).join(" · ")));
    const id = entry.videoSourceId;
    const outcome = this.state.link?.videoSourceId === id ? this.state.link : null;
    const choices = el("div", "library-options-choices");
    choices.dataset.navWrap = "";
    const copy = button(
      "secondary library-copy-link",
      outcome?.copied === true ? strings.libraryLinkCopied : strings.libraryCopyLink,
      () => this.actions.copyLink(id),
    );
    copy.dataset.action = "copyLink";
    copy.dataset.navDefault = "";
    choices.append(copy);
    if (outcome?.copied === false) {
      const label = el("label", "library-entry-url-label", strings.libraryCopyLinkByHand);
      const url = el("input", "library-entry-url");
      url.dataset.action = "linkByHand";
      url.type = "text";
      url.readOnly = true;
      url.spellcheck = false;
      url.value = entry.videoUrl;
      url.addEventListener("focus", () => url.select());
      label.append(url);
      choices.append(label);
    }
    const reanalyse = button("secondary library-reanalyse", strings.libraryReanalyse, () =>
      this.actions.askToReanalyse(id),
    );
    reanalyse.dataset.action = "reanalyse";
    const remove = button("danger library-delete", strings.libraryDelete, () => this.actions.askToDelete(id));
    remove.dataset.action = "delete";
    const close = button("secondary library-options-close", strings.libraryOptionsClose, () => this.dismissDialog());
    close.dataset.action = "close";
    choices.append(reanalyse, remove, close);
    box.append(choices);
    return box;
  }

  /** The answers of a question: "No" first and selected, ← → between them. */
  private answers(no: HTMLButtonElement, yes: HTMLButtonElement): HTMLElement {
    no.dataset.navDefault = "";
    no.dataset.action = "keep";
    yes.dataset.action = "confirm";
    const row = el("div", "button-row");
    row.dataset.navWrap = "";
    row.append(no, yes);
    return row;
  }

  /** Asks to confirm deleting `entry`; both answers wait while it is being deleted. */
  private deleteQuestion(entry: LibraryEntry, deleting: boolean): HTMLElement {
    const strings = this.strings;
    const box = this.gameDialog("library-confirm", "alertdialog", entryName(entry));
    box.append(el("p", "game-dialog-text library-confirm-text", strings.libraryConfirmDelete(entryName(entry))));
    const no = button("secondary library-keep", strings.libraryConfirmNo, () => this.actions.cancelDelete());
    const yes = button(
      "danger library-confirm-delete",
      deleting ? strings.libraryDeleting : strings.libraryConfirmYes,
      () => this.actions.confirmDelete(),
    );
    no.disabled = deleting;
    yes.disabled = deleting;
    box.append(this.answers(no, yes));
    return box;
  }

  /**
   * Asks to confirm analysing `entry` again, saying that it takes about as long as the video, that
   * its video is downloaded again only when it is not in the playback cache, and that the
   * teacher's choices are kept where possible.
   */
  private reanalyseQuestion(entry: LibraryEntry): HTMLElement {
    const strings = this.strings;
    const box = this.gameDialog("library-confirm", "alertdialog", entryName(entry));
    box.append(
      el(
        "p",
        "game-dialog-text library-confirm-text",
        strings.libraryConfirmReanalyse(
          entryName(entry),
          formatClock(entry.durationSecs),
          entry.cachedBytes !== null,
        ),
      ),
    );
    const no = button("secondary library-keep", strings.libraryConfirmReanalyseNo, () =>
      this.actions.cancelReanalyse(),
    );
    const yes = button("danger library-confirm-reanalyse", strings.libraryConfirmReanalyseYes, () =>
      this.actions.confirmReanalyse(),
    );
    box.append(this.answers(no, yes));
    return box;
  }

  /** Selects the wanted tile once the grid shows it, unless the teacher already did something. */
  private takeWanted(): void {
    if (this.wanted === null) {
      return;
    }
    if (!this.host.mayTakeSelection() || !this.dialog.hidden) {
      this.wanted = null;
      return;
    }
    // Once the library is loaded: a round just danced moves its video to the first page, so the
    // order shown before loading again is stale.
    if (this.state.loading || this.state.entries === null) {
      return;
    }
    const entries = visibleEntries(this.state);
    let index = this.wanted === "" ? -1 : this.indexOf(this.wanted);
    if (index < 0) {
      // Not in the grid: the first tile.
      index = entries.length > 0 ? 0 : -1;
    }
    this.wanted = null;
    if (index >= 0) {
      this.selectIndex(index);
    }
  }
}
