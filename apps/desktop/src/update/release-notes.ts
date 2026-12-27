/**
 * The short summary of an update's release notes that the update dialog shows (ADR 0031): the
 * first lines of the notes as sentences, without headings, Markdown marks or links, cut on a
 * word. The release workflow
 * writes the notes from the release tag's message (docs/releasing.md); a manifest whose notes
 * are only a link has no summary.
 */

/** The most characters of the summary, so that the dialog fits the stage in large type. */
export const SUMMARY_MAX_CHARS = 160;

/** The most lines of the notes the summary takes. */
const SUMMARY_MAX_LINES = 3;

/** A Markdown heading ("## Novità"): a title, not news. */
const HEADING = /^\s*#{1,6}\s/;

/** A line that is only a web address. */
const LINK_ONLY = /^<?https?:\/\/\S+>?$/i;

/** The summary of `notes`, or `null` when there is nothing to say. */
export function summarizeNotes(notes: string | null): string | null {
  if (notes === null) {
    return null;
  }
  const lines = notes
    .split(/\r?\n/)
    .filter((line) => !HEADING.test(line))
    .map(plainLine)
    .filter((line) => line !== "" && !LINK_ONLY.test(line))
    .slice(0, SUMMARY_MAX_LINES);
  if (lines.length === 0) {
    return null;
  }
  return cutOnWord(lines.map(sentence).join(" "), SUMMARY_MAX_CHARS);
}

/** A line of Markdown as plain text: no heading, list or quote marks, links as their text. */
function plainLine(line: string): string {
  return line
    .trim()
    .replace(/^(?:[-*+]\s+|>\s*|\d+[.)]\s+)/, "")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_`]+/g, "")
    .trim();
}

/** `line` ending as a sentence, so that the lines read one after the other. */
function sentence(line: string): string {
  return /[.!?…:;]$/.test(line) ? line : `${line}.`;
}

/** `text` at most `max` characters long, cut after the last whole word with "…". */
function cutOnWord(text: string, max: number): string {
  const characters = [...text];
  if (characters.length <= max) {
    return text;
  }
  const head = characters.slice(0, max - 1).join("");
  const space = head.lastIndexOf(" ");
  const cut = space > max / 2 ? head.slice(0, space) : head;
  return `${cut.replace(/[\s,;:.–-]+$/, "")}…`;
}
