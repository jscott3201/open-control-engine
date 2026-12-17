// Local, opt-in only. The trust anchors come from review, never from the input directory.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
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
function directory(root) {
  assert(lstatSync(resolve(root)).isDirectory(), `Not a real directory: ${root}`);
}

/** @param {string} root */
function files(root) {
  directory(root);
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

/** @param {string} output @param {string[]} inputs @param {(temp:string)=>Promise<void>} build */
async function publishLocal(output, inputs, build) {
  for (const input of [...inputs, 'dist'].filter(p => existsSync(p))) {
    const parent = relative(realpathSync(input), realpathSync(dirname(output)));
    assert(parent === '..' || parent.startsWith(`..${sep}`), `Destination inside input: ${input}`);
  }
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

/** @param {string} book @param {string} evidence @param {string} output @param {typeof legacy.pages} [pages] */
async function archive(book, evidence, output, pages = legacy.pages) {
  const sums = inventory(book);
  assert.equal(readFileSync(join(evidence, 'SHA256SUMS'), 'utf8'), sums);
  const live = join(evidence, 'live');
  assert.deepEqual(files(live), paths);
  const log = readFileSync(join(evidence, 'live-comparison.log'), 'utf8').trim().split('\n');
  assert.deepEqual(log.sort(), paths.map(p => p === marker ? `404 different ${p}` : `200 identical ${p}`).sort(), 'Unexpected GET log');
  for (const p of paths) {
    assert(readFileSync(join(live, p)).equals(readFileSync(join(book, p === marker ? '404.html' : p))), p);
  }
  assert(readFileSync(join(evidence, 'root.html')).equals(readFileSync(join(book, 'index.html'))));
  for (const [p, page] of Object.entries(pages)) {
    const $ = load(readFileSync(join(live, p || 'index.html')));
    const headings = 'h1,h2,h3,h4,h5,h6';
    assert.deepEqual($(headings).map((_, e) => e.attribs.id).get(), page.headings, p);
    assert.deepEqual($('[id]').not(headings).map((_, e) => e.attribs.id).get(),
      page.other.flatMap(id => id === 'chrome' ? legacy.chrome : [id]), p);
    assert.deepEqual($('a[name]').map((_, e) => e.attribs.name).get(), page.names, p);
  }
  const data = JSON.stringify(Object.fromEntries(paths.map(p => [p, readFileSync(join(book, p), 'base64')])));
  assert.equal(sha(data), bundle);
  await publishLocal(output, [book, evidence], async temp => {
    writeFileSync(join(temp, 'SHA256SUMS'), sums);
    writeFileSync(join(temp, 'book.json'), data);
  });
  console.log(`${legacy.release}: root, 53 HTML, 48 assets, marker 404 verified; SHA256SUMS ${manifest}, book.json ${bundle}`);
}

/** @param {string} source */
function readArchive(source) {
  directory(source);
  const entries = readdirSync(source, { withFileTypes: true });
  assert.deepEqual(entries.map(e => e.name).sort(), ['SHA256SUMS', 'book.json'], 'Incomplete or unexpected archive');
  assert(entries.every(e => e.isFile()), 'Archive members must be regular files');
  const sums = readFileSync(join(source, 'SHA256SUMS'));
  assert.equal(sha(sums), manifest, 'Untrusted manifest');
  const bytes = readFileSync(join(source, 'book.json'));
  assert.equal(sha(bytes), bundle, 'Untrusted bundle');
  return { sums, bytes };
}

/** @param {string} source @param {string} root */
function unpack(source, root) {
  const { sums, bytes } = readArchive(source);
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
    assert.equal(await page.locator('#the-crate-map').count(), 1, 'Broken architecture bookmark');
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

/** @param {string} source @param {string} output @param {string} [preview] */
async function stage(source, output, preview = 'dist') {
  files(preview);
  verifyPreview(preview);
  await publishLocal(output, [source, preview], async temp => {
    const book = join(temp, 'book');
    const site = join(temp, 'site');
    unpack(source, book);
    cpSync(preview, site, { recursive: true, errorOnExist: true, force: false });
    files(site);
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
    verifyPreview(preview);
    console.log(`Added 32 renderer assets; ${record.build.release} ${record.build.revision} digests:`, sha256);
  });
}

/** @param {string} source @param {string} output */
async function restore(source, output) {
  await publishLocal(output, [source], async temp => {
    unpack(source, temp);
    await smoke(temp, false);
  });
}

// Never copy directory entries from an archive to be deliberately corrupted.
/** @param {string} source @param {string} copy */
function controlCopy(source, copy) {
  const { sums, bytes } = readArchive(source);
  mkdirSync(copy);
  writeFileSync(join(copy, 'SHA256SUMS'), sums, { flag: 'wx' });
  writeFileSync(join(copy, 'book.json'), bytes, { flag: 'wx' });
  readArchive(copy);
}

/** @param {string} source @param {string} temp */
async function linkedInputs(source, temp) {
  const original = join(temp, 'original');
  const link = join(temp, 'link');
  const dest = join(temp, 'dest');
  controlCopy(source, original);
  symlinkSync(resolve(original), link, 'dir');
  for (const path of [link, `${link}/`, `${link}/.`]) {
    assert.throws(() => controlCopy(path, dest), /Not a real directory/);
    await assert.rejects(restore(path, dest), /Not a real directory/);
    await assert.rejects(stage(source, dest, path), /Not a real directory/);
    readArchive(original);
  }
  rmSync(link);
  for (const name of ['book.json', 'SHA256SUMS']) {
    controlCopy(source, link);
    rmSync(join(link, name));
    symlinkSync(resolve(original, name), join(link, name));
    assert.throws(() => controlCopy(link, dest), /regular files/);
    await assert.rejects(restore(link, dest), /regular files/);
    readArchive(original);
    rmSync(link, { recursive: true });
  }
  mkdirSync(link);
  symlinkSync(resolve(original), join(link, 'fonts'), 'dir');
  await assert.rejects(stage(source, dest, link), /Not a regular file/);
  assert(!existsSync(dest));
  readArchive(original);
  rmSync(link, { recursive: true });
  rmSync(original, { recursive: true });
  console.log('Linked archive and preview roots, both linked members and nested preview link refused; original digests intact');
}

// Model the capture in scratch; never alter or refresh the preserved HTTP evidence.
/** @param {string} source @param {string} temp */
async function archiveControls(source, temp) {
  const book = join(temp, 'book');
  const evidence = join(temp, 'capture');
  const live = join(evidence, 'live');
  const log = join(evidence, 'live-comparison.log');
  const dest = join(temp, 'destination');
  unpack(source, book);
  cpSync(book, live, { recursive: true });
  cpSync(join(book, '404.html'), join(live, marker));
  cpSync(join(book, 'index.html'), join(evidence, 'root.html'));
  cpSync(join(source, 'SHA256SUMS'), join(evidence, 'SHA256SUMS'));
  writeFileSync(log, '200 identical index.html\n');
  await assert.rejects(archive(book, evidence, dest), /Unexpected GET log/);
  writeFileSync(log, paths.map(p => p === marker ? `404 different ${p}` : `200 identical ${p}`).join('\n'));
  const pages = structuredClone(legacy.pages);
  pages['index.html'].headings.push('absent');
  await assert.rejects(archive(book, evidence, dest, pages), /index\.html/);
  for (const dir of [book, evidence]) {
    await assert.rejects(archive(book, evidence, join(dir, 'dest')), /Destination inside input/);
  }
  writeFileSync(join(live, 'quickstart.html'), 'changed');
  await assert.rejects(archive(book, evidence, dest), /quickstart\.html/);
  writeFileSync(join(book, 'index.html'), 'changed');
  await assert.rejects(archive(book, evidence, dest), /Book inventory mismatch/);
  rmSync(evidence, { recursive: true });
  rmSync(book, { recursive: true });
  assert.deepEqual(readdirSync(temp), ['copy']);
  console.log('Changed reconstruction, HTTP bytes, log and fixture targets refused; archive inputs protected');
}

/** @param {string} source @param {string} temp */
async function stageControls(source, temp) {
  const preview = join(temp, 'preview');
  const dest = join(temp, 'destination');
  files('dist');
  verifyPreview('dist');
  cpSync('dist', preview, { recursive: true });
  files(preview);
  const record = join(preview, 'preview.json');
  const { build } = JSON.parse(readFileSync(record, 'utf8'));
  // Give each altered preview a valid identity so it reaches overlay and smoke.
  /** @param {RegExp} reason */
  async function refuse(reason) {
    const before = JSON.stringify({ build, sha256: outputs(preview) });
    writeFileSync(record, before);
    await assert.rejects(stage(source, dest, preview), reason);
    assert.deepEqual(readdirSync(temp).sort(), ['copy', 'preview']);
    assert.equal(readFileSync(record, 'utf8'), before);
    verifyPreview(preview);
  }
  await assert.rejects(stage(source, join(preview, 'dest'), preview), /Destination inside input/);
  const collision = join(preview, renderer.at(-1) ?? '');
  writeFileSync(collision, 'canonical', { flag: 'wx' });
  await refuse(/EEXIST/);
  rmSync(collision);
  writeFileSync(join(preview, 'docs/architecture.html'), '<h1>No bookmark</h1>');
  await refuse(/Broken architecture bookmark/);
  rmSync(preview, { recursive: true });
  verifyPreview('dist');
  console.log('Stage refused nested output, late renderer collision and failed browser smoke without partial output');
}

/** @param {string} source @param {string} output */
async function controls(source, output) {
  await publishLocal(output, [source], async temp => {
    const copy = join(temp, 'copy');
    const dest = join(temp, 'destination');
    const sums = join(copy, 'SHA256SUMS');
    const data = join(copy, 'book.json');
    controlCopy(source, copy);
    await linkedInputs(source, temp);
    await archiveControls(copy, temp);
    await stageControls(copy, temp);
    await assert.rejects(restore(copy, join(copy, 'dest')), /Destination inside input/);
    const extra = join(copy, 'extra');
    mkdirSync(extra);
    await assert.rejects(restore(copy, dest), /Incomplete or unexpected archive/);
    rmSync(extra, { recursive: true });
    writeFileSync(extra, 'unexpected');
    await assert.rejects(restore(copy, dest), /Incomplete or unexpected archive/);
    rmSync(extra);
    rmSync(sums);
    await assert.rejects(restore(copy, dest), /Incomplete or unexpected archive/);
    writeFileSync(sums, 'other release');
    await assert.rejects(restore(copy, dest), /Untrusted manifest/);
    writeFileSync(sums, readArchive(source).sums);
    const bytes = readFileSync(data);
    bytes[0] ^= 1;
    writeFileSync(data, bytes);
    await assert.rejects(restore(copy, dest), /Untrusted bundle/);
    cpSync(sums, data);
    await assert.rejects(restore(copy, dest), /Untrusted bundle/);
    rmSync(data);
    await assert.rejects(restore(copy, dest), /Incomplete or unexpected archive/);
    assert.deepEqual(readdirSync(temp), ['copy']);
    mkdirSync(dest);
    writeFileSync(join(dest, 'index.html'), 'keep');
    await assert.rejects(restore(source, dest), /Occupied/);
    assert.equal(readFileSync(join(dest, 'index.html'), 'utf8'), 'keep');
    rmSync(copy, { recursive: true });
    rmSync(dest, { recursive: true });
    console.log('Extra file/directory, missing, substituted, corrupt, swapped and occupied destination refused atomically');
    await restore(source, dest);
  });
}

const [action, ...args] = process.argv.slice(2);
// Strip trailing slashes and dot segments before lstat, including on symlink roots.
const [source, output, evidence] = args.map(p => p && resolve(p));
assert(source && output, 'Expected action, source and new destination');
if (action === 'archive') assert(evidence, 'Supply the preserved live evidence directory');
console.time(action);
switch (action) {
  case 'archive': await archive(source, evidence, output); break;
  case 'restore': await restore(source, output); break;
  case 'stage': await stage(source, output); break;
  case 'controls': await controls(source, output); break;
  default: throw new Error('Expected archive, restore, stage or controls');
}
console.timeEnd(action);
