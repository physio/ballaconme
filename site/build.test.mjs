import assert from "node:assert/strict";
import { access, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import {
  buildSite,
  escapeHtml,
  feedbackHtml,
  fetchLatestRelease,
  fillTemplate,
  installerOf,
  megabytes,
  renderPage,
} from "./build.mjs";

const DOWNLOADS = "https://github.com/physio/ballaconme/releases/download/v0.2.0-alpha.1/";
const INSTALLER = {
  name: "Ballaconme_0.2.0-alpha.1_x64-setup.exe",
  size: 137_658_581,
  browser_download_url: `${DOWNLOADS}Ballaconme_0.2.0-alpha.1_x64-setup.exe`,
};
const RELEASE = {
  tag_name: "v0.2.0-alpha.1",
  assets: [
    { ...INSTALLER, name: `${INSTALLER.name}.sig`, size: 460 },
    INSTALLER,
    { name: "latest.json", size: 848, browser_download_url: `${DOWNLOADS}latest.json` },
  ],
};
const TEMPLATE = '<a href="{{downloadUrl}}">{{version}} {{size}}</a> {{feedback}}';

test("picks the installer among the files of a release, not its signature", () => {
  assert.deepEqual(installerOf(RELEASE), {
    version: "0.2.0-alpha.1",
    url: INSTALLER.browser_download_url,
    size: 137_658_581,
  });
});

test("refuses a release without exactly one installer", () => {
  assert.throws(() => installerOf({ ...RELEASE, assets: [] }), /found 0/);
  assert.throws(() => installerOf({ tag_name: "v1.0.0" }), /found 0/);
  assert.throws(() => installerOf(null), /found 0/);
  assert.throws(() => installerOf({ ...RELEASE, assets: [INSTALLER, INSTALLER] }), /found 2/);
});

test("refuses a tag that is not a version, a foreign address and an invalid size", () => {
  const withInstaller = (change) => ({ ...RELEASE, assets: [{ ...INSTALLER, ...change }] });
  assert.throws(() => installerOf({ ...RELEASE, tag_name: "nightly" }), /not a version/);
  assert.throws(() => installerOf({ ...RELEASE, tag_name: undefined }), /not a version/);
  assert.throws(
    () => installerOf(withInstaller({ browser_download_url: "https://example.org/a_x64-setup.exe" })),
    /not a download of this repository/,
  );
  assert.throws(() => installerOf(withInstaller({ size: 0 })), /no valid size/);
  assert.throws(() => installerOf(withInstaller({ size: Number.NaN })), /no valid size/);
});

test("writes sizes in whole megabytes, never zero", () => {
  assert.equal(megabytes(137_658_581), "138 MB");
  assert.equal(megabytes(1_499_999), "1 MB");
  assert.equal(megabytes(1), "1 MB");
});

test("escapes the characters that mean something in HTML", () => {
  assert.equal(escapeHtml(`<a b="c" d='e'>&`), "&lt;a b=&quot;c&quot; d=&#39;e&#39;&gt;&amp;");
  assert.equal(escapeHtml("0.2.0-alpha.1"), "0.2.0-alpha.1");
  assert.equal(escapeHtml(""), "");
});

test("links the feedback form, or names who sent the page while there is none", () => {
  assert.match(feedbackHtml("https://example.org/form?a=1&b=2"), /href="https:\/\/example\.org\/form\?a=1&amp;b=2"/);
  assert.match(feedbackHtml(null), /persona che ti ha mandato/);
  assert.doesNotMatch(feedbackHtml(null), /<a/);
});

test("refuses a feedback form that is not an https address", () => {
  assert.throws(() => feedbackHtml("javascript:alert(1)"), /not an https address/);
  assert.throws(() => feedbackHtml(""), /not an https address/);
});

test("fills every occurrence of a placeholder and refuses an unknown one", () => {
  assert.equal(fillTemplate("{{a}}-{{a}}", { a: "$&" }), "$&-$&");
  assert.equal(fillTemplate("nothing", {}), "nothing");
  assert.throws(() => fillTemplate("{{typo}}", { a: "1" }), /unknown placeholder: typo/);
  assert.throws(() => fillTemplate("{{toString}}", {}), /unknown placeholder: toString/);
});

test("renders the release into the page", () => {
  assert.equal(
    renderPage(TEMPLATE, RELEASE, "https://example.org/form").split(" <a")[0],
    `<a href="${INSTALLER.browser_download_url}">0.2.0-alpha.1 138 MB</a>`,
  );
});

test("the real page takes the release, and every local file it names exists", async () => {
  const page = renderPage(await readFile(join(import.meta.dirname, "index.html"), "utf8"), RELEASE);
  assert.ok(page.includes(`href="${INSTALLER.browser_download_url}"`));
  assert.doesNotMatch(page, /\{\{|\}\}/);
  const files = [...page.matchAll(/(?:src|href|content)="(?:https:\/\/physio\.github\.io\/ballaconme\/)?((?:images\/|style)[^"]+)"/g)].map((match) => match[1]);
  assert.ok(files.length > 3);
  await Promise.all(files.map((file) => access(join(import.meta.dirname, file))));
  const ids = new Set([...page.matchAll(/ id="([^"]+)"/g)].map((match) => match[1]));
  for (const [, id] of page.matchAll(/href="#([^"]+)"/g)) {
    assert.ok(ids.has(id), `no section #${id}`);
  }
});

test("asks GitHub for the latest release, signed in only with a token", async () => {
  const seen = [];
  const request = async (url, options) => {
    seen.push([url, options.headers.authorization]);
    return new Response(JSON.stringify(RELEASE));
  };
  assert.deepEqual(await fetchLatestRelease("secret", request), RELEASE);
  await fetchLatestRelease(undefined, request);
  assert.match(seen[0][0], /physio\/ballaconme\/releases\/latest$/);
  assert.deepEqual(seen.map(([, authorization]) => authorization), ["Bearer secret", undefined]);
});

test("fails when GitHub answers with an error or with something that is not JSON", async () => {
  await assert.rejects(fetchLatestRelease(undefined, async () => new Response("", { status: 404 })), /404/);
  await assert.rejects(fetchLatestRelease(undefined, async () => new Response("<html>")), SyntaxError);
});

test("writes the site, and keeps the previous one when the page cannot be made", async (t) => {
  const source = await mkdtemp(join(tmpdir(), "landing-"));
  t.after(() => rm(source, { recursive: true, force: true }));
  await mkdir(join(source, "images"));
  await writeFile(join(source, "index.html"), TEMPLATE);
  await writeFile(join(source, "style.css"), "body{}");
  await writeFile(join(source, "images", "a.webp"), "image");

  await buildSite(source, RELEASE);
  const built = await readFile(join(source, "dist", "index.html"), "utf8");
  assert.ok(built.includes("0.2.0-alpha.1 138 MB"));
  assert.equal(await readFile(join(source, "dist", "images", "a.webp"), "utf8"), "image");
  assert.equal(await readFile(join(source, "dist", "style.css"), "utf8"), "body{}");

  await assert.rejects(buildSite(source, { ...RELEASE, assets: [] }));
  assert.equal(await readFile(join(source, "dist", "index.html"), "utf8"), built);
});
