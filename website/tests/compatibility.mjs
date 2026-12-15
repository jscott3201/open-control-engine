import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { load } from 'cheerio';
import { assets, chapters, drafts } from '../src/chapters.mjs';
import { base, libraryPin, origin, revision, source, upgradeFrom } from '../src/guide.mjs';
import { checkManifest, markdown } from '../src/reference.mjs';
import legacy from './book-v0.11.0.json' with { type: 'json' };

const files = new Set(readdirSync('dist', { recursive: true, encoding: 'utf8' }));
/** @type {Map<string, Set<string>>} */
const targets = new Map();
/** @type {[string,string][]} */
const links = [];
const indexed = new Set();
for (const file of files) {
  if (!file.endsWith('.html')) continue;
  const $ = load(readFileSync(`dist/${file}`));
  targets.set(file, new Set($('[id],a[name]').map((_, e) => e.attribs.id ?? e.attribs.name).get()));
  if ($('[data-pagefind-body]').length) indexed.add(file);
  assert($('.guide-end').text().includes(`Unreleased · ${revision}`), file);
  $('a[href],link[href],img[src],script[src],source[src]').each((_, e) => {
    links.push([file, e.attribs.href ?? e.attribs.src]);
  });
  if (file.startsWith('docs/')) {
    assert.equal($('h1').length, 1, file);
    assert.equal($('link[rel=canonical]').attr('href'), origin + base + file);
    assert.equal($('.chapter-links a').eq(1).attr('href'), source + chapters.find(c => c.path === file)?.file);
  }
  if (file === 'docs/architecture.html') {
    assert.equal($('.reference img[alt^="Architecture diagram"]').length, 1);
    assert.equal($('.reference img[alt^="Pipeline diagram"]').length, 1);
    assert($('.reference table tr').length > 5);
  }
  if (file === 'docs/authority-claims.html') {
    assert($('.reference code').text().includes('_spec/03 and _spec/07'));
    assert.equal($('a[href*="_spec"]').length, 0);
  }
  if (file === 'docs/host-responsibilities.html') assert($('pre code.language-rust.ignore').length);
  if (file === 'docs/product-contract.html') assert($(`a[href^="${source}"][href*="#L"]`).length);
  if (file === 'start/install/index.html') assert($('main').text().includes(`git switch --detach ${revision}`));
  if (file === 'start/rust/index.html') assert($('main').text().includes(`rev = "${revision}"`));
  if (file === 'explore/library/index.html') {
    const readme = readFileSync('../README.md', 'utf8');
    for (const pin of Object.values(libraryPin)) assert(readme.includes(pin), pin);
    assert($(`a[href*="/blob/${libraryPin.tag}/"]`).length);
    assert($(`a[href$="/tree/${libraryPin.revision}"]`).length);
    assert($('main').text().includes(libraryPin.content));
  }
  if (file === 'explore/scope/index.html') assert($('main').text().includes(`Upgrading from ${upgradeFrom}`));
}

/** @param {string} file @param {string} href */
function destination(file, href) {
  const url = new URL(href, origin + base + file);
  if (url.origin !== origin) return;
  assert(url.pathname.startsWith(base), `Outside project: ${href}`);
  let path = decodeURIComponent(url.pathname.slice(base.length));
  if (!path || path.endsWith('/')) path += 'index.html';
  assert(files.has(path), `Missing destination from ${file}: ${href}`);
  if (url.hash) assert(targets.get(path)?.has(decodeURIComponent(url.hash.slice(1))),
    `Missing fragment from ${file}: ${href}`);
}
for (const [file, href] of links) destination(file, href);
const sitemap = load(readFileSync('dist/sitemap-0.xml'), { xml: true });
sitemap('loc').each((_, node) => destination('index.html', sitemap(node).text()));
for (const [path, page] of Object.entries(legacy.pages)) {
  destination('index.html', base + path);
  for (const id of [...page.headings, ...page.names, ...page.other.flatMap(group => {
    assert.equal(group, 'chrome');
    return legacy.chrome;
  })]) destination('index.html', base + path + '#' + id);
}
for (const path of assets) {
  const bytes = readFileSync(`dist/${path}`);
  assert(bytes.equals(readFileSync(`../${path}`)), path);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), legacy.sha256[/** @type {keyof typeof legacy.sha256} */ (path)]);
}
for (const c of chapters) assert.equal(indexed.has(c.path), !c.historical, c.path);
for (const path of ['print.html', 'quickstart.html', 'toc.html', '404.html']) assert(!indexed.has(path));
for (const path of ['archive/index.html', 'explore/api/index.html', 'start/sequence/index.html']) assert(indexed.has(path));
for (const file of drafts) assert(!files.has(file.replace('.md', '.html')));
destination('index.html', origin + base + 'docs/architecture.html?from=test#the-crate-map');
assert.throws(() => destination('index.html', origin + base + 'docs/architecture.html#choose-path'), /Missing fragment/);
assert.throws(() => destination('index.html', base + 'docs/absent.html'), /Missing destination/);
assert.throws(() => destination('index.html', '/docs/architecture.html'), /Outside project/);
const corpus = [...chapters.map(c => c.file), ...drafts, ...assets];
assert.throws(() => checkManifest([...corpus, 'docs/unreviewed.md']));
assert.throws(() => checkManifest(corpus.slice(1)));
const literal = '[link](../_spec/absent.md) <img src="x"> &amp; {{#include ../README.md}} `|`\r\n\t';
const encoded = Array.from(literal, c => `&#${c.charCodeAt(0)};`).join('');
const sample = markdown(`| Record |\n| --- |\n| <code>${encoded}</code> |\n\n\`[link](../none)\``);
assert.equal(sample('td code').text(), literal);
assert.equal(sample('img,a').length, 0);
assert.equal(markdown('[link](../none)')('a').length, 1);
console.log(`${targets.size} HTML documents, ${links.length} references, ${indexed.size} searchable; legacy paths, targets, source assets and negative controls passed`);
