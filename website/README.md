# Open Control Engine user guide

This static Astro/Starlight guide is a local preview. The engineering book
remains the contract reference and publishes independently. Release source
links and the Quickstart target the tag in `src/guide.mjs`; the book links
open the existing hosted chapters.

## Build and review

Use a Git checkout with that tag available (`git fetch origin --tags` if
missing), Node 26 and npm. Run from `website/`:

```sh
npm ci
npx playwright install chromium
npm run verify
npm run preview -- --host 127.0.0.1 --port 46372
```

Open <http://127.0.0.1:46372/open-control-engine/>. `npm run dev` serves
edits; production search and the recovery page should be tested on the build.
Use `heavy npm run verify` on hosts with the shared build wrapper.

`verify` runs `astro check`, `tsc --noEmit`, ESLint, the production build
and `npm test`. The test starts and stops its own local preview (port
46371), checks local destinations (including fragments in the destination
document), headings, theme selection and page width
at 320, 390, 768, 1024 and 1440 CSS pixels, and runs axe at both extremes.
It exercises search, keyboard navigation, mobile navigation, nested reload,
404 recovery and a no-script reading path. Automated checks do not replace
reading screenshots or testing with assistive technology.

To include live external HTTP checks and save screenshots outside the site,
run after building:

```sh
CHECK_EXTERNAL=1 DOCS_SCREENSHOTS=../_proof/guide heavy npm test
```

Omit `heavy` where unavailable. External checks need network access; they
check HTTP responses, not remote fragment IDs. Inspect the linked sections
when changing references.

## Refresh the guide

Update the release tag and navigation in `src/guide.mjs`. Review the
historical upgrade baseline (0.10.0 in `src/content/docs/explore/scope.mdx`)
against the new changelog. Independently verify the library tag (v0.3.0
in `src/content/docs/explore/library.mdx`), rule card and verification
procedure against the tagged engine README's bundle revision and content ID.
These pins do not track the current engine version. `Quickstart.astro`
reads the example from that Git tag at build time. Keep runnable instructions
in the task pages and contracts in the book. For a release, follow **Build
from source** in a clean directory and run **Test an economizer** (including
the intentional failure and recovery) and **Embed with Rust** there. Compare
each reported value, the tagged API and the scope page with the release.
The website checks do not execute Cargo. Keep `dist/`, `.astro/`, browser
captures and dependencies out of Git. Building the guide does not publish it.
