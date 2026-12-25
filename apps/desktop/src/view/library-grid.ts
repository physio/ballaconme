/**
 * The library grid (ADR 0024) as pure functions: how many tiles a page holds, which page a tile is
 * on, and where the selection goes with the arrow keys and the page keys. Tiles are numbered from
 * 0 in the library's order and laid out page by page, each page row by row from the left.
 *
 * - ← → move along a row; past its end they flip to the next (or previous) page, on the same row,
 *   wrapping around from the last page to the first. With a single page they wrap around inside
 *   the row.
 * - ↑ ↓ move along a column; past the bottom row ↓ flips to the next page, on its top row, and
 *   past the top row ↑ flips to the previous page, on its bottom row. Above the first page and
 *   below the last, the selection leaves the grid for what lies that way on the screen.
 * - PageUp and PageDown flip to the previous or next page, keeping the row and the column,
 *   wrapping around.
 *
 * A tile that would land past the end of a short last page lands on its last tile instead.
 */

import type { Direction } from "./navigation";

/** How many columns and rows of tiles a page of the grid shows. */
export interface GridShape {
  readonly columns: number;
  readonly rows: number;
}

/** The library's grid: four columns of two rows, large tiles that fit a 16:9 stage. */
export const LIBRARY_GRID: GridShape = { columns: 4, rows: 2 };

/** Where an arrow key takes the selection from a tile: another tile, or out of the grid. */
export type GridMove = { readonly kind: "tile"; readonly index: number } | { readonly kind: "leave" };

const LEAVE: GridMove = { kind: "leave" };

/** Whether `shape` has at least one whole column and row. */
function valid(shape: GridShape): boolean {
  return (
    Number.isInteger(shape.columns) && Number.isInteger(shape.rows) && shape.columns > 0 && shape.rows > 0
  );
}

/** How many tiles a page of `shape` shows; 0 for a shape without columns or rows. */
export function tilesPerPage(shape: GridShape = LIBRARY_GRID): number {
  return valid(shape) ? shape.columns * shape.rows : 0;
}

/** How many pages `count` tiles take: at least one, so that an empty library still has a page. */
export function pageCount(count: number, shape: GridShape = LIBRARY_GRID): number {
  const perPage = tilesPerPage(shape);
  if (perPage === 0 || !Number.isFinite(count) || count <= 0) {
    return 1;
  }
  return Math.ceil(Math.floor(count) / perPage);
}

/** The page the tile `index` is on; the first page for an index that is no tile. */
export function pageOf(index: number, shape: GridShape = LIBRARY_GRID): number {
  const perPage = tilesPerPage(shape);
  if (perPage === 0 || !Number.isInteger(index) || index < 0) {
    return 0;
  }
  return Math.floor(index / perPage);
}

/** The tiles of `page` among `count`, as the index of the first and the index past the last. */
export function pageRange(
  count: number,
  page: number,
  shape: GridShape = LIBRARY_GRID,
): { readonly start: number; readonly end: number } {
  const perPage = tilesPerPage(shape);
  const total = Number.isFinite(count) && count > 0 ? Math.floor(count) : 0;
  const shown = Math.min(Math.max(Number.isInteger(page) ? page : 0, 0), pageCount(total, shape) - 1);
  const start = Math.min(shown * perPage, total);
  return { start, end: Math.min(start + perPage, total) };
}

/** The last tile of `page`, which may be a short last page. */
function lastOnPage(count: number, page: number, shape: GridShape): number {
  return pageRange(count, page, shape).end - 1;
}

/**
 * Where the arrow key `direction` takes the selection from the tile `index` of `count` tiles (see
 * the module's comment): another tile, or `leave` for the screen to move the selection out of the
 * grid. An index that is no tile leaves.
 */
export function moveInGrid(
  count: number,
  index: number,
  direction: Direction,
  shape: GridShape = LIBRARY_GRID,
): GridMove {
  if (!valid(shape) || !Number.isInteger(count) || !Number.isInteger(index) || index < 0 || index >= count) {
    return LEAVE;
  }
  const { columns, rows } = shape;
  const perPage = columns * rows;
  const pages = pageCount(count, shape);
  const page = pageOf(index, shape);
  const start = page * perPage;
  const last = lastOnPage(count, page, shape);
  const local = index - start;
  const row = Math.floor(local / columns);
  const column = local % columns;
  const rowStart = start + row * columns;
  const rowEnd = Math.min(rowStart + columns - 1, last);
  const tile = (target: number): GridMove => (target === index ? LEAVE : { kind: "tile", index: target });
  /** The tile at `row` and `column` of `page`, or the page's last tile when it has none there. */
  const at = (onPage: number, atRow: number, atColumn: number): number =>
    Math.min(onPage * perPage + atRow * columns + atColumn, lastOnPage(count, onPage, shape));

  switch (direction) {
    case "right":
      if (index < rowEnd) {
        return tile(index + 1);
      }
      return pages === 1 ? tile(rowStart) : tile(at((page + 1) % pages, row, 0));
    case "left":
      if (index > rowStart) {
        return tile(index - 1);
      }
      return pages === 1 ? tile(rowEnd) : tile(at((page - 1 + pages) % pages, row, columns - 1));
    case "down":
      if (row < rows - 1 && rowStart + columns <= last) {
        return tile(Math.min(index + columns, last));
      }
      return page < pages - 1 ? tile(at(page + 1, 0, column)) : LEAVE;
    case "up":
      if (row > 0) {
        return tile(index - columns);
      }
      return page > 0 ? tile(at(page - 1, rows - 1, column)) : LEAVE;
  }
}

/**
 * The tile PageUp (`step` -1) or PageDown (`step` 1) takes the selection to from the tile `index`:
 * the same row and column of the previous or next page, wrapping around, or the last tile of a
 * short last page. `null` when there is a single page or `index` is no tile.
 */
export function turnPageFrom(
  count: number,
  index: number,
  step: -1 | 1,
  shape: GridShape = LIBRARY_GRID,
): number | null {
  const pages = pageCount(count, shape);
  if (!valid(shape) || pages < 2 || !Number.isInteger(index) || index < 0 || index >= count) {
    return null;
  }
  const perPage = tilesPerPage(shape);
  const page = pageOf(index, shape);
  const next = (page + step + pages) % pages;
  return Math.min(next * perPage + (index - page * perPage), lastOnPage(count, next, shape));
}

/**
 * The page PageUp (`step` -1) or PageDown (`step` 1) shows after `page`, wrapping around: for when
 * no tile is selected. The same page when there is only one.
 */
export function pageAfterTurn(count: number, page: number, step: -1 | 1, shape: GridShape = LIBRARY_GRID): number {
  const pages = pageCount(count, shape);
  const from = Math.min(Math.max(Number.isInteger(page) ? page : 0, 0), pages - 1);
  return (from + step + pages) % pages;
}

/**
 * The tile to select once the tile `removed` is gone and `count` tiles are left: the one that took
 * its place, or the new last one when it was the last; `null` when none is left.
 */
export function indexAfterRemoval(count: number, removed: number): number | null {
  if (!Number.isInteger(count) || count <= 0) {
    return null;
  }
  const at = Number.isInteger(removed) && removed > 0 ? removed : 0;
  return Math.min(at, count - 1);
}
