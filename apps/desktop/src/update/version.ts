/**
 * App versions as semantic versioning orders them (https://semver.org, §11), to tell whether an
 * update is newer than the version the teacher chose to skip (ADR 0031). The engine decides
 * whether an update is newer than the installed version with the same rules.
 */

/** A version: `major.minor.patch`, its pre-release identifiers, its build metadata ignored. */
export interface Version {
  readonly major: number;
  readonly minor: number;
  readonly patch: number;
  /** `["alpha", 2]` for `-alpha.2`; empty for a release. Numbers are numeric identifiers. */
  readonly preRelease: readonly (string | number)[];
}

const NUMBER = "0|[1-9]\\d*";
const IDENTIFIER = "[0-9A-Za-z-]+";
const VERSION = new RegExp(
  `^v?(${NUMBER})\\.(${NUMBER})\\.(${NUMBER})` +
    `(?:-(${IDENTIFIER}(?:\\.${IDENTIFIER})*))?` +
    `(?:\\+${IDENTIFIER}(?:\\.${IDENTIFIER})*)?$`,
);

/**
 * Reads `text` as a version (a leading `v` is allowed, as in a tag), or `null` when it is none:
 * a missing part, a leading zero in a number, an empty or numeric-with-leading-zero identifier.
 */
export function parseVersion(text: string): Version | null {
  const match = VERSION.exec(text.trim());
  if (match === null) {
    return null;
  }
  const preRelease: (string | number)[] = [];
  for (const identifier of match[4]?.split(".") ?? []) {
    if (/^\d+$/.test(identifier)) {
      if (identifier.length > 1 && identifier.startsWith("0")) {
        return null;
      }
      preRelease.push(Number(identifier));
    } else {
      preRelease.push(identifier);
    }
  }
  return { major: Number(match[1]), minor: Number(match[2]), patch: Number(match[3]), preRelease };
}

/** Negative when `a` comes before `b`, positive after, zero when they have the same precedence. */
export function compareVersions(a: Version, b: Version): number {
  const core = a.major - b.major || a.minor - b.minor || a.patch - b.patch;
  if (core !== 0) {
    return Math.sign(core);
  }
  // A pre-release comes before its release.
  if (a.preRelease.length === 0 || b.preRelease.length === 0) {
    return Math.sign(b.preRelease.length - a.preRelease.length);
  }
  const length = Math.min(a.preRelease.length, b.preRelease.length);
  for (let index = 0; index < length; index += 1) {
    const order = compareIdentifiers(a.preRelease[index]!, b.preRelease[index]!);
    if (order !== 0) {
      return order;
    }
  }
  // More identifiers, all equal before: later.
  return Math.sign(a.preRelease.length - b.preRelease.length);
}

/** Numeric identifiers by value, before alphanumeric ones, which compare in ASCII order. */
function compareIdentifiers(a: string | number, b: string | number): number {
  if (typeof a === "number" && typeof b === "number") {
    return Math.sign(a - b);
  }
  if (typeof a === "number") {
    return -1;
  }
  if (typeof b === "number") {
    return 1;
  }
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Whether `candidate` is a newer version than `than`; `false` when either is no version. */
export function isNewerVersion(candidate: string, than: string): boolean {
  const a = parseVersion(candidate);
  const b = parseVersion(than);
  return a !== null && b !== null && compareVersions(a, b) > 0;
}
