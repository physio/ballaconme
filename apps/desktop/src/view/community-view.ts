/**
 * The community library on the home screen (ADR 0033), the "Dai colleghi" tab: the dances
 * colleagues already studied, as the library grid shows the teacher's own (ADR 0024). Tiles of
 * the published picture (or an empty frame), the length and the title, four columns of two rows a
 * page, a page at a time from the server; a **"Già tuo"** mark where "Pronto" goes for a video
 * already in the teacher's own library ("Pronto" wins when its video is cached). The selected
 * tile's facts band says when it was first shared and how many times it was downloaded, never who
 * shared it.
 *
 * The arrow keys move across tiles and pages, PageUp and PageDown and ◀ ▶ flip pages, and the
 * search field searches the titles on the server. Enter, Space or a click on a tile dances it.
 * Instead of tiles it says what is going on: loading, the shared data out of reach (with
 * "Riprova"), the access key refused (a new one goes in from the game menu), nothing shared yet,
 * nothing found.
 */

import type { CommunityDance } from "../ipc/contract";
import type { CommunityState, LibraryTab } from "../flow/community";
import { formatClock, formatShareDate } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import { button, el, setMessage } from "./dom";
import { LIBRARY_GRID, moveInGrid, pageAfterTurn, pageCount, pageOf, tilesPerPage, turnPageFrom } from "./library-grid";
import { LibraryTabs } from "./library-tabs";
import type { Direction } from "./navigation";
import { onBack, onMove } from "./navigator";

/** What the community library asks of the flow. */
export interface CommunityActions {
  pick(dance: CommunityDance): void;
  selectTab(tab: LibraryTab): boolean;
  /** Shows a page, from 1; says whether it is another page. */
  showPage(page: number): boolean;
  setQuery(query: string): void;
  retry(): void;
  /** Whether a video is in the teacher's own library and its video cached ("Pronto"). */
  ready(videoSourceId: string): boolean;
}

/**
 * The facts of a community dance, in the order the teacher reads them: when it was first shared,
 * how many times it was downloaded.
 */
export function communityDetails(dance: CommunityDance, strings: Strings, nowMs: number = Date.now()): string[] {
  const details: string[] = [];
  const date = formatShareDate(dance.sharedOn, strings, nowMs);
  if (date !== "") {
    details.push(strings.communitySharedOn(date));
  }
  details.push(strings.communityDownloads(dance.downloads));
  return details;
}

/** The community library section of the home screen. */
export class CommunityView {
  readonly root = el("section", "library community-library");
  readonly tabs: LibraryTabs;
  private readonly pageLabel = el("span", "library-page");
  private readonly search = el("input", "library-search");
  private readonly grid = el("ul", "library-grid");
  private readonly status = el("div", "community-status");
  private readonly statusText = el("p", "library-status");
  private readonly retry: HTMLButtonElement;
  private readonly previousPage: HTMLButtonElement;
  private readonly nextPage: HTMLButtonElement;
  private readonly detailsTitle = el("strong", "library-details-title");
  private readonly detailsFacts = el("p", "library-details-facts");
  private strings: Strings;
  private state: CommunityState;
  /** The page the grid shows, from 1, to slide the next one in from its side. */
  private drawnPage = 0;
  /** The tile to select once its page shows, by its index among every dance found, or `null`. */
  private wanted: number | null = null;

  constructor(
    strings: Strings,
    state: CommunityState,
    private readonly actions: CommunityActions,
  ) {
    this.strings = strings;
    this.state = state;
    this.tabs = new LibraryTabs("community", (tab) => actions.selectTab(tab));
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
    this.retry = button("secondary community-retry", "", () => actions.retry());
    this.status.append(this.statusText, this.retry);
    this.previousPage = this.pageArrow("library-page-arrow previous", "◀", -1);
    this.nextPage = this.pageArrow("library-page-arrow next", "▶", 1);
    // The grid is never an invisible stop of the Tab key.
    this.grid.tabIndex = -1;
    // Enter dances its tiles; they have no options.
    this.grid.dataset.promptOptions = "none";
    onMove(this.grid, (direction) => this.move(direction));
    // The facts follow the selection.
    this.root.addEventListener("focusin", () => this.showDetails());

    const header = el("div", "library-header");
    header.append(this.tabs.root, this.pageLabel, this.search);
    const board = el("div", "library-board");
    const middle = el("div", "library-middle");
    middle.append(this.grid, this.status);
    board.append(this.previousPage, middle, this.nextPage);
    const details = el("div", "library-details");
    details.setAttribute("aria-live", "polite");
    details.append(this.detailsTitle, this.detailsFacts);
    const bottom = el("div", "library-bottom");
    bottom.append(details);
    this.root.append(header, board, bottom);
    this.update(strings, state);
  }

  update(strings: Strings, state: CommunityState): void {
    this.strings = strings;
    this.state = state;
    this.tabs.update(strings);
    this.search.placeholder = strings.librarySearch;
    this.search.setAttribute("aria-label", strings.librarySearch);
    if (this.search.value !== state.query) {
      this.search.value = state.query;
    }
    // A search makes sense once something was shared, and the server answers.
    const searchable =
      state.status !== "unreachable" &&
      state.status !== "keyRefused" &&
      !(state.status === "page" && state.total === 0 && state.query === "");
    this.search.hidden = !searchable && this.search !== document.activeElement;
    this.root.setAttribute("aria-busy", String(state.status === "loading"));
    this.previousPage.setAttribute("aria-label", strings.libraryPreviousPage);
    this.nextPage.setAttribute("aria-label", strings.libraryNextPage);
    this.retry.textContent = strings.communityRetry;

    const selected = this.selectedTile();
    this.drawGrid();
    if (this.wanted !== null && state.status === "page") {
      this.takeWanted();
    } else if (selected !== null) {
      this.tileButton(selected)?.focus({ preventScroll: true });
    }
    this.drawStatus();
    this.showDetails();
  }

  /**
   * Flips to the previous (`-1`) or next (`1`) page, wrapping around, keeping the selected tile's
   * row and column. Returns whether there was another page to show.
   */
  turnPage(step: -1 | 1): boolean {
    const { state } = this;
    if (state.status !== "page" || state.pageCount < 2) {
      return false;
    }
    const index = this.selectedIndex();
    const target = index < 0 ? null : turnPageFrom(state.total, index, step, LIBRARY_GRID);
    if (target !== null) {
      return this.goTo(target);
    }
    return this.actions.showPage(pageAfterTurn(state.total, state.page - 1, step, LIBRARY_GRID) + 1);
  }

  /** Selects the tab bar's stop: the tab switched to this view. */
  focusTabs(): void {
    this.tabs.current.focus({ preventScroll: true });
  }

  /** The index of the selected tile among every dance found, or -1. */
  private selectedIndex(): number {
    const id = this.selectedTile();
    const at = id === null ? -1 : this.state.entries.findIndex((dance) => dance.videoSourceId === id);
    return at < 0 ? -1 : (this.state.page - 1) * tilesPerPage(LIBRARY_GRID) + at;
  }

  /** The `videoSourceId` of the tile that has the focus, or `null`. */
  private selectedTile(): string | null {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !this.grid.contains(active)) {
      return null;
    }
    return active.closest<HTMLElement>(".library-tile")?.dataset.videoSourceId ?? null;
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
    const index = this.selectedIndex();
    if (this.state.status !== "page" || index < 0) {
      return false;
    }
    const next = moveInGrid(this.state.total, index, direction, LIBRARY_GRID);
    return next.kind === "tile" && this.goTo(next.index);
  }

  /** Selects the tile at `index` among every dance found, asking for its page when it is another. */
  private goTo(index: number): boolean {
    const page = pageOf(index, LIBRARY_GRID) + 1;
    this.wanted = index;
    if (page === this.state.page) {
      this.takeWanted();
      return true;
    }
    if (!this.actions.showPage(page)) {
      this.wanted = null;
      return false;
    }
    return true;
  }

  /** Selects the wanted tile once its page shows. */
  private takeWanted(): void {
    const wanted = this.wanted;
    if (wanted === null || pageOf(wanted, LIBRARY_GRID) + 1 !== this.state.page) {
      return;
    }
    this.wanted = null;
    const local = Math.min(wanted % tilesPerPage(LIBRARY_GRID), this.state.entries.length - 1);
    const dance = this.state.entries[local];
    if (dance !== undefined) {
      this.tileButton(dance.videoSourceId)?.focus({ preventScroll: true });
    }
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

  /** Draws the tiles of the page on show, the page's name and the arrows; tells the prompt bar of pages. */
  private drawGrid(): void {
    const { state, strings } = this;
    const entries = state.status === "page" || state.status === "loading" ? state.entries : [];
    this.grid.replaceChildren(...entries.map((dance) => this.tile(dance)));
    this.grid.hidden = entries.length === 0;
    const pages = state.status === "page" || state.status === "loading" ? pageCount(state.total, LIBRARY_GRID) : 1;
    const several = pages > 1 && state.pageCount > 1;
    this.grid.dataset.page = String(state.page - 1);
    setMessage(this.pageLabel, several ? strings.libraryPage(state.page, state.pageCount) : "");
    this.previousPage.classList.toggle("inactive", !several);
    this.nextPage.classList.toggle("inactive", !several);
    this.previousPage.disabled = !several;
    this.nextPage.disabled = !several;
    if (several) {
      this.root.dataset.promptPages = "pages";
    } else {
      delete this.root.dataset.promptPages;
    }
    if (state.status === "page" && this.drawnPage !== 0 && state.page !== this.drawnPage) {
      // A page slides in from the side it was asked from.
      this.grid.classList.remove("turn-next", "turn-previous");
      void this.grid.offsetWidth;
      this.grid.classList.add(state.page > this.drawnPage ? "turn-next" : "turn-previous");
    }
    if (state.status === "page") {
      this.drawnPage = state.page;
    }
  }

  /** One tile: a button that dances the community dance. */
  private tile(dance: CommunityDance): HTMLLIElement {
    const strings = this.strings;
    const item = el("li", "library-tile community-tile");
    item.dataset.videoSourceId = dance.videoSourceId;
    const play = button("library-tile-button", "", () => this.actions.pick(dance));
    play.dataset.action = "dance";
    const picture = el("div", "library-entry-picture");
    const thumbnail = this.state.thumbnails[dance.videoSourceId];
    if (typeof thumbnail === "string") {
      const image = el("img", "library-entry-thumbnail");
      image.alt = "";
      image.decoding = "async";
      image.draggable = false;
      image.src = thumbnail;
      picture.append(image);
      picture.dataset.picture = "thumbnail";
    } else {
      picture.dataset.picture = thumbnail === undefined ? "loading" : "none";
    }
    picture.append(el("span", "library-tile-length", formatClock(dance.durationSecs)));
    let label = `${strings.libraryDance}: ${dance.title}`;
    if (dance.inLibrary) {
      // "Pronto" wins when the video is cached (ADR 0028).
      const ready = this.actions.ready(dance.videoSourceId);
      const mark = el(
        "span",
        ready ? "library-tile-ready" : "library-tile-ready community-tile-mine",
        ready ? strings.libraryReady : strings.communityMine,
      );
      mark.setAttribute("aria-hidden", "true");
      picture.append(mark);
      label = `${label}, ${ready ? strings.libraryReadyHint : strings.communityMine}`;
    }
    play.setAttribute("aria-label", label);
    const title = el("strong", "library-tile-title", dance.title);
    title.title = dance.title;
    play.append(picture, title);
    item.append(play);
    return item;
  }

  /** What shows in place of the tiles: loading, out of reach, refused, empty, nothing found. */
  private drawStatus(): void {
    const { state, strings } = this;
    let text = "";
    switch (state.status) {
      case "idle":
        break;
      case "loading":
        text = state.entries.length === 0 ? strings.communityLoading : "";
        break;
      case "unreachable":
        text = strings.communityUnreachable;
        break;
      case "keyRefused":
        text = strings.communityKeyRefused;
        break;
      case "page":
        text = state.total > 0 ? "" : state.query.trim() === "" ? strings.communityEmpty : strings.libraryNoMatch;
        break;
    }
    setMessage(this.statusText, text);
    this.status.hidden = text === "";
    const retrying = state.status === "unreachable";
    if (!retrying && this.retry === document.activeElement) {
      // The answer came: the selection goes back to the tabs.
      this.focusTabs();
    }
    this.retry.hidden = !retrying;
  }

  /** The facts of the selected tile, under the grid; nothing while the selection is elsewhere. */
  private showDetails(): void {
    const id = this.selectedTile();
    const dance = id === null ? undefined : this.state.entries.find((shown) => shown.videoSourceId === id);
    if (dance === undefined) {
      const active = document.activeElement;
      const lost = active === null || active === document.body;
      if (!lost || this.grid.childElementCount === 0) {
        this.detailsTitle.textContent = "";
        this.detailsFacts.textContent = "";
      }
      return;
    }
    this.detailsTitle.textContent = dance.title;
    this.detailsFacts.textContent = communityDetails(dance, this.strings).join(" · ");
  }
}
