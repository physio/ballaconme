import { beforeEach, describe, expect, it } from "vitest";

import type { ChoreographyLibrary, LibraryEntry } from "../ipc/contract";
import { FakeEngine, sampleChoreographyLibrary, sampleThumbnailDataUrl } from "../ipc/fake-engine";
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
    expect(engine.calls).toEqual([
      { command: "list_choreographies" },
      { command: "load_video_thumbnail", request: { videoSourceId: "youtube:abcdefghijk" } },
      {
        command: "load_video_thumbnail",
        request: { videoSourceId: "url:https://example.org/dance.mp4" },
      },
    ]);
  });

  it("shows the entries first, then the thumbnails of all of them at once", async () => {
    await library.refresh();
    const shown = states.find((state) => state.entries !== null && !state.loading);
    expect(shown?.thumbnails).toEqual({});
    expect(library.state.thumbnails).toEqual({
      "youtube:abcdefghijk": sampleThumbnailDataUrl(),
      "url:https://example.org/dance.mp4": null,
    });
  });

  it("counts a thumbnail that cannot be loaded as none, and logs it", async () => {
    engine.failNext("load_video_thumbnail", "internal");
    await library.refresh();
    expect(library.state.thumbnails["youtube:abcdefghijk"]).toBeNull();
    expect(logs).toHaveLength(1);
    expect(logs[0]).toEqual(["video thumbnail not loaded", expect.objectContaining({ code: "internal" })]);
    expect(library.state.error).toBeNull();
  });

  it("keeps the thumbnails on show while loading again, and forgets those of deleted entries", async () => {
    await library.refresh();
    const loading = library.refresh();
    expect(library.state.thumbnails["youtube:abcdefghijk"]).toBe(sampleThumbnailDataUrl());
    await loading;
    engine.library = { ...engine.library, entries: engine.library.entries.slice(1) };
    await library.refresh();
    expect(library.state.thumbnails).toEqual({ "url:https://example.org/dance.mp4": null });
  });

  it("loads no thumbnail for an empty library or one that cannot be listed", async () => {
    engine.library = { entries: [], storeProblems: [], playbackCacheBytes: 0 };
    await library.refresh();
    expect(library.state.thumbnails).toEqual({});
    engine.failNext("list_choreographies", "internal");
    await library.refresh();
    expect(engine.calls.some((call) => call.command === "load_video_thumbnail")).toBe(false);
  });

  it("ignores thumbnails loaded for an older listing", async () => {
    const answers: ((thumbnail: { dataUrl: string | null }) => void)[] = [];
    engine.loadVideoThumbnail = () => new Promise((resolve) => answers.push(resolve));
    const first = library.refresh();
    await settle();
    engine.library = { entries: [], storeProblems: [], playbackCacheBytes: 0 };
    await library.refresh();
    for (const answer of answers) {
      answer({ dataUrl: "data:image/jpeg;base64,AAAA" });
    }
    await first;
    expect(library.state.thumbnails).toEqual({});
  });

  it("copies the link of an entry and says so", async () => {
    const copied: string[] = [];
    library = new LibraryFlow(engine, () => undefined, async (text) => {
      copied.push(text);
    });
    await library.refresh();
    await library.copyLink("youtube:abcdefghijk");
    expect(copied).toEqual(["https://www.youtube.com/watch?v=abcdefghijk"]);
    expect(library.state.link).toEqual({ videoSourceId: "youtube:abcdefghijk", copied: true });
  });

  it("shows the link to copy by hand when the clipboard refuses it", async () => {
    library = new LibraryFlow(
      engine,
      (message, detail) => logs.push([message, detail]),
      () => Promise.reject(new Error("not allowed")),
    );
    await library.refresh();
    await library.copyLink("url:https://example.org/dance.mp4");
    expect(library.state.link).toEqual({
      videoSourceId: "url:https://example.org/dance.mp4",
      copied: false,
    });
    expect(logs.at(-1)).toEqual(["link not copied", new Error("not allowed")]);
  });

  it("copies nothing for an entry it does not list, and forgets the link of a deleted entry", async () => {
    const copied: string[] = [];
    library = new LibraryFlow(engine, () => undefined, async (text) => {
      copied.push(text);
    });
    await library.copyLink("youtube:abcdefghijk");
    expect(copied).toEqual([]);
    expect(library.state.link).toBeNull();
    await library.refresh();
    await library.copyLink("youtube:abcdefghijk");
    engine.library = { ...engine.library, entries: engine.library.entries.slice(1) };
    await library.refresh();
    expect(library.state.link).toBeNull();
  });

  it("loads an empty library", async () => {
    engine.library = { entries: [], storeProblems: [], playbackCacheBytes: 0 };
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
    answers[1]!({ entries: [], storeProblems: [], playbackCacheBytes: 0 });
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
    expect(
      engine.calls.filter((call) => call.command !== "load_video_thumbnail").slice(-2),
    ).toEqual([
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

  it("tells which entries are ready to dance and how much space the cache takes", async () => {
    await library.refresh();
    expect(library.state.entries!.map((shown) => shown.cachedBytes)).toEqual([73_400_320, null]);
    expect(library.state.cacheBytes).toBe(1_234_567_890);
    expect(INITIAL_LIBRARY_STATE.cacheBytes).toBe(0);
  });

  it("frees up space: empties the cache and loads the library again, no tile ready", async () => {
    await library.refresh();
    engine.calls.length = 0;
    const freed = await library.freeSpace();
    expect(freed).toBe(1_234_567_890);
    expect(engine.calls[0]).toEqual({ command: "empty_playback_cache" });
    expect(engine.calls[1]).toEqual({ command: "list_choreographies" });
    expect(library.state.entries!.every((shown) => shown.cachedBytes === null)).toBe(true);
    expect(library.state.entries).toHaveLength(2);
    expect(library.state.cacheBytes).toBe(0);
  });

  it("frees nothing from an empty cache", async () => {
    engine.library = { ...engine.library, playbackCacheBytes: 0 };
    await library.refresh();
    expect(await library.freeSpace()).toBe(0);
    expect(library.state.cacheBytes).toBe(0);
  });

  it("keeps the cache as it was and logs why when freeing up space fails", async () => {
    await library.refresh();
    engine.failNext("empty_playback_cache", "busy");
    engine.calls.length = 0;
    expect(await library.freeSpace()).toBeNull();
    expect(engine.calls).toEqual([{ command: "empty_playback_cache" }]);
    expect(library.state.cacheBytes).toBe(1_234_567_890);
    expect(library.state.entries![0]!.cachedBytes).toBe(73_400_320);
    expect(logs).toHaveLength(1);
  });

  it("lowers the cache's size when an entry with a cached video is deleted", async () => {
    await library.refresh();
    library.askToDelete("youtube:abcdefghijk");
    await library.confirmDelete();
    expect(library.state.cacheBytes).toBe(1_234_567_890 - 73_400_320);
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
    engine.library = { entries: [], storeProblems: [], playbackCacheBytes: 0 };
    await library.refresh();
    expect(library.state.confirming).toBeNull();
  });

  it("asks before analysing an entry again, and hands the confirmed entry over once", async () => {
    await library.refresh();
    const [first] = library.state.entries!;
    library.askToReanalyse(first!.videoSourceId);
    expect(library.state.confirmingReanalysis).toBe(first!.videoSourceId);
    expect(library.takeReanalysis()).toEqual(first);
    expect(library.state.confirmingReanalysis).toBeNull();
    expect(library.takeReanalysis()).toBeUndefined();
    expect(engine.calls.some((call) => call.command === "reanalyse_choreography")).toBe(false);
  });

  it("leaves the entry as it is when the teacher changes their mind about analysing it again", async () => {
    await library.refresh();
    library.askToReanalyse(library.state.entries![0]!.videoSourceId);
    library.cancelReanalyse();
    expect(library.state.confirmingReanalysis).toBeNull();
    expect(library.takeReanalysis()).toBeUndefined();
  });

  it("asks about one thing at a time: analysing again or deleting", async () => {
    await library.refresh();
    const [first, second] = library.state.entries!;
    library.askToDelete(first!.videoSourceId);
    library.askToReanalyse(second!.videoSourceId);
    expect(library.state.confirming).toBeNull();
    expect(library.state.confirmingReanalysis).toBe(second!.videoSourceId);
    library.askToDelete(first!.videoSourceId);
    expect(library.state.confirming).toBe(first!.videoSourceId);
    expect(library.state.confirmingReanalysis).toBeNull();
  });

  it("does not ask to analyse again an entry it does not list, or while deleting", async () => {
    library.askToReanalyse("youtube:abcdefghijk");
    expect(library.state.confirmingReanalysis).toBeNull();
    await library.refresh();
    library.askToReanalyse("youtube:notlisted00");
    expect(library.state.confirmingReanalysis).toBeNull();
    const [first, second] = library.state.entries!;
    library.askToDelete(first!.videoSourceId);
    const deleting = library.confirmDelete();
    library.askToReanalyse(second!.videoSourceId);
    expect(library.state.confirmingReanalysis).toBeNull();
    await deleting;
  });

  it("forgets a re-analysis to confirm whose entry is gone after loading again", async () => {
    await library.refresh();
    library.askToReanalyse(library.state.entries![0]!.videoSourceId);
    engine.library = { entries: [], storeProblems: [], playbackCacheBytes: 0 };
    await library.refresh();
    expect(library.state.confirmingReanalysis).toBeNull();
  });
});
