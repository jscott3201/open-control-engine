import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { readdirSync } from 'node:fs';
import { apiJourney } from './api-journey.mjs';
import { preview } from 'astro';
import { chromium } from 'playwright';
import { AxeBuilder } from '@axe-core/playwright';
import { base, book, origin, release, sidebar, revision } from '../src/guide.mjs';
import { checkExternal } from './links.mjs';
import { themeChecks } from './theme.mjs';
import { assets } from '../src/chapters.mjs';
import legacy from './book-v0.11.0.json' with { type: 'json' };

const routes = [base, ...sidebar.flatMap(group => group.items.map(item => `${base}${item.slug}/`))];
const chapters = [`${book}architecture.html`, `${book}design/replay.html`, `${base}quickstart.html`, `${base}toc.html`, `${base}print.html`];
const destinations = new Set([...routes, ...[...Object.keys(legacy.pages), ...assets].map(p => base + p)]);
for (const file of readdirSync('dist/api/oce_api')) {
  if (file.endsWith('.html')) destinations.add(`${base}api/oce_api/${file}`);
}
const missingPath = `${base}nested/absent/`;
const screenshots = process.env.DOCS_SCREENSHOTS;
if (screenshots) await mkdir(screenshots, { recursive: true });
const server = await preview({ server: { host: '127.0.0.1', port: 46371 } });
const local = `http://127.0.0.1:${server.port}`;
const external = new Set();
/** @type {string[]} */
const problems = [];

/** @param {import('playwright').Page} page */
async function checkLinks(page) {
  const links = await page.locator('a[href]').evaluateAll(nodes =>
    nodes.map(node => ({ href: /** @type {HTMLAnchorElement} */ (node).href, citation: node.getAttribute('data-citation') })));
  const file = new URL(page.url()).pathname.slice(base.length);
  for (const { href, citation } of links) {
    const url = new URL(href);
    if (url.origin !== local) {
      checkExternal(file, url, citation ?? undefined);
      external.add(href);
      continue;
    }
    // The 404's skip link targets the error document at the requested URL.
    const errorFragment = url.hash && url.pathname === missingPath && page.url() === local + missingPath;
    assert(errorFragment || destinations.has(url.pathname), `Unknown route: ${href}`);
    if (url.hash) {
      const found = await page.evaluate(async href => {
        const target = new URL(href);
        let destination = document;
        if (target.pathname !== location.pathname || target.search !== location.search) {
          const response = await fetch(target);
          if (!response.ok) throw new Error(`HTTP ${response.status}: ${href}`);
          destination = new DOMParser().parseFromString(await response.text(), 'text/html');
        }
        return !!destination.getElementById(decodeURIComponent(target.hash.slice(1)));
      }, href);
      assert(found, `Missing fragment: ${href}`);
    }
  }
}

/** @param {import('playwright').Page} page */
async function checkFragmentControls(page) {
  // Exercise the actual link collector with two different documents, without
  // introducing a deliberately broken link into the published page.
  const sequence = `${local}${base}start/sequence/`;
  await page.goto(`${local}${base}start/install/`);
  assert.equal(await page.locator('#exercise-both-decisions').count(), 0);
  assert.equal(await page.locator('#check-the-revision').count(), 1);
  await page.evaluate(href => {
    const link = document.createElement('a');
    link.id = 'fragment-control';
    link.href = href;
    document.body.append(link);
  }, `${sequence}#exercise-both-decisions`);
  await checkLinks(page);
  const missing = `${sequence}#check-the-revision`;
  await page.locator('#fragment-control').evaluate((link, href) => link.setAttribute('href', href), missing);
  await assert.rejects(checkLinks(page), { message: `Missing fragment: ${missing}` });
  console.log('Cross-page fragments: destination-only accepted, source-only rejected');
}

/** @param {import('playwright').Browser} browser */
async function sweep(browser) {
  for (const width of [320, 390, 768, 1024, 1440]) {
    const context = await browser.newContext({ viewport: { width, height: 900 } });
    const page = await context.newPage();
    page.on('pageerror', error => problems.push(error.message));
    page.on('response', r => {
      if (r.status() === 404 && r.url() === local + missingPath && r.request().isNavigationRequest()) return;
      if (r.status() >= 400) problems.push(`${r.status()} ${r.url()}`);
    });
    await page.goto(local + base);
    for (const theme of ['light', 'dark']) {
      await page.locator('starlight-theme-select select:visible').first().selectOption(theme);
      for (const path of [missingPath, ...routes, ...chapters]) {
        const missing = path === missingPath;
        const response = await page.goto(local + path);
        assert.equal(response?.status(), missing ? 404 : 200, path);
        assert.equal(await page.locator('html').getAttribute('data-theme'), theme);
        const canonical = missing ? `${base}404.html` : path;
        assert.equal(await page.locator('link[rel=canonical]').getAttribute('href'), origin + canonical);
        assert.equal(await page.locator('h1').count(), 1);
        if (missing) {
          assert.equal(await page.locator('h1').innerText(), 'Page not found');
          const chapter = page.getByRole('link', { name: 'engineering book' });
          assert.equal(await chapter.getAttribute('href'), `${book}architecture.html`);
        }
        assert((await page.locator('body').textContent())?.includes(revision));
        const overflow = await page.evaluate(async () => {
          await document.fonts.ready;
          return document.documentElement.scrollWidth > innerWidth;
        });
        if (overflow) problems.push(`${width} ${path} overflows`);
        const cut = await page.locator('.site-title span').last().evaluate(e => e.scrollWidth > e.clientWidth);
        if (cut) problems.push(`${width} ${path} cuts the site title`);
        if (width === 320 || width === 1440) {
          if (missing || theme === 'light') await checkLinks(page);
          const { violations } = await new AxeBuilder({ page })
            .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
          for (const v of violations) {
            problems.push(`${width} ${theme} ${path} ${v.id}: ${v.nodes[0]?.failureSummary} ${v.nodes[0]?.target}`);
          }
        }
        if (screenshots && [320, 390, 1440].includes(width)) {
          const name = canonical.slice(base.length).replaceAll('/', '-') || 'home-';
          await page.screenshot({ path: `${screenshots}/${name}${width}-${theme}.png`, fullPage: !chapters.includes(path) });
        }
      }
      console.log(`${width} ${theme}: ${routes.length + chapters.length} routes + nested 404`);
    }
    if (width === 320) {
      await page.locator('.sl-menu-button').click();
      await page.locator('#starlight__sidebar').getByText('Test an economizer', { exact: true }).click();
      assert.equal(new URL(page.url()).pathname, `${base}start/sequence/`);
    }
    await context.close();
  }
}

/** @param {import('playwright').Browser} browser */
async function journeys(browser) {
  const page = await browser.newPage();
  await page.goto(local + base);
  await page.keyboard.press('Tab');
  assert.equal(await page.locator(':focus').getAttribute('href'), '#_top');
  await page.keyboard.press('Enter');
  await page.getByText('Start from source').focus();
  await page.keyboard.press('Enter');
  await page.waitForURL(`${local}${base}start/install/`);
  await page.locator('button[data-open-modal]').press('Enter');
  await page.locator('dialog input').fill('hysteresis');
  await page.locator(`dialog a[href*="/start/sequence/"]`).first().press('Enter');
  await page.waitForURL(/\/start\/sequence\//);
  await page.reload();
  assert(await page.getByRole('heading', { level: 1 }).isVisible());
  const missing = await page.goto(local + missingPath);
  assert.equal(missing?.status(), 404);
  await page.getByText('Return to the guide').click();
  await page.waitForURL(local + base);
  await checkFragmentControls(page);
  await page.goto(`${local}${base}?search=historical+replay+design`);
  await page.locator('dialog a[href*="/archive/"]').first().press('Enter');
  await page.waitForURL(/\/archive\//);
  await page.getByRole('link', { name: 'Historical replay API', exact: true }).press('Enter');
  await page.waitForURL(local + book + 'design/replay.html');
  await page.reload();
  assert(await page.locator('.history').isVisible());
  for (const [query, expected] of [['test an economizer', 'start/sequence/'], ['architecture', 'docs/architecture.html']]) {
    await page.goto(local + base);
    await page.locator('button[data-open-modal]').press('Enter');
    await page.locator('dialog input').fill(query);
    const first = page.locator('dialog .pagefind-ui__result-link').first();
    const href = await first.getAttribute('href');
    assert.equal(new URL(href ?? '', local).pathname, base + expected, query);
    assert.equal(await page.locator('dialog a[href*="/docs/design/"]').count(), 0);
    await first.press('Enter');
    await page.waitForURL(url => url.pathname === base + expected);
  }
  console.log('Legacy search, archive journey, task and architecture ranking passed');
  const plain = await browser.newPage({ javaScriptEnabled: false, viewport: { width: 360, height: 800 } });
  await plain.goto(local + base);
  await plain.getByText('Start from source').click();
  await plain.locator('main').getByText('test an economizer', { exact: true }).first().click();
  assert((await plain.locator('main').innerText()).includes('cool_outside_air'));
  await plain.getByRole('link', { name: 'Engineering contents', exact: true }).click();
  await plain.locator('main').getByRole('link', { name: 'Embed the engine' }).press('Enter');
  await plain.waitForURL(local + base + 'quickstart.html');
  await plain.locator('blockquote a').press('Enter');
  await plain.waitForURL(local + book + 'host-responsibilities.html');
  await plain.locator('.chapter-links').getByText('Print all').press('Enter');
  await plain.waitForURL(local + base + 'print.html');
  await plain.locator('.oce-actions a').first().press('Enter');
  await plain.waitForURL(local + base + 'quickstart.html');
  await plain.locator('.guide-end').getByText('Engineering contents').press('Enter');
  await plain.waitForURL(local + base + 'toc.html');
  await plain.locator('main ol').getByText('Architecture', { exact: true }).click();
  assert.equal(new URL(plain.url()).pathname, book + 'architecture.html');
  await plain.goto(local + book + 'architecture.html#the-crate-map');
  await plain.reload();
  assert(await plain.locator('#the-crate-map:target').isVisible());
  const table = plain.locator('.reference table').first();
  await table.scrollIntoViewIfNeeded();
  await table.press('ArrowRight', { delay: 250 });
  assert(await table.evaluate(node => node.scrollLeft > 0));
  await plain.locator('.guide-end').getByText('Guide home').click();
  assert.equal(plain.url(), local + base);
  for (const [file, id] of [
    ['index.html', 'choose-path'], ['quickstart.html', 'embed-the-engine'],
    ['404.html', 'document-not-found-404'], ['print.html', 'historical-replay-api'],
  ]) {
    const url = `${local}${base}${file}#${id}`;
    assert.equal((await plain.goto(url))?.status(), 200, url);
    assert(await plain.locator(`#${id}:target`).isVisible(), url);
  }
  console.log('Mobile menu, keyboard, Pagefind, reload, 404 and no-script journey passed');
}

/** @param {import('playwright').Browser} browser */
async function printIdentity(browser) {
  const page = await browser.newPage();
  for (const path of [`${base}print.html`, `${book}architecture.html`]) {
    await page.goto(local + path);
    const notice = page.locator('main .print-identity');
    assert(await notice.isHidden(), path);
    await page.emulateMedia({ media: 'print' });
    assert(await notice.isVisible(), path);
    assert.equal(await notice.innerText(), `${release} · ${revision}`);
    assert(await page.locator('main h1').isVisible());
    if (screenshots) await page.screenshot({ path: `${screenshots}/${path.split('/').at(-1)}-print.png` });
    await page.emulateMedia({ media: 'screen' });
  }
  await page.close();
  console.log('Print identity visible on the combined reference and individual chapter');
}

try {
  const browser = await chromium.launch();
  try {
    await themeChecks(browser, local, screenshots);
    await apiJourney(browser, local, screenshots);
    await printIdentity(browser);
    await journeys(browser);
    await sweep(browser);
    if (process.env.CHECK_EXTERNAL) {
      for (const href of external) {
        const response = await fetch(href, { signal: AbortSignal.timeout(20000) });
        console.log(response.status, href);
        if (!response.ok) problems.push(`${response.status} ${href}`);
        await response.body?.cancel();
      }
    }
  } finally {
    await browser.close();
    for (const problem of new Set(problems)) console.error(problem);
  }
  assert.equal(problems.length, 0);
} finally {
  await server.stop();
}
