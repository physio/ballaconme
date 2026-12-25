/**
 * The choreography library on the home screen: the videos prepared before, the most recent
 * first, each as a card with what the teacher needs to recognise it (its video thumbnail, or the
 * skeleton of its signature pose, its title and its key facts), a button to dance it again, one
 * to analyse it again and one to delete it, the last two confirmed in place (never with a
 * browser dialog). The address is not shown:
 * a small button copies it. A search field shows when the list is long.
 *
 * The list is drawn afresh at each change (a thumbnail loaded, a confirmation): the selection
 * stays on the same button of the same entry, and goes back to the button that asked once a
 * confirmation closes.
 */

import type { LibraryEntry } from "../ipc/contract";
import { showsSearch, visibleEntries, type LibraryState } from "../flow/library";
import { formatClock, formatDate } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";
import { skeletonFigure } from "./skeleton-figure";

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

/** The facts of an entry, in the order the teacher reads them. */
export function entryDetails(entry: LibraryEntry, strings: Strings): string[] {
  const details = [
    strings.libraryDuration(formatClock(entry.durationSecs)),
    strings.libraryPeople(entry.candidateCount, entry.referenceDancerRank),
    strings.libraryMirror(entry.mirroring === "mirrored"),
    strings.libraryParts(entry.danceSegmentCount),
  ];
  const date = entry.extractedAt === null ? "" : formatDate(entry.extractedAt, strings);
  if (date !== "") {
    details.push(strings.libraryPreparedOn(date));
  }
  return details;
}

/** What the buttons of an entry do, to find the same one in the list drawn afresh. */
type EntryAction = "dance" | "reanalyse" | "delete" | "copyLink" | "linkByHand" | "confirm" | "keep";

/** Marks `element` as the `action` of its entry. */
function marked<E extends HTMLElement>(element: E, action: EntryAction): E {
  element.dataset.action = action;
  return element;
}

/** A button of the list: the entry it belongs to, and what it does. */
interface ListSelection {
  readonly videoSourceId: string;
  readonly action: string;
}

/** The library section. */
export class LibraryView {
  readonly root = el("section", "library");
  private readonly heading = el("h2", "library-title");
  private readonly search = el("input", "library-search");
  private readonly status = el("p", "library-status");
  private readonly error = el("p", "error");
  private readonly list = el("ul", "library-list");
  private readonly actions: LibraryActions;
  /** The entry whose confirmation was on show, to focus it only when it appears. */
  private shownConfirming: string | null = null;
  /** The entry whose link was on show to copy by hand, to focus it only when it appears. */
  private shownLink: string | null = null;
  /** The button that asked for the confirmation on show, to select again once it closes. */
  private askedFrom: ListSelection | null = null;
  /** The entry to select once the list shows it, coming back from it, or `null`. */
  private wanted: string | null = null;

  constructor(strings: Strings, state: LibraryState, actions: LibraryActions) {
    this.actions = actions;
    this.search.type = "search";
    this.search.autocomplete = "off";
    this.search.spellcheck = false;
    this.search.addEventListener("input", () => actions.setQuery(this.search.value));
    // The list scrolls, but is never an invisible stop of the Tab key.
    this.list.tabIndex = -1;
    this.root.append(this.heading, this.search, this.status, this.error, this.list);
    this.update(strings, state);
  }

  update(strings: Strings, state: LibraryState): void {
    this.heading.textContent = strings.libraryTitle;
    this.search.placeholder = strings.librarySearch;
    this.search.setAttribute("aria-label", strings.librarySearch);
    this.search.hidden = !showsSearch(state);
    if (this.search.value !== state.query) {
      this.search.value = state.query;
    }
    setMessage(this.error, state.error === null ? "" : strings.errors[state.error]);

    const entries = visibleEntries(state);
    setMessage(this.status, this.statusText(strings, state, entries.length));
    const selected = this.listSelection();
    this.list.replaceChildren(...entries.map((entry) => this.entry(strings, state, entry)));
    this.list.hidden = entries.length === 0;
    this.root.setAttribute("aria-busy", String(state.loading));
    if (selected !== null) {
      this.reselect(selected);
    }

    const confirming = state.confirming ?? state.confirmingReanalysis;
    if (confirming !== this.shownConfirming) {
      const closed = this.shownConfirming !== null;
      this.shownConfirming = confirming;
      if (confirming !== null) {
        this.askedFrom = selected;
        this.list.querySelector<HTMLButtonElement>(".library-keep")?.focus();
      } else if (closed && this.askedFrom !== null) {
        // Back on the button that asked; on its entry's "Balla" when it is gone.
        const asked = this.askedFrom;
        this.askedFrom = null;
        this.reselect(asked);
        if (!this.list.contains(document.activeElement)) {
          // The entry was deleted: the first one left.
          this.list.querySelector<HTMLElement>('[data-action="dance"]:not(:disabled)')?.focus({ preventScroll: true });
        }
      }
    }
    this.takeWanted();
    const byHand = state.link?.copied === false ? state.link.videoSourceId : null;
    if (byHand !== this.shownLink) {
      this.shownLink = byHand;
      this.list.querySelector<HTMLInputElement>(".library-entry-url")?.focus();
    }
  }

  /**
   * Selects the "Balla" button of the entry `videoSourceId` (the video danced last, coming back
   * from it): at once when the list shows it, else as soon as it does, unless the teacher moved
   * the selection in the meantime.
   */
  selectEntry(videoSourceId: string): void {
    this.wanted = videoSourceId;
    this.takeWanted();
  }

  private takeWanted(): void {
    if (this.wanted === null) {
      return;
    }
    const active = document.activeElement;
    const untouched =
      active === null ||
      active === document.body ||
      (active instanceof HTMLElement && active.dataset.navDefault !== undefined && !active.classList.contains("editing"));
    if (!untouched) {
      this.wanted = null;
      return;
    }
    const dance = this.button(this.wanted, "dance");
    if (dance !== null) {
      this.wanted = null;
      dance.focus({ preventScroll: true });
      dance.scrollIntoView?.({ block: "nearest" });
    }
  }

  /** The button of the list that has the focus, as an entry and an action, or `null`. */
  private listSelection(): ListSelection | null {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || !this.list.contains(active)) {
      return null;
    }
    const entry = active.closest<HTMLElement>(".library-entry");
    const videoSourceId = entry?.dataset.videoSourceId;
    const action = active.dataset.action;
    return videoSourceId === undefined || action === undefined ? null : { videoSourceId, action };
  }

  /** The button `action` of the entry `videoSourceId`, if it is on show. */
  private button(videoSourceId: string, action: string): HTMLElement | null {
    const entry = [...this.list.querySelectorAll<HTMLElement>(".library-entry")].find(
      (item) => item.dataset.videoSourceId === videoSourceId,
    );
    return entry?.querySelector<HTMLElement>(`[data-action="${action}"]`) ?? null;
  }

  /** Selects `selection` again in the list drawn afresh: its entry's "Balla" if the button is gone. */
  private reselect(selection: ListSelection): void {
    const target =
      this.button(selection.videoSourceId, selection.action) ?? this.button(selection.videoSourceId, "dance");
    if (target !== null && !(target as HTMLButtonElement).disabled) {
      target.focus({ preventScroll: true });
    }
  }

  private statusText(strings: Strings, state: LibraryState, shown: number): string {
    if (state.entries === null) {
      return state.loading ? strings.libraryLoading : "";
    }
    if (state.entries.length === 0) {
      return strings.libraryEmpty;
    }
    return shown === 0 ? strings.libraryNoMatch : "";
  }

  private entry(strings: Strings, state: LibraryState, entry: LibraryEntry): HTMLLIElement {
    const item = el("li", "library-entry");
    item.dataset.videoSourceId = entry.videoSourceId;
    const text = el("div", "library-entry-text");
    const title = el("strong", "library-entry-title", entryName(entry));
    title.title = entryName(entry);
    text.append(
      title,
      el("span", "library-entry-details", entryDetails(entry, strings).join(" · ")),
      this.link(strings, state, entry),
    );
    item.append(entryPicture(entry, state.thumbnails[entry.videoSourceId]), text);

    const busy = state.deleting !== null;
    if (state.confirming === entry.videoSourceId) {
      item.classList.add("confirming");
      item.append(this.confirmation(strings, state, entry));
      return item;
    }
    if (state.confirmingReanalysis === entry.videoSourceId) {
      item.classList.add("confirming");
      item.append(this.reanalysisConfirmation(strings, entry));
      return item;
    }
    const pick = marked(
      button("primary library-dance", strings.libraryDance, () => this.actions.pick(entry)),
      "dance",
    );
    pick.disabled = busy;
    pick.setAttribute("aria-label", `${strings.libraryDance}: ${entryName(entry)}`);
    const remove = marked(
      button("secondary small library-delete", strings.libraryDelete, () =>
        this.actions.askToDelete(entry.videoSourceId),
      ),
      "delete",
    );
    remove.disabled = busy;
    remove.setAttribute("aria-label", `${strings.libraryDelete}: ${entryName(entry)}`);
    const reanalyse = marked(
      button("secondary small library-reanalyse", strings.libraryReanalyse, () =>
        this.actions.askToReanalyse(entry.videoSourceId),
      ),
      "reanalyse",
    );
    reanalyse.disabled = busy;
    reanalyse.setAttribute("aria-label", `${strings.libraryReanalyse}: ${entryName(entry)}`);
    const row = el("div", "library-entry-actions");
    row.dataset.navWrap = "";
    row.append(pick, reanalyse, remove);
    item.append(row);
    return item;
  }

  /**
   * The small "copy link" button of an entry, which says so once the link is copied; when it
   * could not be copied, the link shows, selected, for the teacher to copy by hand.
   */
  private link(strings: Strings, state: LibraryState, entry: LibraryEntry): HTMLElement {
    const row = el("div", "library-entry-link");
    const outcome = state.link?.videoSourceId === entry.videoSourceId ? state.link : null;
    const copy = marked(
      button(
      "library-copy-link",
      outcome?.copied === true ? strings.libraryLinkCopied : strings.libraryCopyLink,
        () => this.actions.copyLink(entry.videoSourceId),
      ),
      "copyLink",
    );
    copy.setAttribute("aria-label", `${strings.libraryCopyLink}: ${entryName(entry)}`);
    row.append(copy);
    if (outcome?.copied === false) {
      const label = el("label", "library-entry-url-label", strings.libraryCopyLinkByHand);
      const url = marked(el("input", "library-entry-url"), "linkByHand");
      url.type = "text";
      url.readOnly = true;
      url.spellcheck = false;
      url.value = entry.videoUrl;
      url.addEventListener("focus", () => url.select());
      label.append(url);
      row.append(label);
    }
    return row;
  }

  /**
   * Asks to confirm analysing `entry` again, saying that it takes about as long as the video
   * and that the teacher's choices are kept where possible.
   */
  private reanalysisConfirmation(strings: Strings, entry: LibraryEntry): HTMLElement {
    const box = el("div", "library-confirm");
    box.setAttribute("role", "alertdialog");
    const question = el(
      "p",
      "library-confirm-text",
      strings.libraryConfirmReanalyse(entryName(entry), formatClock(entry.durationSecs)),
    );
    question.id = `library-reanalyse-${entry.videoSourceId.replace(/[^A-Za-z0-9_-]/g, "_")}`;
    box.setAttribute("aria-labelledby", question.id);
    const yes = marked(
      button("primary library-confirm-reanalyse", strings.libraryConfirmReanalyseYes, () =>
        this.actions.confirmReanalyse(),
      ),
      "confirm",
    );
    const no = marked(
      button("secondary library-keep", strings.libraryConfirmReanalyseNo, () => this.actions.cancelReanalyse()),
      "keep",
    );
    no.dataset.navDefault = "";
    box.dataset.navScope = "";
    onBack(box, () => {
      this.actions.cancelReanalyse();
      return true;
    });
    const row = el("div", "button-row");
    row.dataset.navWrap = "";
    row.append(yes, no);
    box.append(question, row);
    return box;
  }

  private confirmation(strings: Strings, state: LibraryState, entry: LibraryEntry): HTMLElement {
    const box = el("div", "library-confirm");
    box.setAttribute("role", "alertdialog");
    const question = el("p", "library-confirm-text", strings.libraryConfirmDelete(entryName(entry)));
    question.id = `library-confirm-${entry.videoSourceId.replace(/[^A-Za-z0-9_-]/g, "_")}`;
    box.setAttribute("aria-labelledby", question.id);
    const deleting = state.deleting === entry.videoSourceId;
    const yes = marked(
      button(
        "danger library-confirm-delete",
        deleting ? strings.libraryDeleting : strings.libraryConfirmYes,
        () => this.actions.confirmDelete(),
      ),
      "confirm",
    );
    const no = marked(
      button("secondary library-keep", strings.libraryConfirmNo, () => this.actions.cancelDelete()),
      "keep",
    );
    no.dataset.navDefault = "";
    yes.disabled = deleting;
    no.disabled = deleting;
    box.dataset.navScope = "";
    onBack(box, () => {
      if (deleting) {
        return true;
      }
      this.actions.cancelDelete();
      return true;
    });
    const row = el("div", "button-row");
    row.dataset.navWrap = "";
    row.append(yes, no);
    box.append(question, row);
    return box;
  }
}
