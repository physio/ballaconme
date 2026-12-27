import { describe, expect, it } from "vitest";

import { SUMMARY_MAX_CHARS, summarizeNotes } from "./release-notes";

describe("summarizeNotes", () => {
  it("keeps short notes as they are", () => {
    expect(summarizeNotes("Il gioco ora ti chiede se aggiornarlo.")).toBe(
      "Il gioco ora ti chiede se aggiornarlo.",
    );
  });

  it("joins the first three lines as sentences, without headings, Markdown marks or links", () => {
    const notes = [
      "## Novità",
      "",
      "- **Aggiornamenti**: il gioco li cerca da solo.",
      "* Il [menu](https://example.org) mostra la versione.",
      "- Una riga senza punto",
      "- Una quarta riga che non entra.",
    ].join("\n");
    expect(summarizeNotes(notes)).toBe(
      "Aggiornamenti: il gioco li cerca da solo. Il menu mostra la versione. Una riga senza punto.",
    );
  });

  it("has nothing to say for notes that are only a link, blank or missing", () => {
    expect(summarizeNotes("https://github.com/physio/ballaconme/releases/tag/v0.2.0")).toBeNull();
    expect(summarizeNotes(" \n\n ")).toBeNull();
    expect(summarizeNotes("## Novità")).toBeNull();
    expect(summarizeNotes("")).toBeNull();
    expect(summarizeNotes(null)).toBeNull();
  });

  it("cuts long notes after a whole word, with an ellipsis, within the limit", () => {
    const notes = "parola ".repeat(60);
    const summary = summarizeNotes(notes)!;
    expect([...summary].length).toBeLessThanOrEqual(SUMMARY_MAX_CHARS);
    expect(summary.endsWith("parola…")).toBe(true);
  });

  it("cuts a single endless word where it must, counting characters, not code units", () => {
    const summary = summarizeNotes("💃".repeat(SUMMARY_MAX_CHARS * 2))!;
    expect([...summary]).toHaveLength(SUMMARY_MAX_CHARS);
    expect(summary.endsWith("💃…")).toBe(true);
  });

  it("reads Windows line ends", () => {
    expect(summarizeNotes("Prima riga\r\nSeconda riga")).toBe("Prima riga. Seconda riga.");
  });
});
