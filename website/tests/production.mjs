import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { preview } from 'astro';
import { chromium } from 'playwright';
import { AxeBuilder } from '@axe-core/playwright';
import { base, book, origin, sidebar, source, repository, tag } from '../src/guide.mjs';

const routes = [base, ...sidebar.flatMap(group => group.items.map(item => `${base}${item.slug}/`))];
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
    nodes.map(node => /** @type {HTMLAnchorElement} */ (node).href));
  for (const href of links) {
    const url = new URL(href);
    if (url.origin !== local) {
      assert.equal(url.protocol, 'https:', href);
      if (href.startsWith(`${repository}/blob/`)) assert(href.startsWith(source), href);
      external.add(href);
      continue;
    }
    // The 404's skip link targets the error document at the requested URL.
    const errorFragment = url.hash && url.pathname === missingPath && page.url() === local + missingPath;
    assert(errorFragment || routes.includes(url.pathname), `Unknown route: ${href}`);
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
  assert.equal(await page.locator('#get-the-release').count(), 1);
  await page.evaluate(href => {
    const link = document.createElement('a');
    link.id = 'fragment-control';
    link.href = href;
    document.body.append(link);
  }, `${sequence}#exercise-both-decisions`);
  await checkLinks(page);
  const missing = `${sequence}#get-the-release`;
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
      for (const path of [missingPath, ...routes]) {
        const missing = path === missingPath;
        const response = await page.goto(local + path);
        assert.equal(response?.status(), missing ? 404 : 200, path);
        assert.equal(await page.locator('html').getAttribute('data-theme'), theme);
        const canonical = missing ? `${base}404/` : path;
        assert.equal(await page.locator('link[rel=canonical]').getAttribute('href'), origin + canonical);
        assert.equal(await page.locator('h1').count(), 1);
        if (missing) {
          assert.equal(await page.locator('h1').innerText(), 'Page not found');
          const chapter = page.getByRole('link', { name: 'engineering book' });
          assert.equal(await chapter.getAttribute('href'), `${book}architecture.html`);
        }
        assert((await page.locator('body').textContent())?.includes(tag));
        const overflow = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
        if (overflow) problems.push(`${width} ${path} overflows`);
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
          await page.screenshot({ path: `${screenshots}/${name}${width}-${theme}.png`, fullPage: true });
        }
      }
      console.log(`${width} ${theme}: ${routes.length} routes + nested 404`);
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
  const plain = await browser.newPage({ javaScriptEnabled: false, viewport: { width: 360, height: 800 } });
  await plain.goto(local + base);
  await plain.getByText('Start from source').click();
  await plain.locator('main').getByText('test an economizer', { exact: true }).first().click();
  assert((await plain.locator('main').innerText()).includes('cool_outside_air'));
  console.log('Mobile menu, keyboard, Pagefind, reload, 404 and no-script journey passed');
}

try {
  const browser = await chromium.launch();
  try {
    await sweep(browser);
    await journeys(browser);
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
