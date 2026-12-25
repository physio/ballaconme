// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { Navigator } from "./navigator";
import { SettingsScreen, firstStop, openingTab, settingRow } from "./settings-tabs";

type Tab = "follow" | "mirror" | "trim";

describe("openingTab", () => {
  const shown: Tab[] = ["follow", "mirror", "trim"];

  it("opens on the first tab that needs the teacher's eye", () => {
    expect(openingTab(shown, new Set<Tab>(["trim", "mirror"]), "follow")).toBe("mirror");
  });

  it("opens on the tab shown last when nothing needs the teacher's eye", () => {
    expect(openingTab(shown, new Set<Tab>(), "trim")).toBe("trim");
  });

  it("opens on the first tab when the last one no longer shows", () => {
    expect(openingTab(["mirror", "trim"], new Set<Tab>(), "follow")).toBe("mirror");
    expect(openingTab(shown, new Set<Tab>(), undefined)).toBe("follow");
  });

  it("ignores attention on a tab that does not show, and has nothing without tabs", () => {
    expect(openingTab(["mirror"], new Set<Tab>(["follow"]), undefined)).toBe("mirror");
    expect(openingTab([], new Set<Tab>(["follow"]), "follow")).toBeUndefined();
  });
});

describe("firstStop", () => {
  function button(text: string): HTMLButtonElement {
    const element = document.createElement("button");
    element.textContent = text;
    return element;
  }

  it("finds the first control of the first row", () => {
    const panel = document.createElement("div");
    panel.append(settingRow("Switch", button("No")), button("Card"));
    expect(firstStop(panel)!.textContent).toBe("No");
  });

  it("skips hidden rows, disabled controls and what the navigator skips", () => {
    const panel = document.createElement("div");
    const hiddenRow = settingRow("Switch", button("No"));
    hiddenRow.hidden = true;
    const disabled = button("Arrow");
    disabled.disabled = true;
    const skipped = button("Skipped");
    skipped.dataset.navSkip = "";
    panel.append(hiddenRow, disabled, skipped, button("Card"));
    expect(firstStop(panel)!.textContent).toBe("Card");
  });

  it("finds nothing in an empty tab, or one with labels only", () => {
    const panel = document.createElement("div");
    expect(firstStop(panel)).toBeUndefined();
    panel.append(document.createElement("span"));
    expect(firstStop(panel)).toBeUndefined();
  });
});

describe("settingRow", () => {
  it("puts the label before the controls", () => {
    const control = document.createElement("button");
    const row = settingRow("Mirror", control);
    expect(row.className).toBe("setting-row");
    expect(row.firstElementChild!.textContent).toBe("Mirror");
    expect(row.lastElementChild).toBe(control);
  });
});

describe("SettingsScreen", () => {
  let backs: number;
  let settings: SettingsScreen<Tab>;
  let navigator: Navigator;
  /** Where each element is: one row per kind, tabs side by side. */
  let boxes: Map<Element, { left: number; top: number; width: number; height: number }>;

  function tabs(): HTMLButtonElement[] {
    return [...settings.root.querySelectorAll<HTMLButtonElement>(".settings-tab")];
  }

  function shownPanels(): string[] {
    return [...settings.root.querySelectorAll<HTMLElement>(".settings-panel")]
      .filter((panel) => !panel.hidden)
      .map((panel) => panel.dataset.tab ?? "");
  }

  function press(key: string): boolean {
    return navigator.handleKey(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  }

  beforeEach(() => {
    backs = 0;
    settings = new SettingsScreen<Tab>({
      className: "test-settings",
      title: "Settings",
      backLabel: "◀ Back",
      tabs: [
        { id: "follow", label: "Follow" },
        { id: "mirror", label: "Mirror" },
        { id: "trim", label: "Trim" },
      ],
      back: () => {
        backs += 1;
      },
    });
    const row = document.createElement("button");
    row.textContent = "Mirror row";
    settings.panel("mirror").append(row);
    document.body.replaceChildren(settings.root);
    boxes = new Map();
    tabs().forEach((tab, index) => boxes.set(tab, { left: index * 120, top: 100, width: 100, height: 40 }));
    boxes.set(row, { left: 0, top: 200, width: 300, height: 40 });
    boxes.set(settings.root.querySelector(".back-button")!, { left: 0, top: 0, width: 100, height: 40 });
    navigator = new Navigator({
      root: document.body,
      screen: () => settings.root,
      measure: (element) => boxes.get(element) ?? { left: 0, top: 0, width: 0, height: 0 },
    });
  });

  it("shows a back button, the title, a tab bar and one tab's panel at a time", () => {
    expect(settings.root.className).toBe("settings-screen test-settings");
    expect(settings.root.querySelector(".settings-title")!.textContent).toBe("Settings");
    expect(settings.root.querySelector(".back-button")!.textContent).toBe("◀ Back");
    expect(tabs().map((tab) => tab.textContent)).toEqual(["Follow!", "Mirror!", "Trim!"]);
    expect(tabs().map((tab) => tab.getAttribute("role"))).toEqual(["tab", "tab", "tab"]);
    expect(settings.current).toBe("follow");
    expect(shownPanels()).toEqual(["follow"]);
    expect(tabs()[0]!.getAttribute("aria-selected")).toBe("true");
    expect(settings.root.querySelector(".description-band")).not.toBeNull();
  });

  it("makes only the tab on show a stop of the selection, so that hovering never switches tabs", () => {
    expect(tabs().map((tab) => tab.tabIndex)).toEqual([0, -1, -1]);
    expect(tabs().map((tab) => tab.dataset.navSkip !== undefined)).toEqual([false, true, true]);
  });

  it("switches tabs with a click, selecting the tab clicked", () => {
    tabs()[2]!.click();
    expect(settings.current).toBe("trim");
    expect(shownPanels()).toEqual(["trim"]);
    expect(document.activeElement).toBe(tabs()[2]);
  });

  it("switches tabs with the left and right arrows on the tab bar, wrapping around", () => {
    settings.open();
    expect(press("ArrowRight")).toBe(true);
    expect(settings.current).toBe("mirror");
    expect(document.activeElement).toBe(tabs()[1]);
    press("ArrowLeft");
    press("ArrowLeft");
    expect(settings.current).toBe("trim");
  });

  it("switches tabs with PageUp and PageDown from anywhere on the screen, back on the tab bar", () => {
    settings.show("mirror");
    (settings.panel("mirror").firstElementChild as HTMLElement).focus();
    expect(press("PageDown")).toBe(true);
    expect(settings.current).toBe("trim");
    expect(document.activeElement).toBe(tabs()[2]);
    press("PageUp");
    expect(settings.current).toBe("mirror");
  });

  it("moves down from the tab bar into the tab's rows", () => {
    settings.show("mirror", true);
    press("ArrowDown");
    expect((document.activeElement as HTMLElement).textContent).toBe("Mirror row");
  });

  it("moves down from the tab bar to the tab's first row, even when something else lies nearer below", () => {
    const first = document.createElement("button");
    first.textContent = "Switch";
    const card = document.createElement("button");
    card.textContent = "Card";
    settings.panel("follow").append(first, card);
    // The switch sits far to the right, a card right under the tab.
    boxes.set(first, { left: 900, top: 160, width: 300, height: 40 });
    boxes.set(card, { left: 0, top: 220, width: 100, height: 200 });
    settings.show("follow", true);
    expect(press("ArrowDown")).toBe(true);
    expect(document.activeElement).toBe(first);
    // The other arrows on the tab bar keep their meaning.
    settings.show("follow", true);
    press("ArrowRight");
    expect(settings.current).toBe("mirror");
  });

  it("moves down from the tab bar as usual when the tab has nothing to select", () => {
    settings.show("trim", true);
    press("ArrowDown");
    expect(document.activeElement).toBe(tabs()[2]);
  });

  it("goes back with Escape and with the back button", () => {
    settings.open();
    expect(press("Escape")).toBe(true);
    (settings.root.querySelector(".back-button") as HTMLButtonElement).click();
    expect(backs).toBe(2);
  });

  it("marks the tabs that need the teacher's eye, and opens on the first of them", () => {
    settings.setAttention(new Set<Tab>(["trim"]));
    const badges = [...settings.root.querySelectorAll<HTMLElement>(".attention-badge")];
    expect(badges.map((badge) => badge.hidden)).toEqual([true, true, false]);
    expect(settings.needingAttention).toEqual(["trim"]);
    settings.open();
    expect(settings.current).toBe("trim");
    expect(document.activeElement).toBe(tabs()[2]);
  });

  it("opens on the tab shown last when nothing needs the teacher's eye", () => {
    settings.show("mirror");
    settings.open();
    expect(settings.current).toBe("mirror");
  });

  it("skips a hidden tab, and leaves it when it is hidden while on show", () => {
    settings.setTabHidden("follow", true);
    expect(settings.current).toBe("mirror");
    expect(tabs()[0]!.hidden).toBe(true);
    expect(settings.shownTabs).toEqual(["mirror", "trim"]);
    settings.show("follow");
    expect(settings.current).toBe("mirror");
    settings.step(1);
    settings.step(1);
    expect(settings.current).toBe("mirror");
    settings.setTabHidden("follow", false);
    expect(settings.shownTabs).toEqual(["follow", "mirror", "trim"]);
  });

  it("tells each time a tab is shown", () => {
    const shown: Tab[] = [];
    const told = new SettingsScreen<Tab>({
      className: "told",
      title: "Settings",
      backLabel: "Back",
      tabs: [
        { id: "follow", label: "Follow" },
        { id: "trim", label: "Trim" },
      ],
      back: () => undefined,
      shown: (id) => shown.push(id),
    });
    expect(shown).toEqual([]);
    told.open();
    told.step(1);
    told.show("follow");
    expect(shown).toEqual(["follow", "trim", "follow"]);
  });

  it("does not switch with a single tab", () => {
    settings.setTabHidden("follow", true);
    settings.setTabHidden("trim", true);
    expect(settings.step(1)).toBe(false);
    expect(settings.current).toBe("mirror");
  });

  it("shows notes at the top of a tab, and none when there are none", () => {
    const note = document.createElement("li");
    note.textContent = "The person you followed was not found again";
    settings.setNotes("follow", [note]);
    const list = settings.root.querySelector<HTMLElement>('[data-tab="follow"] .settings-notes')!;
    expect(list.hidden).toBe(false);
    expect(list.textContent).toBe("The person you followed was not found again");
    settings.setNotes("follow", []);
    expect(list.hidden).toBe(true);
  });

  it("refuses to be made without tabs", () => {
    expect(
      () => new SettingsScreen({ className: "x", title: "x", backLabel: "x", tabs: [], back: () => undefined }),
    ).toThrow();
  });
});
