// @vitest-environment happy-dom

import { describe, expect, it } from "vitest";

import { stringsFor } from "../i18n/strings";
import type { BibColour } from "../ipc/contract";
import { clipPlayerName } from "../round/player-name";
import { PlayerCard, type PlayerCardState } from "./player-card";

const strings = stringsFor("it");

function card(index = 1, name = ""): {
  card: PlayerCard;
  added: number[];
  removed: number[];
  bibs: [number, BibColour][];
  dancers: [number, number][];
} {
  const added: number[] = [];
  const removed: number[] = [];
  const bibs: [number, BibColour][] = [];
  const dancers: [number, number][] = [];
  const created = new PlayerCard(strings, index, name, {
    add: (at) => added.push(at),
    remove: (at) => removed.push(at),
    chooseBib: (at, colour) => bibs.push([at, colour]),
    chooseDancer: (at, trackId) => dancers.push([at, trackId]),
  });
  document.body.replaceChildren(created.root);
  return { card: created, added, removed, bibs, dancers };
}

const active: PlayerCardState = {
  active: true,
  removable: false,
  colour: "#123456",
  bib: null,
  bibChoices: [],
  dancer: null,
};

describe("PlayerCard", () => {
  it("shows an active player's number, name and colour, without bib or dancer by zone", () => {
    const { card: shown } = card(1, "Anna");
    shown.show(active);
    expect(shown.root.dataset.player).toBe("2");
    expect(shown.root.classList.contains("empty")).toBe(false);
    expect(shown.root.style.getPropertyValue("--player-color")).toBe("#123456");
    expect(shown.name.value).toBe("Anna");
    expect(shown.name.placeholder).toBe(strings.player(2));
    expect(shown.name.getAttribute("aria-label")).toBe(strings.playerNameLabel(2));
    expect(shown.addButton.hidden).toBe(true);
    expect(shown.removeButton.hidden).toBe(true);
    expect(shown.bib.root.hidden).toBe(true);
    expect(shown.dancer.root.hidden).toBe(true);
  });

  it("offers to add the players up to an inactive card", () => {
    const { card: shown, added } = card(3);
    shown.show({ ...active, active: false });
    expect(shown.root.classList.contains("empty")).toBe(true);
    expect(shown.addButton.hidden).toBe(false);
    expect(shown.addButton.getAttribute("aria-label")).toBe(strings.addPlayerLabel(4));
    shown.addButton.click();
    expect(added).toEqual([3]);
  });

  it("lets the last player be removed, and only when told so", () => {
    const { card: shown, removed } = card(2);
    shown.show({ ...active, removable: true });
    expect(shown.removeButton.hidden).toBe(false);
    expect(shown.removeButton.getAttribute("aria-label")).toBe(strings.removePlayerLabel(3));
    shown.removeButton.click();
    expect(removed).toEqual([2]);
    // An inactive card never offers to remove, even if told it is removable.
    shown.show({ ...active, active: false, removable: true });
    expect(shown.removeButton.hidden).toBe(true);
  });

  it("steps the bib through the colours offered and asks for the next one", () => {
    const { card: shown, bibs } = card(0);
    shown.show({ ...active, bib: "red", bibChoices: ["red", "orange", "green"] });
    expect(shown.bib.root.hidden).toBe(false);
    expect(shown.bib.root.dataset.value).toBe("red");
    expect(shown.bib.root.textContent).toContain(strings.bibColours.red);
    expect(shown.bib.root.querySelector(".bib-dot")).not.toBeNull();
    shown.bib.root.click();
    expect(bibs).toEqual([[0, "orange"]]);
  });

  it("offers no step when the player's own bib is the only colour left", () => {
    const { card: shown, bibs } = card(0);
    shown.show({ ...active, bib: "blue", bibChoices: ["blue"] });
    shown.bib.root.click();
    expect(bibs).toEqual([]);
  });

  it("shows whom the player follows, with their snapshot, and asks for the next dancer", () => {
    const { card: shown, dancers } = card(1);
    const picture = document.createElement("img");
    shown.show({
      ...active,
      dancer: {
        trackIds: [3, 0],
        current: 3,
        name: (trackId) => `Ballerino ${trackId}`,
        picture: (trackId) => (trackId === 3 ? picture : null),
      },
    });
    expect(shown.dancer.root.hidden).toBe(false);
    expect(shown.dancer.root.textContent).toContain("Ballerino 3");
    expect(shown.dancer.root.contains(picture)).toBe(true);
    shown.dancer.root.click();
    expect(dancers).toEqual([[1, 0]]);
  });

  it("cuts a name too long while it is typed, and when it is given", () => {
    const { card: shown } = card(0, "Annabella Margherita Rossi");
    expect(shown.name.value).toBe(clipPlayerName("Annabella Margherita Rossi"));
    shown.name.value = "Giovanni Battista Esposito";
    shown.name.dispatchEvent(new Event("input"));
    expect(shown.name.value).toBe(clipPlayerName("Giovanni Battista Esposito"));
    expect(shown.name.value.length).toBeLessThan("Giovanni Battista Esposito".length);
  });
});
