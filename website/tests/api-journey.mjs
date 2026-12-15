import assert from 'node:assert/strict';
import { AxeBuilder } from '@axe-core/playwright';
import { base, revision } from '../src/guide.mjs';

/** @param {import('playwright').Browser} browser @param {string} local @param {string|undefined} screens */
export async function apiJourney(browser, local, screens) {
  const guide = local + base;
  const gateway = guide + 'explore/api/';
  const api = guide + 'api/oce_api/';
  const symbol = api + 'struct.Engine.html#method.prepare_frame';
  for (const width of [320, 1440]) {
    for (const colorScheme of /** @type {const} */ (['light', 'dark'])) {
      const context = await browser.newContext({ viewport: { width, height: 900 }, colorScheme });
      const page = await context.newPage();
      /** @type {string[]} */
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      page.on('response', r => {
        if (r.status() >= 400 || !r.url().startsWith(guide)) errors.push(`${r.status()} ${r.url()}`);
      });
      /** @param {string} name */
      async function capture(name) {
        assert.equal(await page.locator('html').getAttribute('data-theme'), colorScheme);
        assert.equal(await page.locator('.guide-return').getAttribute('data-revision'), revision);
        assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), name);
        if (screens) await page.screenshot({ path: `${screens}/api-${name}-${width}-${colorScheme}.png` });
      }
      await page.goto(guide);
      // Inspect the complete Pagefind result set, not just the first UI page.
      const paths = await page.evaluate(async url => {
        const index = await import(url);
        const { results } = await index.search('oce-api');
        return Promise.all(results.map(async (/** @type {{data:()=>Promise<{url:string}>}} */ result) =>
          new URL((await result.data()).url, location.href).pathname));
      }, guide + 'pagefind/pagefind.js');
      assert(paths.includes(base + 'explore/api/'));
      assert(!paths.some(path => path.startsWith(base + 'api/')));
      await page.locator('button[data-open-modal]').press('Enter');
      await page.locator('dialog input').fill('oce-api');
      const first = page.locator('dialog .pagefind-ui__result-link').first();
      assert.equal(new URL(await first.getAttribute('href') ?? '', local).pathname, base + 'explore/api/');
      await first.press('Enter');
      await page.waitForURL(url => url.pathname === base + 'explore/api/');
      await page.getByRole('link', { name: 'oce-api Rust reference' }).press('Enter');
      await page.waitForURL(api + 'index.html');
      await capture('entry');
      const { violations } = await new AxeBuilder({ page }).include('.guide-return').analyze();
      assert.deepEqual(violations.flatMap(v => v.nodes.map(n => n.failureSummary)), []);
      await page.locator('#search-button a').press('Enter');
      await page.locator('.search-input').fill('prepare_frame');
      const result = page.locator('a.result-method[href$="struct.Engine.html#method.prepare_frame"]');
      await result.waitFor();
      await capture('search');
      await result.press('Enter');
      await page.waitForURL(symbol);
      const method = page.locator('section[id="method.prepare_frame"]:target');
      assert.match(await method.locator('h4').innerText(), /pub fn prepare_frame\([\s\S]*PreparedInputFrame/);
      await page.reload();
      await method.waitFor();
      await capture('method');
      const back = page.getByRole('link', { name: 'Back to the guide' });
      await back.press('Enter');
      await page.waitForURL(gateway);
      await page.getByRole('link', { name: 'Engine::prepare_frame' }).press('Enter');
      await page.waitForURL(symbol);
      await method.locator('a.src').press('Enter');
      await page.waitForURL(/\/api\/src\/oce_api\/frame\.rs\.html#\d+-\d+$/);
      await page.locator('.line-highlighted').first().waitFor();
      await capture('source');
      if (width === 320) {
        const source = page.getByRole('region', { name: 'Rust source' });
        await source.press('ArrowRight', { delay: 250 });
        assert(await source.evaluate(node => node.scrollLeft > 0));
      }
      await page.goto(api + 'constant.MAX_FRAME_TIME_MAGNITUDE.html');
      await page.locator('a[href*="enum.FrameRefusal.html#variant.TimeOutOfRange"]').first().press('Enter');
      await page.waitForURL(guide + 'api/oce_graph/frame/enum.FrameRefusal.html#variant.TimeOutOfRange');
      assert((await page.locator('.guide-return').innerText()).includes('Supporting reference'));
      await page.goto(symbol);
      await method.waitFor();
      await back.press('Enter');
      await page.waitForURL(gateway);
      assert.deepEqual(errors, []);
      await context.close();
      console.log(`${width} ${colorScheme}: guide → rustdoc search → Engine::prepare_frame → guide, source and supporting type passed`);
    }
  }
}
