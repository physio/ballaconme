/**
 * Builds the landing page (ADR 0032): reads the latest published release from GitHub, writes the
 * installer's link, version and size into `index.html`, and puts the site in `site/dist`.
 *
 * Run it with `node site/build.mjs`. A failed build leaves the published page as it was.
 */

import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const LATEST_RELEASE_URL = "https://api.github.com/repos/physio/ballaconme/releases/latest";
const RELEASE_DOWNLOADS = "https://github.com/physio/ballaconme/releases/download/";
const INSTALLER_SUFFIX = "_x64-setup.exe";

/**
 * The address of the online form where teachers without a GitHub account send their comments.
 * With `null`, the page asks them to write to whoever sent them the link.
 */
const FEEDBACK_FORM_URL =
  "https://docs.google.com/forms/d/e/1FAIpQLSfEvnrXe_cUCyO03zjwWIq9lV0IRAeqtndroSavnizaOvBLIg/viewform";

/** The installer of a release as GitHub's API describes it: its version, address and size. */
export function installerOf(release) {
  const installers = (release?.assets ?? []).filter((asset) => asset.name?.endsWith(INSTALLER_SUFFIX));
  if (installers.length !== 1) {
    throw new Error(`expected one installer in the release, found ${installers.length}`);
  }
  const [{ browser_download_url: url, size }] = installers;
  if (!/^v\d+\.\d+\.\d+/.test(release.tag_name ?? "")) {
    throw new Error(`the release tag is not a version: ${release.tag_name}`);
  }
  if (!url?.startsWith(RELEASE_DOWNLOADS)) {
    throw new Error(`the installer is not a download of this repository: ${url}`);
  }
  if (!Number.isInteger(size) || size <= 0) {
    throw new Error(`the installer has no valid size: ${size}`);
  }
  return { version: release.tag_name.slice(1), url, size };
}

/** A size in bytes as whole megabytes, at least 1: `138 MB`. */
export function megabytes(bytes) {
  return `${Math.max(1, Math.round(bytes / 1_000_000))} MB`;
}

/** `text` made safe for HTML content and quoted attributes. */
export function escapeHtml(text) {
  const entities = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
  return String(text).replace(/[&<>"']/g, (character) => entities[character]);
}

/** The sentence, in HTML, that tells teachers where to send their comments. */
export function feedbackHtml(formUrl) {
  if (formUrl === null) {
    return "Scrivi alla persona che ti ha mandato questa pagina: basta un messaggio.";
  }
  if (!URL.canParse(formUrl) || new URL(formUrl).protocol !== "https:") {
    throw new Error(`the feedback form is not an https address: ${formUrl}`);
  }
  return `<a href="${escapeHtml(formUrl)}">Compila il modulo online</a>: bastano pochi minuti e non serve un account.`;
}

/** Fills every `{{name}}` of `template` with `values`, which are HTML already. */
export function fillTemplate(template, values) {
  return template.replace(/\{\{(\w+)\}\}/g, (_, name) => {
    if (!Object.hasOwn(values, name)) {
      throw new Error(`the page has an unknown placeholder: ${name}`);
    }
    return values[name];
  });
}

/** The landing page for `release`. */
export function renderPage(template, release, formUrl = FEEDBACK_FORM_URL) {
  const { version, url, size } = installerOf(release);
  return fillTemplate(template, {
    version: escapeHtml(version),
    downloadUrl: escapeHtml(url),
    size: megabytes(size),
    feedback: feedbackHtml(formUrl),
  });
}

/** Asks GitHub for the latest release, with `token` when there is one. */
export async function fetchLatestRelease(token, request = fetch) {
  const response = await request(LATEST_RELEASE_URL, {
    headers: {
      accept: "application/vnd.github+json",
      "user-agent": "landing-page-build",
      ...(token ? { authorization: `Bearer ${token}` } : {}),
    },
  });
  if (!response.ok) {
    throw new Error(`GitHub answered ${response.status} for the latest release`);
  }
  return response.json();
}

/** Writes the site of `source` for `release` into `source/dist`, replacing the previous one. */
export async function buildSite(source, release) {
  // Rendered first: a page that cannot be made leaves the previous one in place.
  const page = renderPage(await readFile(join(source, "index.html"), "utf8"), release);
  const output = join(source, "dist");
  await rm(output, { recursive: true, force: true });
  await mkdir(output, { recursive: true });
  await writeFile(join(output, "index.html"), page);
  await cp(join(source, "style.css"), join(output, "style.css"));
  await cp(join(source, "images"), join(output, "images"), { recursive: true });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const release = await fetchLatestRelease(process.env.GITHUB_TOKEN);
  await buildSite(import.meta.dirname, release);
  console.log(`site/dist offers ${release.tag_name}`);
}
