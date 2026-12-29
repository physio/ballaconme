/**
 * The home screen: one 16:9 screen that never scrolls (ADR 0024), with the title, the language and
 * the new video's address on top and the library grid under them; the keys are on the prompt bar
 * (ADR 0025).
 *
 * It opens on the video danced last when coming back from it, otherwise on the first tile of the
 * library, and on the address field while the library is empty or when a preparation failed: a
 * game's home selects what is played most, and a prepared video is danced far more often than a
 * new one is pasted. Pasting anywhere on the screen pastes into the address field, so that a new
 * video never needs the field selected first. PageUp and PageDown flip the library's pages from
 * anywhere on the screen.
 *
 * The home screen has no back destination: Escape and Backspace (outside the address field) open
 * the game menu instead (full screen, free up space, quit the game), with "Continua" selected
 * (ADR 0027, ADR 0028). The
 * prompt bar's "Esc Menu" opens it for the mouse and touch.
 *
 * The app's own updates show here only (ADR 0031): the update offer, once no other dialog or menu
 * of the screen is open, and the progress of the update over the whole stage.
 *
 * With the shared data (ADR 0033), the library's title band has two tabs, "I miei balli" and "Dai
 * colleghi": the teacher's own library, or the community library (`community-view.ts`) in its
 * place. A gamepad's triggers switch them from anywhere on the screen; switching selects the tab
 * on show when the selection was in the library.
 */

import type { Screen } from "../flow/app-flow";
import type { LibraryState } from "../flow/library";
import { INITIAL_COMMUNITY_STATE, type CommunityState } from "../flow/community";
import { CommunityView, type CommunityActions } from "./community-view";
import type { Strings } from "../i18n/strings";
import { button, el, setMessage } from "./dom";
import { LibraryView, type LibraryActions } from "./library-view";
import type { ColleaguesServerActions } from "./colleagues-panel";
import { GameMenu, type GameMenuActions, type PlaybackCacheSpace } from "./game-menu";
import { EDITING_CLASS, isTextField, onBack, onPage, onTab } from "./navigator";
import type { UpdateFlow } from "../update/update-flow";
import { UpdateView } from "./update-view";

type HomeScreen = Extract<Screen, { name: "home" }>;

/** What the home screen asks of the flow. */
export interface HomeActions {
  prepare(url: string): void;
  switchLanguage(): void;
  readonly library: LibraryActions;
  readonly game: GameMenuActions;
  /** The playback cache, for the game menu's "Libera spazio" (ADR 0028). */
  readonly space?: PlaybackCacheSpace;
  /** The app's own updates (ADR 0031): the update offer, and "Cerca aggiornamenti". */
  readonly updates?: UpdateFlow;
  /** The colleagues' server, for the game menu's "Dati condivisi" (ADR 0033). */
  readonly colleagues?: ColleaguesServerActions;
  /** The community library, in the library's tabs (ADR 0033); none by default. */
  readonly community?: CommunityActions & {
    /** Switches to the previous (`-1`) or next (`1`) tab; says whether it switched. */
    switchTab(step: -1 | 1): boolean;
  };
}

/** The home screen: paste a video URL, or pick a video of the library. */
export class HomeView {
  readonly root = el("section", "screen home-screen");
  readonly library: LibraryView;
  /** The community library, in place of the library on its tab; `null` without one. */
  readonly community: CommunityView | null = null;
  readonly menu: GameMenu;
  private readonly librarySlot = el("div", "library-slot");
  /** The update offer and its progress, when the app can update itself. */
  readonly updates: UpdateView | null = null;
  private readonly input = el("input", "url-input");
  private readonly error = el("p", "error");
  /** Whether the teacher did anything on the screen: then the library keeps off the selection. */
  private touched = false;

  constructor(
    strings: Strings,
    screen: HomeScreen,
    library: LibraryState,
    actions: HomeActions,
    community: CommunityState = INITIAL_COMMUNITY_STATE,
  ) {
    const form = el("form", "url-form");
    const label = el("label", "field-label", strings.urlLabel);
    this.input.type = "url";
    this.input.id = "video-url";
    this.input.placeholder = strings.urlPlaceholder;
    this.input.value = screen.url;
    this.input.autocomplete = "off";
    this.input.spellcheck = false;
    this.input.dataset.navDefault = "";
    label.htmlFor = this.input.id;
    const submit = el("button", "primary", strings.prepare);
    submit.type = "submit";
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      actions.prepare(this.input.value);
    });
    const row = el("div", "url-row");
    row.append(this.input, submit);
    form.append(label, row, this.error);

    // The title and the language: the stage's height goes to the library (ADR 0025).
    const brand = el("div", "home-brand");
    brand.append(
      el("h1", "app-title", strings.appName),
      button("link-button", strings.otherLanguage, () => actions.switchLanguage()),
    );
    const top = el("div", "home-top");
    top.append(brand, form);

    const communityActions = actions.community;
    this.library = new LibraryView(
      strings,
      library,
      communityActions === undefined
        ? actions.library
        : { ...actions.library, selectTab: (tab) => communityActions.selectTab(tab) },
      {
        mayTakeSelection: () => this.mayTakeSelection(),
        selectOutside: () => this.focus(),
      },
    );
    const librarySlot = this.librarySlot;
    librarySlot.append(this.library.root);
    if (communityActions !== undefined) {
      this.community = new CommunityView(strings, community, communityActions);
      this.community.root.hidden = true;
      librarySlot.append(this.community.root);
      // A gamepad's triggers switch the library's tabs from anywhere on the screen.
      onTab(this.root, (step) => communityActions.switchTab(step));
    }

    // The keys are on the prompt bar, under the screen, "Esc Menu" opening the game menu for
    // the mouse and touch too (ADR 0025, ADR 0027).
    const updates = actions.updates;
    this.menu = new GameMenu(
      strings,
      actions.game,
      actions.space,
      updates === undefined ? undefined : { check: () => updates.checkByHand() },
      actions.colleagues,
    );
    this.root.dataset.prompts = "home";
    this.root.append(top, librarySlot, this.menu.root);
    if (updates !== undefined) {
      // The offer waits while another dialog or menu of the screen is open (the game menu, a
      // tile's options or questions), and shows once the selection moves out of it.
      this.updates = new UpdateView(strings, updates, {
        blocked: () => this.otherDialogOpen(),
        fallback: () => this.focus(),
      });
      this.root.append(...this.updates.parts);
      this.root.addEventListener("focusin", () => this.updates?.refresh());
    }

    for (const type of ["keydown", "pointerdown", "input"]) {
      this.root.addEventListener(type, () => {
        this.touched = true;
      });
    }
    this.root.addEventListener("paste", (event) => this.paste(event));
    onPage(this.root, (step) =>
      this.community !== null && !this.community.root.hidden
        ? this.community.turnPage(step)
        : this.library.turnPage(step),
    );
    // Nothing to go back to: back opens the game menu, never leaves full screen.
    onBack(this.root, () => this.menu.open());
    this.update(strings, screen);
    this.updateCommunity(strings, community);
  }

  update(strings: Strings, screen: HomeScreen): void {
    setMessage(this.error, screen.error === null ? "" : strings.errors[screen.error]);
  }

  /**
   * Shows the community library's state: the tabs with the shared data, and the tab on show.
   * When the tab switches, the tab on show is selected if the selection was in the library.
   */
  updateCommunity(strings: Strings, state: CommunityState): void {
    const community = this.community;
    if (community === null) {
      return;
    }
    const tabs = state.connected;
    this.library.showTabs(tabs);
    if (tabs) {
      // A gamepad's triggers switch them, as the prompt bar says.
      this.root.dataset.promptTabs = "";
    } else {
      delete this.root.dataset.promptTabs;
    }
    const shown = tabs && state.tab === "community";
    const switched = community.root.hidden === shown;
    const active = document.activeElement;
    const inLibrary = active instanceof Element && this.librarySlot.contains(active);
    this.library.root.hidden = shown;
    community.root.hidden = !shown;
    community.update(strings, state);
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (switched && (inLibrary || lost)) {
      if (shown) {
        community.focusTabs();
      } else if (tabs) {
        this.library.tabs.current.focus({ preventScroll: true });
      }
    }
  }

  /**
   * Selects the URL field, without typing in it yet: the arrow keys move on, Enter or a paste
   * starts typing.
   */
  focus(): void {
    this.input.focus();
  }

  /**
   * Opens with the default selection: the tile of `lastDanced` when coming back from it, otherwise
   * the first tile once the library is loaded; the address field meanwhile, while the library is
   * empty, and after a failed preparation, whose error shows under it.
   */
  open(screen: HomeScreen, lastDanced: string | null): void {
    this.focus();
    if (screen.error === null) {
      if (this.community !== null && !this.community.root.hidden) {
        // Back on the community library: its tab, until the teacher picks a tile.
        this.community.focusTabs();
      } else {
        this.library.selectEntry(lastDanced);
      }
    }
    // An update offer waiting since a round takes the selection over (ADR 0031).
    this.updates?.focus();
  }

  /** Lets go of what the screen follows outside its elements. */
  dispose(): void {
    this.menu.dispose();
    this.updates?.dispose();
  }

  /** Whether a dialog or a menu of the screen other than the update's is open. */
  private otherDialogOpen(): boolean {
    const own = this.updates?.parts ?? [];
    return [...this.root.querySelectorAll<HTMLElement>("[data-nav-scope]")].some(
      (scope) => !own.includes(scope) && scope.closest("[hidden]") === null,
    );
  }

  /** Whether the library may still select a tile: the teacher has done nothing on the screen yet. */
  private mayTakeSelection(): boolean {
    if (this.touched) {
      return false;
    }
    const active = document.activeElement;
    return (
      active === null ||
      active === document.body ||
      (active === this.input && !this.input.classList.contains(EDITING_CLASS))
    );
  }

  /**
   * A paste anywhere but in a text field goes into the address field, typing in it; never while
   * the game menu or the update dialog shows over the screen.
   */
  private paste(event: ClipboardEvent): void {
    if (
      isTextField(event.target as Element | null) ||
      this.updates?.isOpen === true ||
      this.menu.isOpen
    ) {
      return;
    }
    const text = event.clipboardData?.getData("text") ?? "";
    if (text.trim() === "") {
      return;
    }
    event.preventDefault();
    this.input.value = text.trim();
    this.input.focus();
    // Typing, as if pasted in the field: the navigator leaves the arrows to the caret.
    this.input.dispatchEvent(new Event("input", { bubbles: true }));
  }
}
