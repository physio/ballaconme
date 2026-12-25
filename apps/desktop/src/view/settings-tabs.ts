/**
 * A settings screen with tabs, as games keep their options: a title with a back button, a tab bar
 * across the top, one tab's rows at a time ("label ◀ value ▶"), and a description band at the
 * bottom that says what the selected row does. It never scrolls: what does not fit goes on
 * another tab.
 *
 * Keys (ADR 0022): ← → on the tab bar and PageUp/PageDown anywhere switch tabs (wrapping around);
 * ↑ ↓ move between the tab bar and the rows; ← → change the value of a row; Escape or Backspace
 * go back. Only the shown tab is a stop of the selection: the others are clicked, never hovered
 * into, so that the mouse passing over the tab bar never switches tabs. A tab that needs the
 * teacher's eye carries a "!" badge, and the screen opens on the first of them.
 *
 * The component knows nothing of what the tabs hold: the dance settings fill it today, the pause
 * menu settings (#96) and the app settings will.
 */

import { cycle } from "./cycler";
import { DescriptionBand } from "./description-band";
import { button, el } from "./dom";
import { onAdjust, onBack, onMove, onPage } from "./navigator";

/** One tab of a settings screen. */
export interface SettingsTab<T extends string> {
  readonly id: T;
  readonly label: string;
}

/**
 * The tab a settings screen opens on: the first of `shown` that needs the teacher's eye, else the
 * one shown last (`last`), else the first; `undefined` when no tab shows.
 */
export function openingTab<T extends string>(
  shown: readonly T[],
  attention: ReadonlySet<T>,
  last: T | undefined,
): T | undefined {
  return shown.find((id) => attention.has(id)) ?? (last !== undefined && shown.includes(last) ? last : shown[0]);
}

/** What can be selected in a tab, as the navigator counts it. */
const SELECTABLE = 'button, input:not([type="hidden"]), select, textarea, [tabindex]:not([tabindex="-1"])';

/**
 * The first element of `panel` the selection can go to, in the order of its rows: shown, enabled
 * and not skipped by the navigator; `undefined` when there is none.
 */
export function firstStop(panel: HTMLElement): HTMLElement | undefined {
  return [...panel.querySelectorAll<HTMLElement>(SELECTABLE)].find(
    (element) =>
      (element as HTMLButtonElement).disabled !== true &&
      element.closest("[hidden], [inert], [data-nav-skip]") === null,
  );
}

/** A row of a settings tab: its label, then its control (a cycler, a stepper, a button). */
export function settingRow(label: string, ...controls: HTMLElement[]): HTMLElement {
  const row = el("div", "setting-row");
  row.append(el("span", "setting-row-label", label), ...controls);
  return row;
}

/** What a settings screen shows and does. */
export interface SettingsScreenOptions<T extends string> {
  /** A class for the screen, besides `settings-screen`. */
  readonly className: string;
  readonly title: string;
  /** The back button's text: "◀ Indietro". */
  readonly backLabel: string;
  readonly tabs: readonly SettingsTab<T>[];
  /** Goes back, from the back button, Escape or Backspace. */
  readonly back: () => void;
  /** Called each time a tab is shown: opened, clicked or switched to. */
  readonly shown?: (id: T) => void;
}

/** A tabbed settings screen. */
export class SettingsScreen<T extends string> {
  readonly root: HTMLElement;
  /** Says what the selected row does, at the bottom of the screen. */
  readonly description: DescriptionBand;
  private readonly tabButtons = new Map<T, HTMLButtonElement>();
  private readonly badges = new Map<T, HTMLElement>();
  private readonly panels = new Map<T, HTMLElement>();
  private readonly bodies = new Map<T, HTMLElement>();
  private readonly notes = new Map<T, HTMLUListElement>();
  private readonly hiddenTabs = new Set<T>();
  private attention: ReadonlySet<T> = new Set();
  private shown: T;

  constructor(private readonly options: SettingsScreenOptions<T>) {
    const first = options.tabs[0];
    if (first === undefined) {
      throw new Error("a settings screen needs a tab");
    }
    this.shown = first.id;
    this.root = el("section", `settings-screen ${options.className}`);
    const header = el("header", "settings-header");
    header.append(
      button("secondary back-button", options.backLabel, () => options.back()),
      el("h2", "screen-title settings-title", options.title),
    );
    const bar = el("div", "settings-tab-bar");
    bar.setAttribute("role", "tablist");
    const panels = el("div", "settings-panels");
    for (const tab of options.tabs) {
      const tabButton = button("settings-tab", "", () => this.select(tab.id));
      tabButton.id = `${options.className}-tab-${tab.id}`;
      tabButton.setAttribute("role", "tab");
      tabButton.dataset.tab = tab.id;
      const badge = el("span", "attention-badge", "!");
      badge.setAttribute("aria-hidden", "true");
      tabButton.append(el("span", "settings-tab-label", tab.label), badge);
      const panel = el("div", "settings-panel");
      panel.id = `${options.className}-panel-${tab.id}`;
      panel.dataset.tab = tab.id;
      panel.setAttribute("role", "tabpanel");
      panel.setAttribute("aria-labelledby", tabButton.id);
      tabButton.setAttribute("aria-controls", panel.id);
      const notes = el("ul", "settings-notes");
      const body = el("div", "settings-panel-body");
      panel.append(notes, body);
      bar.append(tabButton);
      panels.append(panel);
      this.tabButtons.set(tab.id, tabButton);
      this.badges.set(tab.id, badge);
      this.panels.set(tab.id, panel);
      this.bodies.set(tab.id, body);
      this.notes.set(tab.id, notes);
    }
    this.description = new DescriptionBand(this.root);
    this.root.append(header, bar, panels, this.description.root);
    // What the prompt bar shows: PageUp and PageDown switch tabs, ← → too on the tab bar.
    this.root.dataset.prompts = "settings";
    this.root.dataset.promptPages = "tabs";
    bar.dataset.promptAdjust = "tab";
    // ← → on the tab bar, and PageUp/PageDown anywhere, switch tabs; Escape goes back.
    onAdjust(bar, (step) => this.step(step));
    // ↓ on the tab bar goes to the tab's first row, wherever it lies across the screen: the
    // nearest element below could be a card further down (#127).
    onMove(bar, (direction) => {
      const first = direction === "down" ? firstStop(this.panel(this.shown)) : undefined;
      first?.focus();
      return first !== undefined;
    });
    onPage(this.root, (step) => this.step(step));
    onBack(this.root, () => {
      options.back();
      return true;
    });
    this.draw();
  }

  /** The tab on show. */
  get current(): T {
    return this.shown;
  }

  /** The tabs that show, in order. */
  get shownTabs(): T[] {
    return this.options.tabs.map((tab) => tab.id).filter((id) => !this.hiddenTabs.has(id));
  }

  /** Where the content of the tab `id` goes, under its notes. */
  panel(id: T): HTMLElement {
    return this.bodies.get(id) as HTMLElement;
  }

  /** The button of the tab `id`, on the tab bar. */
  tab(id: T): HTMLButtonElement {
    return this.tabButtons.get(id) as HTMLButtonElement;
  }

  /** Shows the tab `id`, if it shows at all; selects its button when `select`. */
  show(id: T, select = false): void {
    if (this.hiddenTabs.has(id)) {
      return;
    }
    this.shown = id;
    this.draw();
    this.options.shown?.(id);
    if (select) {
      this.tab(id).focus();
    }
  }

  /** Shows the tab `id` and selects its button: a click on it. */
  private select(id: T): void {
    this.show(id, true);
  }

  /**
   * Switches to the previous (`-1`) or next (`1`) tab that shows, wrapping around, and selects its
   * button, since the selection was on the tab left. Returns whether there was another tab.
   */
  step(step: -1 | 1): boolean {
    const next = cycle(this.shownTabs, this.shown, step);
    if (next === undefined || next === this.shown) {
      return false;
    }
    this.show(next, true);
    return true;
  }

  /** Opens on the first tab that needs the teacher's eye, else the one shown last; selects it. */
  open(): void {
    const id = openingTab(this.shownTabs, this.attention, this.shown);
    if (id !== undefined) {
      this.show(id, true);
    }
  }

  /** Marks the tabs `ids` as needing the teacher's eye, with a "!" badge. */
  setAttention(ids: ReadonlySet<T>): void {
    this.attention = ids;
    this.draw();
  }

  /** The tabs marked as needing the teacher's eye, among those that show. */
  get needingAttention(): T[] {
    return this.shownTabs.filter((id) => this.attention.has(id));
  }

  /** Shows or hides the tab `id`; hiding the tab on show shows the first one left. */
  setTabHidden(id: T, hidden: boolean): void {
    if (hidden) {
      this.hiddenTabs.add(id);
    } else {
      this.hiddenTabs.delete(id);
    }
    if (this.hiddenTabs.has(this.shown)) {
      this.shown = this.shownTabs[0] ?? this.shown;
    }
    this.draw();
  }

  /** Shows `notes` at the top of the tab `id`: what a re-analysis changed, what went wrong. */
  setNotes(id: T, notes: readonly HTMLLIElement[]): void {
    const list = this.notes.get(id) as HTMLUListElement;
    list.replaceChildren(...notes);
    list.hidden = notes.length === 0;
  }

  private draw(): void {
    for (const tab of this.options.tabs) {
      const tabButton = this.tab(tab.id);
      const on = tab.id === this.shown;
      const hidden = this.hiddenTabs.has(tab.id);
      tabButton.hidden = hidden;
      tabButton.setAttribute("aria-selected", String(on));
      tabButton.classList.toggle("current", on);
      // Only the tab on show is a stop: the others are clicked, never hovered into.
      tabButton.tabIndex = on ? 0 : -1;
      if (on) {
        delete tabButton.dataset.navSkip;
      } else {
        tabButton.dataset.navSkip = "";
      }
      const attention = this.attention.has(tab.id);
      (this.badges.get(tab.id) as HTMLElement).hidden = !attention;
      tabButton.classList.toggle("needs-attention", attention);
      (this.panels.get(tab.id) as HTMLElement).hidden = hidden || !on;
    }
    this.description.refresh();
  }
}
