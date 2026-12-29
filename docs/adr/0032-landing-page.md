# ADR 0032 — A landing page on GitHub Pages, rebuilt at every release

- **Status:** Accepted
- **Date:** 2026-12-29

## Context

More teachers are about to try the alpha (#148). The GitHub Releases page is not made for them:
its notes are in English and the installer is one of six files. They need one page in Italian that
says what the game does, answers the questions a PE teacher asks first (privacy, equipment,
installation) and downloads the latest version.

- The installer's file name holds its version, so GitHub has no fixed address for the latest one.
- GitHub's API allows 60 anonymous requests an hour per address, and a whole school shares one.
- The page must not contain third-party video content, students or trademarks.

## Decision

1. **A static page in `site/`**, one HTML file, one stylesheet and images, published on GitHub
   Pages by `.github/workflows/pages.yml`. No framework, scripts, cookies, analytics or
   third-party resources.
2. **The download is written into the page when it is built.** `site/build.mjs` reads the latest
   release and fills in the installer's link, version and size. The workflow runs when a release
   is published, so the page follows every release. The button works without JavaScript.
3. **A failed build publishes nothing**: a release without exactly one installer leaves the
   previous page online, which still offers a working version.
4. **The screenshots come from the UI's demo mode**, with drawn dancers and invented titles.
5. **The page may be found by search engines** (product owner decision, 2026-12-29). This ends the
   rule of no public announcement before the gym field test (#29).

## Alternatives considered

- **Asking the API from the visitor's browser**: always current, but it needs JavaScript and hits
  the rate limit behind a school's shared address.
- **A second copy of the installer with a fixed name**: a fixed link, but 138 MB more in every
  release, and the page still could not say which version it offers.

## Consequences

- The `github-pages` environment must accept deployments from `v*` tags, because a release event
  runs on its tag ([releasing.md](../releasing.md#the-landing-page)).
- Unpublishing or deleting a release breaks the button until the workflow runs again by hand.
- The screenshots are retaken by hand when the UI changes.
