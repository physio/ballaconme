import { beforeEach, describe, expect, it } from "vitest";

import type { ChoreographyLibrary, LibraryEntry } from "../ipc/contract";
import { FakeEngine, sampleChoreographyLibrary } from "../ipc/fake-engine";
import {
  INITIAL_LIBRARY_STATE,
  LIBRARY_SEARCH_MIN_ENTRIES,
  LibraryFlow,
  matchesQuery,
  showsSearch,
  visibleEntries,
  type LibraryState,
} from "./library";

function entry(overrides: Partial<LibraryEntry> = {}): LibraryEntry {
  return { ...sampleChoreographyLibrary().entries[0]!, ...overrides };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

describe("matchesQuery", () => {
  const waka = entry({ title: "Waka Waka — BALLÒ di gruppo", videoUrl: "https://youtu.be/x1" });

  it("matches everything with an empty or blank query", () => {
    expect(matchesQuery(waka, "")).toBe(true);
    expect(matchesQuery(waka, "   ")).toBe(true);
  });

  it("finds a word of the title whatever its case and accents", () => {
    expect(matchesQuery(waka, "waka")).toBe(true);
    expect(matchesQuery(waka, "ballo")).toBe(true);
    expect(matchesQuery(waka, "BALLÓ")).toBe(true);
  });

  it("needs every word of the query, in any order", () => {
    expect(matchesQuery(waka, "gruppo waka")).toBe(true);
    expect(matchesQuery(waka, "gruppo tango")).toBe(false);
  });

  it("searches the address too, which is all an untitled entry has", () => {
    const untitled = entry({ title: null, videoUrl: "https://example.org/dance.mp4" });
    expect(matchesQuery(untitled, "example")).toBe(true);
    expect(matchesQuery(untitled, "waka")).toBe(false);
    expect(matchesQuery(waka, "youtu")).toBe(true);
  });
});

describe("visibleEntries and showsSearch", () => {
  const many = Array.from({ length: LIBRARY_SEARCH_MIN_ENTRIES }, (_, index) =>
    entry({ videoSourceId: `youtube:${index}`, title: `Dance ${index}` }),
  );

  it("shows nothing and no search before the entries are loaded", () => {
    expect(visibleEntries(INITIAL_LIBRARY_STATE)).toEqual([]);
    expect(showsSearch(INITIAL_LIBRARY_STATE)).toBe(false);
  });

  it("keeps the entries that match the query, in order", () => {
    const state: LibraryState = { ...INITIAL_LIBRARY_STATE, entries: many, query: "dance 3" };
    expect(visibleEntries(state).map((shown) => shown.title)).toEqual(["Dance 3"]);
  });

  it("shows the search field only from a long list", () => {
    const short = { ...INITIAL_LIBRARY_STATE, entries: many.slice(1) };
    expect(showsSearch(short)).toBe(false);
    expect(showsSearch({ ...INITIAL_LIBRARY_STATE, entries: many })).toBe(true);
  });
});

describe("LibraryFlow", () => {
  let engine: FakeEngine;
  let library: LibraryFlow;
  let logs: unknown[];
  let states: LibraryState[];

  beforeEach(() => {
    engine = new FakeEngine();
    logs = [];
    library = new LibraryFlow(engine, (message, detail) => logs.push([message, detail]));
    states = [];
    library.subscribe((state) => states.push(state));
  });

  it("loads the entries, showing that it is loading meanwhile", async () => {
    const loading = library.refresh();
    expect(library.state.loading).toBe(true);
    expect(library.state.entries).toBeNull();
    await loading;
    expect(library.state.loading).toBe(false);
    expect(library.state.entries).toEqual(sampleChoreographyLibrary().entries);
    expect(engine.calls).toEqual([{ command: "list_choreographies" }]);
  });

  it("loads an empty library", async () => {
    engine.library = { entries: [], storeProblems: [] };
    await library.refresh();
    expect(library.state.entries).toEqual([]);
    expect(library.state.error).toBeNull();
  });

  it("logs the entries that could not be read and shows the others", async () => {
    engine.library = { ...sampleChoreographyLibrary(), storeProblems: ["damaged file"] };
    await library.refresh();
    expect(library.state.entries).toHaveLength(2);
    expect(logs).toEqual([["choreography library problems", ["damaged file"]]]);
  });

  it("keeps the entries on show and tells why when loading fails", async () => {
    await library.refresh();
    engine.failNext("list_choreographies", "internal");
    await library.refresh();
    expect(library.state.entries).toHaveLength(2);
    expect(library.state.error).toBe("internal");
    expect(library.state.loading).toBe(false);
  });

  it("ignores an older answer that comes after a newer one", async () => {
    const answers: ((library: ChoreographyLibrary) => void)[] = [];
    engine.listChoreographies = () => new Promise((resolve) => answers.push(resolve));
    const first = library.refresh();
    const second = library.refresh();
    answers[1]!({ entries: [], storeProblems: [] });
    await second;
    answers[0]!(sampleChoreographyLibrary());
    await first;
    expect(library.state.entries).toEqual([]);
    expect(library.state.loading).toBe(false);
  });

  it("keeps the query and changes only when it differs", async () => {
    await library.refresh();
    library.setQuery("kids");
    library.setQuery("kids");
    expect(library.state.query).toBe("kids");
    expect(states.filter((state) => state.query === "kids")).toHaveLength(1);
    await library.refresh();
    expect(library.state.query).toBe("kids");
  });

  it("asks before deleting, and deletes only once confirmed", async () => {
    await library.refresh();
    const id = library.state.entries![0]!.videoSourceId;
    library.askToDelete(id);
    expect(library.state.confirming).toBe(id);
    expect(engine.calls.some((call) => call.command === "delete_choreography")).toBe(false);

    const deleting = library.confirmDelete();
    expect(library.state.deleting).toBe(id);
    await deleting;
    await settle();
    expect(library.state.confirming).toBeNull();
    expect(library.state.deleting).toBeNull();
    expect(library.state.entries!.map((shown) => shown.videoSourceId)).not.toContain(id);
    expect(engine.calls.slice(-2)).toEqual([
      { command: "delete_choreography", request: { videoSourceId: id } },
      { command: "list_choreographies" },
    ]);
  });

  it("keeps the entry when the teacher changes their mind", async () => {
    await library.refresh();
    const id = library.state.entries![0]!.videoSourceId;
    library.askToDelete(id);
    library.cancelDelete();
    expect(library.state.confirming).toBeNull();
    await library.confirmDelete();
    expect(engine.calls.some((call) => call.command === "delete_choreography")).toBe(false);
    expect(library.state.entries).toHaveLength(2);
  });

  it("does not ask about an entry it does not list", async () => {
    library.askToDelete("youtube:abcdefghijk");
    expect(library.state.confirming).toBeNull();
    await library.refresh();
    library.askToDelete("youtube:notlisted00");
    expect(library.state.confirming).toBeNull();
  });

  it("keeps the entry and tells why when deleting fails", async () => {
    await library.refresh();
    const id = library.state.entries![0]!.videoSourceId;
    library.askToDelete(id);
    engine.failNext("delete_choreography", "storeUnavailable");
    await library.confirmDelete();
    expect(library.state.error).toBe("storeUnavailable");
    expect(library.state.confirming).toBeNull();
    expect(library.state.deleting).toBeNull();
    expect(library.state.entries).toHaveLength(2);
  });

  it("refuses another deletion or a change of mind while deleting", async () => {
    await library.refresh();
    const [first, second] = library.state.entries!;
    library.askToDelete(first!.videoSourceId);
    const deleting = library.confirmDelete();
    library.askToDelete(second!.videoSourceId);
    library.cancelDelete();
    void library.confirmDelete();
    expect(library.state.confirming).toBe(first!.videoSourceId);
    await deleting;
    await settle();
    const deletions = engine.calls.filter((call) => call.command === "delete_choreography");
    expect(deletions).toHaveLength(1);
  });

  it("forgets a confirmation whose entry is gone after loading again", async () => {
    await library.refresh();
    const id = library.state.entries![0]!.videoSourceId;
    library.askToDelete(id);
    engine.library = { entries: [], storeProblems: [] };
    await library.refresh();
    expect(library.state.confirming).toBeNull();
  });
});
