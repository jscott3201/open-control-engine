// Measure the look of the built pages in the browser: colours, focus, paper, signs and fonts.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { fontLicence } from '../assemble.mjs';
import { base, book, promotion } from '../src/guide.mjs';

const looks = /** @type {const} */ ([
  { name: 'light', colorScheme: 'light', contrast: 'no-preference', floor: 4.5 },
  { name: 'dark', colorScheme: 'dark', contrast: 'no-preference', floor: 4.5 },
  { name: 'high contrast', colorScheme: 'light', contrast: 'more', floor: 7 },
]);
// The start page, commands, a chapter with tables, a historical note, the Quickstart, an error.
const pages = [base, `${base}start/install/`, `${book}architecture.html`, `${book}design/replay.html`,
  `${base}quickstart.html`, `${base}404.html`];
const kinds = ['link', 'body text', 'muted text', 'selected page', 'note', 'code', 'button', 'banner', 'figure', 'search'];

// Signs that no font of ours has. The reader's system draws them.
/** @type {Record<string, [signs: string, reason: string][]>} */
const fallback = {
  'IBM Plex Sans': [
    ['⁻ᵢₒ', 'not in Plex'],
  ],
  'IBM Plex Mono': [
    ['∧∨⊕⊖', 'not in Plex'],
    ['ſİ', 'look-alike letters that a chapter quotes, in the Latin2 part, which we do not serve'],
    ['Ѕ', 'a look-alike letter too, in the Cyrillic part, which we do not serve'],
    ['ｄｕＳＵ１：', 'full-width look-alikes, not in Plex'],
  ],
};

/** @typedef {{kind: string, ratio: number, ink: string, ground: string, sample: string}} Reading */

/**
 * Runs in the page. Reads the contrast of every visible text below `scope`, or with `ring` that of
 * the focused control's outline, as painted: a canvas composes the colours with their transparency.
 * Paper has no grounds, because browsers do not print them.
 * @param {{scope?: string, paper?: boolean, ring?: boolean}} options
 * @returns {Reading[]}
 */
function read({ scope = 'body', paper = false, ring = false }) {
  const canvas = document.createElement('canvas');
  const context = /** @type {CanvasRenderingContext2D} */ (canvas.getContext('2d', { willReadFrequently: true }));
  /** @param {[color: string, alpha: number][]} layers */
  const paint = layers => {
    for (const [color, alpha] of [/** @type {const} */ (['white', 1]), ...layers]) {
      context.globalAlpha = alpha;
      context.fillStyle = color;
      context.fillRect(0, 0, 1, 1);
    }
    return [...context.getImageData(0, 0, 1, 1).data].slice(0, 3);
  };
  /** @param {number[]} rgb */
  const luminance = rgb => {
    const [r, g, b] = rgb.map(v => v / 255).map(v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4);
    return .2126 * r + .7152 * g + .0722 * b;
  };
  /** @param {number[]} rgb */
  const hex = rgb => `#${rgb.map(v => v.toString(16).padStart(2, '0')).join('')}`;
  /** @type {Map<string, Reading>} */
  const readings = new Map();
  /** @param {string} kind @param {string} sample @param {string} color @param {Element} surface */
  const add = (kind, sample, color, surface) => {
    /** @type {CSSStyleDeclaration[]} */
    const up = [];
    for (let e = /** @type {Element|null} */ (surface); e; e = e.parentElement) up.unshift(getComputedStyle(e));
    const alpha = up.reduce((product, style) => product * Number(style.opacity), 1);
    const colors = paper ? [] : up.map(style => style.backgroundColor);
    const key = JSON.stringify([kind, color, alpha, colors]);
    if (readings.has(key)) return;
    /** @type {[string, number][]} */
    const grounds = colors.map(c => [c, 1]);
    const [ground, ink] = [paint(grounds), paint([...grounds, [color, alpha]])];
    const [dark, light] = [luminance(ground), luminance(ink)].sort((a, b) => a - b);
    readings.set(key, { kind, ratio: (light + .05) / (dark + .05), ink: hex(ink), ground: hex(ground), sample });
  };
  if (ring) {
    const e = /** @type {Element} */ (document.activeElement);
    add('focus ring', e.outerHTML.slice(0, 80), getComputedStyle(e).outlineColor, e.parentElement ?? e);
    return [...readings.values()];
  }
  // Text for screen readers, and the skip link until it has focus.
  /** @param {Element} e */
  const unseen = e => {
    for (let up = /** @type {Element|null} */ (e); up; up = up.parentElement) {
      if (/^rect\(0/.test(getComputedStyle(up).getPropertyValue('clip'))) return true;
    }
    return false;
  };
  const muted = document.createElement('i');
  muted.style.color = 'var(--sl-color-gray-3)';
  document.body.append(muted);
  const quiet = getComputedStyle(muted).color;
  muted.remove();
  for (const root of document.querySelectorAll(scope)) {
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const e = node.parentElement;
      const sample = node.textContent?.trim().slice(0, 40);
      if (!e || !sample || !e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
      const range = document.createRange();
      range.selectNodeContents(node);
      if (!range.getClientRects().length || unseen(e)) continue;
      const style = getComputedStyle(e);
      const color = e instanceof SVGElement ? style.fill : style.color;
      const kind = e.closest('dialog') ? 'search'
        : e.closest('.sidebar [aria-current=page]') ? 'selected page'
        : e.closest('.starlight-aside, .history') ? 'note'
        : e.closest('.sl-banner') ? 'banner'
        : e.closest('figure svg') ? 'figure'
        : e.closest('button, select, .start') ? 'button'
        : e.closest('pre, code') ? 'code'
        : color === quiet ? 'muted text'
        : e.closest('a') ? 'link' : 'body text';
      add(kind, sample, color, e);
    }
  }
  return [...readings.values()];
}

/** @param {Reading[]} readings @param {number} floor */
const below = (readings, floor) => readings.filter(r => r.ratio < floor)
  .map(r => `${r.kind} ${r.ratio.toFixed(2)}: ${r.ink} on ${r.ground} "${r.sample}"`);

// Our pages show neither Starlight's four notes nor its banner. Add both in Starlight's markup.
/** @param {import('playwright').Page} page */
async function addSamples(page) {
  await page.evaluate(() => {
    /** @param {CSSRuleList} rules @returns {string|undefined} */
    const scoped = rules => {
      for (const rule of rules) {
        const found = rule instanceof CSSStyleRule ? rule.selectorText.match(/^\.sl-banner\[([\w-]+)\]$/)?.[1]
          : 'cssRules' in rule ? scoped(/** @type {CSSGroupingRule} */ (rule).cssRules) : undefined;
        if (found) return found;
      }
    };
    const attribute = [...document.styleSheets].map(sheet => scoped(sheet.cssRules)).find(Boolean);
    if (!attribute) throw new Error('No Starlight banner styles');
    const notes = ['note', 'tip', 'caution', 'danger'].map(name => `
      <aside class="starlight-aside starlight-aside--${name}">
        <p class="starlight-aside__title">Sample ${name}</p>
        <div class="starlight-aside__content"><p>Text, <a href="#_top">a link</a> and <code>code</code>.</p></div>
      </aside>`);
    document.querySelector('.sl-markdown-content')?.insertAdjacentHTML('beforeend', notes.join(''));
    document.querySelector('main')?.insertAdjacentHTML('afterbegin',
      `<div class="sl-banner" ${attribute}>Banner <a href="#_top">link</a></div>`);
  });
}

/** @param {import('playwright').Page} page @param {string} path */
async function focusRings(page, path) {
  const rings = [];
  for (let stop = 0; stop < 45; stop++) {
    await page.keyboard.press('Tab');
    const control = await page.evaluate(() => {
      const e = document.activeElement;
      if (!e || e === document.body) return null;
      const { outlineStyle, outlineWidth } = getComputedStyle(e);
      return { outlineStyle, outlineWidth, html: e.outerHTML.slice(0, 80) };
    });
    if (!control) break;
    assert(control.outlineStyle === 'solid' && parseFloat(control.outlineWidth) >= 2, `${path}: ${JSON.stringify(control)}`);
    rings.push(...await page.evaluate(read, { ring: true }));
  }
  assert(rings.length > 5, `${path}: only ${rings.length} controls`);
  return rings;
}

// Below 72rem "On this page" is a bar across the window. Its controls reach the window's edge, so
// their ring has to stay inside it.
/** @param {import('playwright').Page} page @param {string} local */
async function barRings(page, local) {
  const { width, height } = page.viewportSize() ?? assert.fail();
  await page.setViewportSize({ width: 390, height: 900 });
  await page.goto(`${local}${base}start/install/`);
  /** @type {Reading[]} */
  const rings = [];
  const bar = page.locator('mobile-starlight-toc summary');
  // Stop one control before the bar, so that the loop reaches it by keyboard.
  await bar.focus();
  await page.keyboard.press('Shift+Tab');
  for (const [key, control] of /** @type {const} */ ([
    ['Tab', bar], ['Enter', bar], ['Tab', page.locator('mobile-starlight-toc a').first()],
  ])) {
    await page.keyboard.press(key);
    const ring = await control.evaluate(e => {
      const { left, top, right, bottom } = e.getBoundingClientRect();
      const { outlineStyle, outlineWidth, outlineOffset } = getComputedStyle(e);
      const reach = parseFloat(outlineWidth) + parseFloat(outlineOffset);
      return { active: e === document.activeElement, outlineStyle, outlineWidth, outlineOffset,
        inside: left - reach >= 0 && top - reach >= 0 && right + reach <= innerWidth && bottom + reach <= innerHeight };
    });
    assert(ring.active && ring.inside && ring.outlineStyle === 'solid' && parseFloat(ring.outlineWidth) >= 2,
      `"On this page", after ${key}: ${JSON.stringify(ring)}`);
    rings.push(...await page.evaluate(read, { ring: true }));
  }
  await page.setViewportSize({ width, height });
  return rings;
}

/** @param {import('playwright').Page} page @param {(typeof looks)[number]} look @param {string} local */
async function contrast(page, look, local) {
  /** @type {Reading[]} */
  const readings = [];
  for (const path of pages) {
    await page.goto(local + path);
    assert.equal(await page.locator('html').getAttribute('data-theme'), look.colorScheme);
    if (path === `${base}start/install/`) await addSamples(page);
    readings.push(...await page.evaluate(read, {}));
    if (path === base) {
      await page.locator('.paths a').first().hover();
      readings.push(...await page.evaluate(read, { scope: '.paths a:hover' }));
    }
    if (path === base || path === `${base}start/install/`) readings.push(...await focusRings(page, path));
  }
  readings.push(...await barRings(page, local));
  await page.goto(`${local}${base}?search=hysteresis`);
  await page.locator('dialog .pagefind-ui__result-link').first().focus();
  readings.push(...await page.evaluate(read, { scope: 'dialog' }));
  return readings;
}

/** @param {import('playwright').Browser} browser @param {string} local @param {string|undefined} screens @param {string[]} problems */
async function contrastTable(browser, local, screens, problems) {
  for (const look of looks) {
    const { name, floor, ...media } = look;
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, ...media });
    const page = await context.newPage();
    const readings = await contrast(page, look, local);
    problems.push(...below(readings.filter(r => r.kind !== 'focus ring'), floor).map(p => `${name}: ${p}`));
    problems.push(...below(readings.filter(r => r.kind === 'focus ring'), 3).map(p => `${name}: ${p}`));
    for (const kind of [...kinds, 'focus ring']) {
      const found = readings.filter(r => r.kind === kind).sort((a, b) => a.ratio - b.ratio);
      assert(found.length, `${name}: no ${kind} on the pages`);
      const { ratio, ink, ground, sample } = found[0];
      console.log(`Contrast · ${name} · ${kind} · ${ratio.toFixed(2)} · ${ink} on ${ground} · ${found.length} pairs · ${sample.slice(0, 40)}`);
    }
    if (screens) {
      for (const width of [390, 1280]) {
        await page.setViewportSize({ width, height: 900 });
        for (const path of [...pages, `${base}reference/`, `${base}api/oce_api/index.html`]) {
          await page.goto(local + path);
          const file = path.slice(base.length).replace(/\/$|(?:\/index)?\.html$/, '').replaceAll('/', '-') || 'home';
          await page.screenshot({ path: `${screens}/look-${file}-${width}-${name.replace(' ', '-')}.png` });
        }
      }
    }
    await context.close();
  }
}

// The master left links and the selected page of its light theme at their dark values. The
// measurement has to see both, or it would not have found them.
/** @param {import('playwright').Browser} browser @param {string} local */
async function contrastControls(browser, local) {
  const page = await browser.newPage({ colorScheme: 'light' });
  await page.goto(`${local}${base}start/install/`);
  assert.deepEqual(below(await page.evaluate(read, {}), 4.5), []);
  for (const [accent, expected] of [['#6ea6ec', 'link 2.52'], ['#1d5aa6', 'selected page 2.73']]) {
    await page.addStyleTag({ content: `:root[data-theme='light'] {
      --sl-color-text-accent: ${accent}; --sl-color-text-invert: #081320; }` });
    const found = below(await page.evaluate(read, {}), 4.5);
    assert(found.some(p => p.startsWith(expected)), `Expected "${expected}" in ${JSON.stringify(found)}`);
  }
  await page.close();
  console.log('Contrast controls: dark link colour (2.52) and dark text on the selected page (2.73) rejected');
}

/** @param {import('playwright').Browser} browser @param {string} local @param {string|undefined} screens @param {string[]} problems */
async function paper(browser, local, screens, problems) {
  const page = await browser.newPage({ colorScheme: 'dark' });
  let lowest = Infinity;
  for (const path of pages) {
    await page.goto(local + path);
    assert.equal(await page.locator('html').getAttribute('data-theme'), 'dark');
    await page.emulateMedia({ media: 'print' });
    const readings = await page.evaluate(read, { paper: true });
    assert(readings.length, path);
    lowest = Math.min(lowest, ...readings.map(r => r.ratio));
    problems.push(...below(readings, 4.5).map(p => `paper, from dark: ${path} ${p}`));
    assert.equal(await page.evaluate(() => getComputedStyle(document.body).backgroundColor), 'rgb(255, 255, 255)', path);
    if (screens) {
      const file = path.slice(base.length).replace(/\/$|\.html$/, '').replaceAll('/', '-') || 'home';
      await page.pdf({ path: `${screens}/paper-${file}-from-dark.pdf`, format: 'A4' });
    }
    await page.emulateMedia({ media: 'screen' });
  }
  await page.close();
  console.log(`Paper, from the dark theme: every text at least ${lowest.toFixed(2)} on white`);
}

// A reader can force a dark palette and still choose the light theme here. The start page figure has
// to follow the palette, or it is black on black.
/** @param {import('playwright').Browser} browser @param {string} local */
async function forcedColours(browser, local) {
  const page = await browser.newPage({ colorScheme: 'dark', forcedColors: 'active' });
  await page.addInitScript(() => localStorage.setItem('starlight-theme', 'light'));
  await page.goto(local + base);
  assert.equal(await page.locator('html').getAttribute('data-theme'), 'light');
  const { ink, ground, drawn } = await page.evaluate(() => {
    const colour = (/** @type {string} */ css) => [...document.querySelectorAll(css)].map(e => getComputedStyle(e));
    const { color, backgroundColor } = getComputedStyle(document.body);
    return { ink: color, ground: backgroundColor, drawn: [
      ...colour('.welcome :is(.wire, .symbol)').map(style => style.stroke),
      ...colour('.welcome svg :is(circle, text):not(.wire *)').map(style => style.fill),
    ] };
  });
  assert.notEqual(ink, ground);
  assert(drawn.length > 10 && drawn.every(colour => colour === ink), `Forced colours: ${ink} on ${ground}, figure ${drawn}`);
  await page.close();
  console.log(`Forced dark palette with the light theme: the start page figure is ${ink} on ${ground}`);
}

/** @param {string} path */
const sha = path => createHash('sha256').update(readFileSync(path)).digest('hex');

function fontFiles() {
  const source = 'src/theme/fonts';
  const sums = readFileSync(`${source}/SHA256SUMS`, 'utf8').trim().split('\n').map(line => line.split('  '));
  assert.deepEqual(sums.map(([, name]) => name).sort(), readdirSync(source).filter(name => name !== 'SHA256SUMS').sort());
  const served = readdirSync('dist/_astro');
  const fonts = sums.filter(([, name]) => name.endsWith('.woff2'));
  for (const [sum, name] of sums) assert.equal(sha(`${source}/${name}`), sum, `${name} is not IBM's file`);
  for (const [sum, name] of fonts) {
    const copies = served.filter(file => file.endsWith('.woff2') && file.startsWith(name.replace('woff2', '')));
    assert.equal(copies.length, 1, name);
    assert.equal(sha(`dist/_astro/${copies[0]}`), sum, copies[0]);
  }
  assert.equal(served.filter(file => /\.(?:woff2?|ttf|otf)$/.test(file)).length, fonts.length);
  const licence = readFileSync(`dist/${fontLicence}`);
  assert(licence.equals(readFileSync(`${source}/LICENSE.txt`)));
  assert(licence.toString().includes('with Reserved Font Name "Plex"'));
  console.log(`Fonts: ${fonts.length} IBM Plex files served unaltered, with their licence`);
}

/** @param {string} sign */
const label = sign => `U+${sign.codePointAt(0)?.toString(16).toUpperCase().padStart(4, '0')} ${sign}`;

// The browser says which font drew a sign. Neither our ranges nor a loaded file can: a part loads
// for any sign in its range, also for one that the file lacks.
/** @param {import('playwright').Browser} browser @param {string} local @param {string[]} problems */
async function signs(browser, local, problems) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  page.on('request', request => {
    if (!request.url().startsWith(local + base)) problems.push(`Request leaves the site: ${request.url()}`);
  });
  const files = readdirSync('dist', { recursive: true, encoding: 'utf8' })
    .filter(file => file.endsWith('.html') && !file.startsWith('api/')).sort();
  /** @type {Map<string, {font: string, sign: string, file: string}>} */
  const found = new Map();
  for (const file of files) {
    await page.goto(`${local}${base}${file}`);
    const text = await page.evaluate(() => {
      /** @type {Record<string, Set<string>>} */
      const signs = {};
      const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const e = node.parentElement;
        if (!node.textContent?.trim() || !e?.checkVisibility()) continue;
        const { fontStyle, fontWeight, fontFamily } = getComputedStyle(e);
        const font = `${fontStyle} ${fontWeight} 16px ${fontFamily}`;
        signs[font] ??= new Set();
        for (const sign of node.textContent) if (sign > ' ') signs[font].add(sign);
      }
      return Object.entries(signs).map(([font, set]) => ({ font, signs: [...set] }));
    });
    for (const { font, signs } of text) {
      for (const sign of signs) if (!found.has(font + sign)) found.set(font + sign, { font, sign, file });
    }
  }
  // Set every sign once in every cut that the pages use, and ask who drew it.
  const items = [...found.values()];
  await page.evaluate(async items => {
    document.body.replaceChildren(...items.map(({ font, sign }) => {
      const e = document.createElement('div');
      e.style.font = font;
      e.textContent = sign;
      return e;
    }));
    document.body.getBoundingClientRect();
    await document.fonts.ready;
  }, items);
  const devtools = await page.context().newCDPSession(page);
  await devtools.send('DOM.enable');
  await devtools.send('CSS.enable');
  const { root } = await devtools.send('DOM.getDocument', { depth: 0 });
  const { nodeIds } = await devtools.send('DOM.querySelectorAll', { nodeId: root.nodeId, selector: 'body > div' });
  assert.equal(nodeIds.length, items.length);
  /** @type {Record<string, Map<string, string>>} */
  const missing = Object.fromEntries(Object.keys(fallback).map(family => [family, new Map()]));
  for (const [i, { font, sign, file }] of items.entries()) {
    const family = /px "?([^",]+)/.exec(font)?.[1] ?? '';
    const { fonts } = await devtools.send('CSS.getPlatformFontsForNode', { nodeId: nodeIds[i] });
    if (!missing[family]) problems.push(`${file}: text in ${font}`);
    else if (!fonts.length || !fonts.every(drawn => drawn.isCustomFont && drawn.familyName.startsWith('IBM Plex'))) {
      if (!missing[family].has(sign)) missing[family].set(sign, `${file}, drawn by ${fonts.map(drawn => drawn.familyName)}`);
    }
  }
  for (const [family, drawn] of Object.entries(missing)) {
    const listed = fallback[family].flatMap(([signs]) => [...signs]);
    for (const [sign, where] of drawn) {
      if (!listed.includes(sign)) problems.push(`${family} did not draw ${label(sign)}: ${where}`);
    }
    // The release rehearsal builds the chapters of an older tag, which have fewer signs.
    for (const sign of listed) if (!promotion && !drawn.has(sign)) problems.push(`${family}: ${label(sign)} needs no fallback any more`);
    for (const [signs, reason] of fallback[family]) console.log(`Fallback · ${family} · ${[...signs].map(label).join(', ')} · ${reason}`);
  }
  await page.close();
  console.log(`Signs: ${items.length} pairs of a sign and a cut on ${files.length} pages, no request off the site`);
}

/** @param {import('playwright').Browser} browser @param {string} local @param {string|undefined} screens */
export async function themeChecks(browser, local, screens) {
  /** @type {string[]} */
  const problems = [];
  fontFiles();
  await contrastControls(browser, local);
  await contrastTable(browser, local, screens, problems);
  await paper(browser, local, screens, problems);
  await forcedColours(browser, local);
  await signs(browser, local, problems);
  assert.deepEqual([...new Set(problems)], []);
}
