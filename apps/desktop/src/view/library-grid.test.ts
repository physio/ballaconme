import { describe, expect, it } from "vitest";

import {
  LIBRARY_GRID,
  indexAfterRemoval,
  moveInGrid,
  pageCount,
  pageOf,
  pageRange,
  tilesPerPage,
  pageAfterTurn,
  turnPageFrom,
  type GridShape,
} from "./library-grid";

/** Four columns of two rows: tiles 0–7 on the first page, 8–15 on the second, and so on. */
const GRID: GridShape = { columns: 4, rows: 2 };

const tile = (index: number) => ({ kind: "tile", index });
const leave = { kind: "leave" };

describe("the library grid's shape", () => {
  it("shows four columns of two rows, eight large tiles a page", () => {
    expect(LIBRARY_GRID).toEqual({ columns: 4, rows: 2 });
    expect(tilesPerPage()).toBe(8);
  });

  it("holds no tile in a shape without columns or rows", () => {
    expect(tilesPerPage({ columns: 0, rows: 2 })).toBe(0);
    expect(tilesPerPage({ columns: 4, rows: -1 })).toBe(0);
    expect(tilesPerPage({ columns: 2.5, rows: 2 })).toBe(0);
  });
});

describe("pageCount", () => {
  it("counts the pages the tiles take, the last one possibly short", () => {
    expect(pageCount(8, GRID)).toBe(1);
    expect(pageCount(9, GRID)).toBe(2);
    expect(pageCount(30, GRID)).toBe(4);
  });

  it("gives an empty library one page, so that the grid always has a page to show", () => {
    expect(pageCount(0, GRID)).toBe(1);
    expect(pageCount(-3, GRID)).toBe(1);
    expect(pageCount(Number.NaN, GRID)).toBe(1);
    expect(pageCount(5, { columns: 0, rows: 0 })).toBe(1);
  });

  it("fills a page exactly at its boundary", () => {
    expect(pageCount(16, GRID)).toBe(2);
    expect(pageCount(17, GRID)).toBe(3);
  });
});

describe("pageOf", () => {
  it("finds the page of a tile", () => {
    expect(pageOf(0, GRID)).toBe(0);
    expect(pageOf(7, GRID)).toBe(0);
    expect(pageOf(8, GRID)).toBe(1);
    expect(pageOf(29, GRID)).toBe(3);
  });

  it("gives the first page for an index that is no tile", () => {
    expect(pageOf(-1, GRID)).toBe(0);
    expect(pageOf(1.5, GRID)).toBe(0);
    expect(pageOf(Number.NaN, GRID)).toBe(0);
  });
});

describe("pageRange", () => {
  it("gives the tiles of a full page and of a short last page", () => {
    expect(pageRange(30, 0, GRID)).toEqual({ start: 0, end: 8 });
    expect(pageRange(30, 3, GRID)).toEqual({ start: 24, end: 30 });
  });

  it("keeps a page past the last, or before the first, on the grid's pages", () => {
    expect(pageRange(30, 9, GRID)).toEqual({ start: 24, end: 30 });
    expect(pageRange(30, -2, GRID)).toEqual({ start: 0, end: 8 });
  });

  it("gives an empty range for an empty library", () => {
    expect(pageRange(0, 0, GRID)).toEqual({ start: 0, end: 0 });
  });
});

describe("moveInGrid", () => {
  describe("along a row", () => {
    it("moves to the next and previous tile of the row", () => {
      expect(moveInGrid(30, 1, "right", GRID)).toEqual(tile(2));
      expect(moveInGrid(30, 2, "left", GRID)).toEqual(tile(1));
    });

    it("moves to the next page on the same row past the row's last tile", () => {
      // Tile 7 ends the second row of the first page: tile 12 starts the second row of the next.
      expect(moveInGrid(30, 3, "right", GRID)).toEqual(tile(8));
      expect(moveInGrid(30, 7, "right", GRID)).toEqual(tile(12));
    });

    it("moves to the previous page on the same row before the row's first tile", () => {
      expect(moveInGrid(30, 12, "left", GRID)).toEqual(tile(7));
      expect(moveInGrid(30, 8, "left", GRID)).toEqual(tile(3));
    });

    it("wraps around from the last page to the first, and back", () => {
      expect(moveInGrid(30, 27, "right", GRID)).toEqual(tile(0));
      expect(moveInGrid(30, 0, "left", GRID)).toEqual(tile(27));
    });

    it("lands on the last tile of a short last page that has no tile on that row", () => {
      // The last page holds tiles 24–29: its second row has 28 and 29 only.
      expect(moveInGrid(30, 23, "right", GRID)).toEqual(tile(28));
      expect(moveInGrid(26, 23, "right", GRID)).toEqual(tile(25));
      expect(moveInGrid(26, 4, "left", GRID)).toEqual(tile(25));
    });

    it("moves on from the last tile of a short row to the next page", () => {
      expect(moveInGrid(30, 29, "right", GRID)).toEqual(tile(4));
    });

    it("wraps around inside the row when there is a single page", () => {
      expect(moveInGrid(6, 3, "right", GRID)).toEqual(tile(0));
      expect(moveInGrid(6, 0, "left", GRID)).toEqual(tile(3));
      expect(moveInGrid(6, 5, "right", GRID)).toEqual(tile(4));
      expect(moveInGrid(6, 4, "left", GRID)).toEqual(tile(5));
    });

    it("leaves the grid from a tile alone on its row of a single page", () => {
      expect(moveInGrid(1, 0, "right", GRID)).toEqual(leave);
      expect(moveInGrid(1, 0, "left", GRID)).toEqual(leave);
      expect(moveInGrid(5, 4, "right", GRID)).toEqual(leave);
    });
  });

  describe("along a column", () => {
    it("moves to the tile below and above on the same page", () => {
      expect(moveInGrid(30, 1, "down", GRID)).toEqual(tile(5));
      expect(moveInGrid(30, 5, "up", GRID)).toEqual(tile(1));
    });

    it("moves to the next page, top row, same column, past the bottom row", () => {
      expect(moveInGrid(30, 6, "down", GRID)).toEqual(tile(10));
    });

    it("moves to the previous page, bottom row, same column, past the top row", () => {
      expect(moveInGrid(30, 10, "up", GRID)).toEqual(tile(6));
    });

    it("leaves the grid above the first page and below the last", () => {
      expect(moveInGrid(30, 2, "up", GRID)).toEqual(leave);
      expect(moveInGrid(30, 29, "down", GRID)).toEqual(leave);
      expect(moveInGrid(8, 6, "down", GRID)).toEqual(leave);
    });

    it("lands on the last tile of a short page when the column below is empty", () => {
      // Six tiles: the second row has 4 and 5 only.
      expect(moveInGrid(6, 3, "down", GRID)).toEqual(tile(5));
      // The last page holds 24 and 25: from column 3 of the page before, ↓ lands on 25.
      expect(moveInGrid(26, 23, "down", GRID)).toEqual(tile(25));
    });

    it("leaves a short last page of a single row downwards, and goes up to the page before", () => {
      // Ten tiles: the second page holds 8 and 9, on one row.
      expect(moveInGrid(10, 9, "down", GRID)).toEqual(leave);
      expect(moveInGrid(10, 9, "up", GRID)).toEqual(tile(5));
      expect(moveInGrid(10, 6, "down", GRID)).toEqual(tile(9));
    });
  });

  it("leaves the grid for an index that is no tile, or an empty library", () => {
    expect(moveInGrid(0, 0, "right", GRID)).toEqual(leave);
    expect(moveInGrid(5, 5, "left", GRID)).toEqual(leave);
    expect(moveInGrid(5, -1, "down", GRID)).toEqual(leave);
    expect(moveInGrid(5, 1.5, "up", GRID)).toEqual(leave);
    expect(moveInGrid(5, 1, "up", { columns: 0, rows: 2 })).toEqual(leave);
  });
});

describe("turnPageFrom", () => {
  it("moves to the next page on page down keeping the row and the column", () => {
    expect(turnPageFrom(30, 5, 1, GRID)).toBe(13);
    expect(turnPageFrom(30, 13, -1, GRID)).toBe(5);
  });

  it("wraps around from the last page to the first, and back", () => {
    expect(turnPageFrom(30, 25, 1, GRID)).toBe(1);
    expect(turnPageFrom(30, 1, -1, GRID)).toBe(25);
  });

  it("lands on the last tile of a short last page", () => {
    expect(turnPageFrom(30, 23, 1, GRID)).toBe(29);
    expect(turnPageFrom(30, 7, -1, GRID)).toBe(29);
    expect(turnPageFrom(9, 6, 1, GRID)).toBe(8);
  });

  it("does nothing with a single page, an empty library or an index that is no tile", () => {
    expect(turnPageFrom(8, 3, 1, GRID)).toBeNull();
    expect(turnPageFrom(0, 0, 1, GRID)).toBeNull();
    expect(turnPageFrom(30, 30, 1, GRID)).toBeNull();
    expect(turnPageFrom(30, -1, -1, GRID)).toBeNull();
  });
});

describe("pageAfterTurn", () => {
  it("shows the next and previous page, wrapping around", () => {
    expect(pageAfterTurn(30, 0, 1, GRID)).toBe(1);
    expect(pageAfterTurn(30, 3, 1, GRID)).toBe(0);
    expect(pageAfterTurn(30, 0, -1, GRID)).toBe(3);
  });

  it("stays on the only page", () => {
    expect(pageAfterTurn(8, 0, 1, GRID)).toBe(0);
    expect(pageAfterTurn(0, 0, -1, GRID)).toBe(0);
  });

  it("starts from the grid's pages when the page is out of them", () => {
    expect(pageAfterTurn(30, 7, 1, GRID)).toBe(0);
    expect(pageAfterTurn(30, Number.NaN, 1, GRID)).toBe(1);
  });
});

describe("indexAfterRemoval", () => {
  it("selects the tile that took the removed tile's place", () => {
    expect(indexAfterRemoval(4, 2)).toBe(2);
  });

  it("selects the new last tile when the last one was removed", () => {
    expect(indexAfterRemoval(4, 4)).toBe(3);
  });

  it("selects nothing once the library is empty", () => {
    expect(indexAfterRemoval(0, 0)).toBeNull();
  });

  it("selects the first tile for a removed index that is no tile", () => {
    expect(indexAfterRemoval(3, -1)).toBe(0);
    expect(indexAfterRemoval(3, Number.NaN)).toBe(0);
  });
});
