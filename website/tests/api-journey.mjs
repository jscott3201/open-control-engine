import assert from 'node:assert/strict';
import { AxeBuilder } from '@axe-core/playwright';
import { base, revision } from '../src/guide.mjs';

/** @param {import('playwright').Locator} target */
async function visibleFocus(target) {
  const state = await target.evaluate(node => {
    const style = getComputedStyle(node);
    // Inline links can wrap, and the source region is taller than the viewport.
    const exposed = Array.from(node.getClientRects()).some(rect => {
      const x = (Math.max(0, rect.left) + Math.min(innerWidth, rect.right)) / 2;
      const y = (Math.max(0, rect.top) + Math.min(innerHeight, rect.bottom)) / 2;
      return node.contains(document.elementFromPoint(x, y));
    });
    return {
      active: document.activeElement === node,
      keyboard: node.matches(':focus-visible'),
      exposed,
      outline: style.outline,
      ring: !['none', 'hidden'].includes(style.outlineStyle) && parseFloat(style.outlineWidth) >= 1
        && style.outlineColor !== 'rgba(0, 0, 0, 0)' && style.outlineColor !== style.backgroundColor,
    };
  });
  assert(state.active && state.keyboard && state.exposed && state.ring, `${target}: ${JSON.stringify(state)}`);
}

/** @param {import('playwright').Page} page @param {import('playwright').Locator} target @param {number} limit */
async function tabTo(page, target, limit) {
  for (let step = 0; step < limit; step++) {
    await page.keyboard.press('Tab');
    if (await target.evaluate(node => document.activeElement === node)) return visibleFocus(target);
  }
  assert.fail(`${target} unreachable in ${limit} tabs from ${page.url()}`);
}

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
      // Hold the lazy UI chunk until the very first Enter has opened the
      // empty dialog. The normal ready-first order runs in the other theme.
      const early = colorScheme === 'light';
      const ui = Promise.withResolvers();
      if (early) {
        await page.route(/\/ui-core\.[^/]+\.js$/, async route => {
          await ui.promise;
          await route.continue();
        }, { times: 1 });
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
      const keys = page.keyboard;
      const painted = () => page.evaluate(() => new Promise(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(resolve))));
      const skip = async () => {
        await tabTo(page, page.locator('a.skip-main-content, a.sl-skip-link'), 1);
        // Rustdoc handles hashchange by dismissing search. Finish the
        // skip navigation before opening the next control.
        await keys.press('Enter');
        await painted();
      };
      const openSearch = async (/** @type {string} */ key) => {
        await keys.press(key);
        const input = page.locator('.search-input');
        await input.waitFor();
        // Rustdoc reapplies focus on the next paint. Check the settled
        // control before typing or navigating away with Shift+Tab.
        await painted();
        await visibleFocus(input);
      };
      const returnToGuide = async () => {
        // Rustdoc's native search shortcut avoids reverse-tabbing through
        // every signature and example above a deep link.
        await openSearch('s');
        await keys.press('Shift+Tab');
        await visibleFocus(page.getByRole('link', { name: 'Back to the guide' }));
        await capture('return');
        await keys.press('Enter');
        await page.waitForURL(gateway);
      };
      const search = page.locator('dialog input');
      if (!early) await search.waitFor({ state: 'attached' });
      await tabTo(page, page.locator('button[data-open-modal]'), 4);
      await keys.press('Enter');
      await page.locator('dialog[open]').waitFor();
      if (early) {
        assert.equal(await search.count(), 0, 'Expected activation before Pagefind mounted');
        ui.resolve(undefined);
      }
      await page.locator('dialog input:focus').waitFor({ timeout: 5000 });
      await visibleFocus(search);
      await keys.type('oce-api');
      assert.equal(await search.inputValue(), 'oce-api');
      console.log(`${width} ${colorScheme}: first Enter ${early ? 'before' : 'after'} Pagefind mount accepted keyboard input`);
      const first = page.locator('dialog .pagefind-ui__result-link').first();
      assert.equal(new URL(await first.getAttribute('href') ?? '', local).pathname, base + 'explore/api/');
      await tabTo(page, first, 3);
      await keys.press('Enter');
      await page.waitForURL(url => url.pathname === base + 'explore/api/');
      await skip();
      await tabTo(page, page.getByRole('link', { name: 'oce-api Rust reference' }), 1);
      await keys.press('Enter');
      await page.waitForURL(api + 'index.html');
      await capture('entry');
      const { violations } = await new AxeBuilder({ page }).include('.guide-return').analyze();
      assert.deepEqual(violations.flatMap(v => v.nodes.map(n => n.failureSummary)), []);
      await skip();
      await tabTo(page, page.locator('#search-button a'), 4);
      await openSearch('Enter');
      await keys.type('prepare_frame');
      const result = page.locator('a.result-method[href$="struct.Engine.html#method.prepare_frame"]');
      await result.waitFor();
      await keys.press('ArrowDown');
      await visibleFocus(result);
      await capture('search');
      await keys.press('Enter');
      await page.waitForURL(symbol);
      const method = page.locator('section[id="method.prepare_frame"]:target');
      assert.match(await method.locator('h4').innerText(), /pub fn prepare_frame\([\s\S]*PreparedInputFrame/);
      await tabTo(page, method.locator('a.src'), 2);
      await capture('method');
      await returnToGuide();
      await skip();
      await tabTo(page, page.getByRole('link', { name: 'Engine::prepare_frame' }), 20);
      await keys.press('Enter');
      await page.waitForURL(symbol);
      await method.waitFor();
      await tabTo(page, method.locator('a.src'), 2);
      await keys.press('Enter');
      await page.waitForURL(/\/api\/src\/oce_api\/frame\.rs\.html#\d+-\d+$/);
      await page.locator('.line-highlighted').first().waitFor();
      await capture('source');
      const source = page.getByRole('region', { name: 'Rust source' });
      await skip();
      await tabTo(page, source, 12);
      await capture('pane');
      if (width === 320) {
        await keys.press('ArrowRight', { delay: 250 });
        assert(await source.evaluate(node => node.scrollLeft > 0));
      }
      await page.goto(api + 'constant.MAX_FRAME_TIME_MAGNITUDE.html');
      await skip();
      await tabTo(page, page.locator('a[href*="enum.FrameRefusal.html#variant.TimeOutOfRange"]').first(), 12);
      await keys.press('Enter');
      await page.waitForURL(guide + 'api/oce_graph/frame/enum.FrameRefusal.html#variant.TimeOutOfRange');
      assert((await page.locator('.guide-return').innerText()).includes('Supporting reference'));
      await page.goto(symbol);
      await method.waitFor();
      await page.reload();
      await method.waitFor();
      await returnToGuide();
      assert.deepEqual(errors, []);
      await context.close();
      console.log(`${width} ${colorScheme}: sequential keyboard and visible focus passed: guide → rustdoc search → Engine::prepare_frame → guide, source link, pane and supporting type`);
    }
  }
}
