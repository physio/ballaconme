/**
 * The choreography library on the home screen: the videos prepared before, the most recent
 * first, each as a card with what the teacher needs to recognise it (its video thumbnail, or the
 * skeleton of its signature pose, its title and its key facts), a button to dance it again, one
 * to analyse it again and one to delete it, the last two confirmed in place (never with a
 * browser dialog). The address is not shown:
 * a small button copies it. A search field shows when the list is long.
 */

import type { LibraryEntry } from "../ipc/contract";
import { showsSearch, visibleEntries, type LibraryState } from "../flow/library";
import { formatClock, formatDate } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import { button, el, setMessage } from "./dom";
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

  constructor(strings: Strings, state: LibraryState, actions: LibraryActions) {
    this.actions = actions;
    this.search.type = "search";
    this.search.autocomplete = "off";
    this.search.spellcheck = false;
    this.search.addEventListener("input", () => actions.setQuery(this.search.value));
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
    this.list.replaceChildren(...entries.map((entry) => this.entry(strings, state, entry)));
    this.list.hidden = entries.length === 0;
    this.root.setAttribute("aria-busy", String(state.loading));

    const confirming = state.confirming ?? state.confirmingReanalysis;
    if (confirming !== this.shownConfirming) {
      this.shownConfirming = confirming;
      this.list.querySelector<HTMLButtonElement>(".library-keep")?.focus();
    }
    const byHand = state.link?.copied === false ? state.link.videoSourceId : null;
    if (byHand !== this.shownLink) {
      this.shownLink = byHand;
      this.list.querySelector<HTMLInputElement>(".library-entry-url")?.focus();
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
    const pick = button("primary library-dance", strings.libraryDance, () =>
      this.actions.pick(entry),
    );
    pick.disabled = busy;
    pick.setAttribute("aria-label", `${strings.libraryDance}: ${entryName(entry)}`);
    const remove = button("secondary small library-delete", strings.libraryDelete, () =>
      this.actions.askToDelete(entry.videoSourceId),
    );
    remove.disabled = busy;
    remove.setAttribute("aria-label", `${strings.libraryDelete}: ${entryName(entry)}`);
    const reanalyse = button("secondary small library-reanalyse", strings.libraryReanalyse, () =>
      this.actions.askToReanalyse(entry.videoSourceId),
    );
    reanalyse.disabled = busy;
    reanalyse.setAttribute("aria-label", `${strings.libraryReanalyse}: ${entryName(entry)}`);
    const row = el("div", "library-entry-actions");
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
    const copy = button(
      "library-copy-link",
      outcome?.copied === true ? strings.libraryLinkCopied : strings.libraryCopyLink,
      () => this.actions.copyLink(entry.videoSourceId),
    );
    copy.setAttribute("aria-label", `${strings.libraryCopyLink}: ${entryName(entry)}`);
    row.append(copy);
    if (outcome?.copied === false) {
      const label = el("label", "library-entry-url-label", strings.libraryCopyLinkByHand);
      const url = el("input", "library-entry-url");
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
    const yes = button("primary library-confirm-reanalyse", strings.libraryConfirmReanalyseYes, () =>
      this.actions.confirmReanalyse(),
    );
    const no = button("secondary library-keep", strings.libraryConfirmReanalyseNo, () =>
      this.actions.cancelReanalyse(),
    );
    box.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        this.actions.cancelReanalyse();
      }
    });
    const row = el("div", "button-row");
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
    const yes = button(
      "danger library-confirm-delete",
      deleting ? strings.libraryDeleting : strings.libraryConfirmYes,
      () => this.actions.confirmDelete(),
    );
    const no = button("secondary library-keep", strings.libraryConfirmNo, () =>
      this.actions.cancelDelete(),
    );
    yes.disabled = deleting;
    no.disabled = deleting;
    box.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        this.actions.cancelDelete();
      }
    });
    const row = el("div", "button-row");
    row.append(yes, no);
    box.append(question, row);
    return box;
  }
}
