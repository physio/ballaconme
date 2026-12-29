/**
 * The library's tabs (ADR 0033): "I miei balli" and "Dai colleghi", in the library's title band
 * when this computer has the shared data, in place of the library's title. They work as the
 * settings tabs do (ADR 0022): one stop of the selection, ← and → on it switch, a click switches;
 * only the tab on show is a stop, so that the mouse passing over the bar never switches. The
 * grid's top row reaches them with ↑; a gamepad's triggers switch them from anywhere on the home
 * screen (`onTab`, in the home screen).
 */

import { LIBRARY_TABS, type LibraryTab } from "../flow/community";
import type { Strings } from "../i18n/strings";
import { button, el } from "./dom";
import { onAdjust } from "./navigator";

/** The tab bar of one of the library's two views; each view has its own, showing its tab. */
export class LibraryTabs {
  readonly root = el("div", "library-tabs");
  private readonly buttons = new Map<LibraryTab, HTMLButtonElement>();

  /**
   * A bar showing `shown`; `select` is asked for another tab, by a click or by ← and →, and
   * says whether it switched.
   */
  constructor(
    private readonly shown: LibraryTab,
    select: (tab: LibraryTab) => boolean,
  ) {
    this.root.setAttribute("role", "tablist");
    // ← → on the bar switch, as the prompt bar says.
    this.root.dataset.promptAdjust = "tab";
    for (const tab of LIBRARY_TABS) {
      const tabButton = button("library-tab", "", () => {
        if (tab !== shown) {
          select(tab);
        }
      });
      tabButton.dataset.tab = tab;
      tabButton.setAttribute("role", "tab");
      const on = tab === shown;
      tabButton.setAttribute("aria-selected", String(on));
      tabButton.classList.toggle("current", on);
      // Only the tab on show is a stop: the other is clicked, never hovered into.
      tabButton.tabIndex = on ? 0 : -1;
      if (!on) {
        tabButton.dataset.navSkip = "";
        // A click on it keeps the selection where it is until the tab switches.
        tabButton.addEventListener("mousedown", (event) => event.preventDefault());
      }
      this.buttons.set(tab, tabButton);
      this.root.append(tabButton);
    }
    onAdjust(this.root, (step) => {
      const at = LIBRARY_TABS.indexOf(shown);
      const next = LIBRARY_TABS[(at + step + LIBRARY_TABS.length) % LIBRARY_TABS.length];
      return next !== undefined && next !== shown && select(next);
    });
  }

  /** Writes the tabs' names in the language on show, the library's title naming the bar. */
  update(strings: Strings): void {
    this.root.setAttribute("aria-label", strings.libraryTitle);
    this.tab("mine").textContent = strings.libraryTabMine;
    this.tab("community").textContent = strings.libraryTabCommunity;
  }

  /** The button of the tab on show: the bar's stop. */
  get current(): HTMLButtonElement {
    return this.tab(this.shown);
  }

  /** The button of `tab`. */
  tab(tab: LibraryTab): HTMLButtonElement {
    return this.buttons.get(tab) as HTMLButtonElement;
  }
}
