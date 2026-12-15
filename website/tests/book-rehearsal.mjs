// Local, opt-in only. The trust anchors come from review, never from the input directory.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { load } from 'cheerio';
import { chromium } from 'playwright';
import { outputs, verifyPreview } from '../rustdoc.mjs';
import { assets } from '../src/chapters.mjs';
import { base } from '../src/guide.mjs';
import { currentAssets, frozenAssets } from './assets.mjs';
import legacy from './book-v0.11.0.json' with { type: 'json' };

const manifest = 'b936d874d23eed0917625861452b12485efc0f72799a8bbc3269dd14138a30dc';
const bundle = '86b2630e45e2d6ad8abbe26656aa9d04868ae30f282af82d391c8b44329fc211';
const renderer = Object.keys(legacy.sha256).filter(p => !p.startsWith('docs/'));
const marker = '.nojekyll';
const paths = [marker, ...Object.keys(legacy.pages).filter(Boolean), ...Object.keys(legacy.sha256)].sort();
assert.equal(legacy.release, 'ae0c91e42f491fc08f2c685111229ed7243a09a3');
assert.equal(new URL(legacy.base).pathname, base);
assert.equal(renderer.length, 32);

/** @param {Buffer|string} bytes */
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
/** @param {string} root */
function files(root) {
  assert(lstatSync(root).isDirectory(), root);
  return readdirSync(root, { recursive: true, withFileTypes: true })
    .filter(f => !f.isDirectory()).map(f => {
      assert(f.isFile(), `Not a regular file: ${f.name}`);
      return relative(root, join(f.parentPath, f.name));
    }).sort();
}

/** @param {string} root */
function inventory(root) {
  assert.deepEqual(files(root), paths);
  const sums = paths.map(p => `${sha(readFileSync(join(root, p)))}  book/${p}\n`).join('');
  assert.equal(sha(sums), manifest, 'Book inventory mismatch');
  frozenAssets(p => readFileSync(join(root, p)));
  return sums;
}

/** @param {string} output @param {(temp:string)=>Promise<void>} build */
async function publishLocal(output, build) {
  const absent = () => assert(!lstatSync(output, { throwIfNoEntry: false }), `Occupied: ${output}`);
  absent();
  const temp = mkdtempSync(join(dirname(output), '.rehearsal-'));
  try {
    await build(temp);
    absent();
    renameSync(temp, output);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

/** @param {string} book @param {string} evidence @param {string} output */
async function archive(book, evidence, output) {
  const sums = inventory(book);
  assert.equal(readFileSync(join(evidence, 'SHA256SUMS'), 'utf8'), sums);
  const live = join(evidence, 'live');
  assert.deepEqual(files(live), paths);
  const log = readFileSync(join(evidence, 'live-comparison.log'), 'utf8').trim().split('\n');
  assert.deepEqual(log.sort(), paths.map(p => p === marker ? `404 different ${p}` : `200 identical ${p}`).sort());
  for (const p of paths) {
    assert(readFileSync(join(live, p)).equals(readFileSync(join(book, p === marker ? '404.html' : p))), p);
  }
  assert(readFileSync(join(evidence, 'root.html')).equals(readFileSync(join(book, 'index.html'))));
  for (const [p, page] of Object.entries(legacy.pages)) {
    const $ = load(readFileSync(join(live, p || 'index.html')));
    const headings = 'h1,h2,h3,h4,h5,h6';
    assert.deepEqual($(headings).map((_, e) => e.attribs.id).get(), page.headings, p);
    assert.deepEqual($('[id]').not(headings).map((_, e) => e.attribs.id).get(),
      page.other.flatMap(id => id === 'chrome' ? legacy.chrome : [id]), p);
    assert.deepEqual($('a[name]').map((_, e) => e.attribs.name).get(), page.names, p);
  }
  const data = JSON.stringify(Object.fromEntries(paths.map(p => [p, readFileSync(join(book, p), 'base64')])));
  assert.equal(sha(data), bundle);
  await publishLocal(output, async temp => {
    writeFileSync(join(temp, 'SHA256SUMS'), sums);
    writeFileSync(join(temp, 'book.json'), data);
  });
  console.log(`${legacy.release}: root, 53 HTML, 48 assets, marker 404 verified; SHA256SUMS ${manifest}, book.json ${bundle}`);
}

/** @param {string} source @param {string} root */
function unpack(source, root) {
  assert.deepEqual(files(source), ['SHA256SUMS', 'book.json'], 'Incomplete or unexpected archive');
  const sums = readFileSync(join(source, 'SHA256SUMS'));
  assert.equal(sha(sums), manifest, 'Untrusted manifest');
  const bytes = readFileSync(join(source, 'book.json'));
  assert.equal(sha(bytes), bundle, 'Untrusted bundle');
  const data = JSON.parse(bytes.toString());
  assert.deepEqual(Object.keys(data), paths);
  // Only write paths from the reviewed fixture, never names from the archive.
  for (const path of paths) {
    const file = join(root, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, Buffer.from(data[path], 'base64'), { flag: 'wx' });
  }
  assert.equal(inventory(root), sums.toString());
}

/** @param {string} book @param {string} stage */
function overlay(book, stage) {
  for (const path of renderer) {
    const file = join(stage, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, readFileSync(join(book, path)), { flag: 'wx' });
    assert.equal(sha(readFileSync(file)), legacy.sha256[/** @type {keyof typeof legacy.sha256} */ (path)], path);
  }
}

// Intercept every browser request: no listener, public fallback or network writes.
/** @param {string} root @param {boolean} unified */
async function smoke(root, unified) {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    const available = new Set(files(root));
    const requested = new Set();
    /** @type {string[]} */
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.route('**/*', async route => {
      const url = new URL(route.request().url());
      const path = url.pathname.slice(base.length) + (url.pathname.endsWith('/') ? 'index.html' : '');
      if (!url.href.startsWith(legacy.base) || !available.has(path) || path === marker) {
        if (url.href !== legacy.base + marker) errors.push(url.href);
        return route.fulfill({ status: 404, path: join(root, '404.html') });
      }
      requested.add(path);
      await route.fulfill({ path: join(root, path) });
    });
    const entry = await page.goto(legacy.base + 'docs/architecture.html#the-crate-map');
    assert.equal(entry?.status(), 200);
    assert.equal(await page.locator('#the-crate-map').count(), 1);
    await page.goto(legacy.base + '?search=architecture');
    const results = unified ? 'dialog' : '#mdbook-searchresults';
    await page.locator(`${results} a[href*="docs/architecture.html"]`).first().waitFor();
    if (!unified) assert(renderer.some(p => p.startsWith('searchindex-') && requested.has(p)));
    for (const p of [...Object.keys(legacy.sha256), marker]) {
      const response = await page.evaluate(async p => {
        const r = await fetch(p);
        const hash = await crypto.subtle.digest('SHA-256', await r.arrayBuffer());
        return [r.status, Array.from(new Uint8Array(hash), n => n.toString(16).padStart(2, '0')).join('')];
      }, base + p);
      assert.deepEqual(response, [p === marker ? 404 : 200, sha(readFileSync(join(root, p === marker ? '404.html' : p)))], p);
    }
    assert.deepEqual(errors, []);
    console.log(`${unified ? 'Unified' : 'Restored'} ${base}: bookmark, search, all 48 asset responses and marker 404 passed`);
  } finally {
    await browser.close();
  }
}

/** @param {string} source @param {string} output */
async function stage(source, output) {
  verifyPreview('dist');
  await publishLocal(output, async temp => {
    const book = join(temp, 'book');
    const site = join(temp, 'site');
    unpack(source, book);
    cpSync('dist', site, { recursive: true });
    verifyPreview(site);
    const record = JSON.parse(readFileSync(join(site, 'preview.json'), 'utf8'));
    overlay(book, site);
    currentAssets(assets, p => readFileSync(join('..', p)), p => readFileSync(join(site, p)));
    const sha256 = outputs(site);
    assert.equal(sha256.api, record.sha256.api);
    assert.notEqual(sha256.guide, record.sha256.guide);
    writeFileSync(join(site, 'preview.json'), JSON.stringify({ ...record, sha256 }, null, 2) + '\n');
    verifyPreview(site);
    await smoke(site, true);
    rmSync(book, { recursive: true });
    verifyPreview('dist');
    console.log('Added 32 renderer assets; unreleased preview digests:', sha256);
  });
}

/** @param {string} source @param {string} output */
async function restore(source, output) {
  await publishLocal(output, async temp => {
    unpack(source, temp);
    await smoke(temp, false);
  });
}

/** @param {string} source @param {string} output */
async function controls(source, output) {
  await publishLocal(output, async temp => {
    const copy = join(temp, 'copy');
    const dest = join(temp, 'destination');
    const sums = join(copy, 'SHA256SUMS');
    const data = join(copy, 'book.json');
    cpSync(source, copy, { recursive: true });
    rmSync(sums);
    await assert.rejects(restore(copy, dest), /Incomplete or unexpected archive/);
    writeFileSync(sums, 'other release');
    await assert.rejects(restore(copy, dest), /Untrusted manifest/);
    cpSync(join(source, 'SHA256SUMS'), sums);
    const bytes = readFileSync(data);
    bytes[0] ^= 1;
    writeFileSync(data, bytes);
    await assert.rejects(restore(copy, dest), /Untrusted bundle/);
    cpSync(sums, data);
    await assert.rejects(restore(copy, dest), /Untrusted bundle/);
    rmSync(data);
    await assert.rejects(restore(copy, dest), /Incomplete or unexpected archive/);
    assert.deepEqual(readdirSync(temp), ['copy']);
    await assert.rejects(publishLocal(dest, async tree => {
      const book = join(tree, 'book');
      unpack(source, book);
      writeFileSync(join(tree, renderer.at(-1) ?? ''), 'canonical');
      overlay(book, tree);
    }), /EEXIST/);
    assert.deepEqual(readdirSync(temp), ['copy']);
    mkdirSync(dest);
    writeFileSync(join(dest, 'index.html'), 'keep');
    await assert.rejects(restore(source, dest), /Occupied/);
    assert.equal(readFileSync(join(dest, 'index.html'), 'utf8'), 'keep');
    rmSync(copy, { recursive: true });
    rmSync(dest, { recursive: true });
    console.log('Missing, substituted, corrupt, swapped, late collision and occupied destination refused atomically');
    await restore(source, dest);
  });
}

const [action, source, output, evidence] = process.argv.slice(2);
assert(source && output, 'Expected action, source and new destination');
if (action === 'archive') assert(evidence, 'Supply the preserved live evidence directory');
for (const input of [source, evidence, 'dist'].filter(p => p && existsSync(p))) {
  const parent = relative(realpathSync(input), realpathSync(dirname(output)));
  assert(parent === '..' || parent.startsWith(`..${sep}`), `Destination inside input: ${input}`);
}
console.time(action);
switch (action) {
  case 'archive': await archive(source, evidence, output); break;
  case 'restore': await restore(source, output); break;
  case 'stage': await stage(source, output); break;
  case 'controls': await controls(source, output); break;
  default: throw new Error('Expected archive, restore, stage or controls');
}
console.timeEnd(action);
