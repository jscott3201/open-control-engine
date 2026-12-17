import assert from 'node:assert/strict';
import { currentAssets, frozenAssets } from './assets.mjs';
import { readFileSync, readdirSync } from 'node:fs';
import { load } from 'cheerio';
import { assets, chapters, drafts } from '../src/chapters.mjs';
import { base, libraryPin, origin, release, revision, source, upgradeFrom } from '../src/guide.mjs';
import { checkInstall } from './install.mjs';
import { checkProse } from './prose.mjs';
import { independentPins } from './promotion-checks.mjs';
import { checkManifest, markdown } from '../src/reference.mjs';
import legacy from './book-v0.11.0.json' with { type: 'json' };
import { checkExternal } from './links.mjs';

const files = new Set(readdirSync('dist', { recursive: true, encoding: 'utf8' }));
checkInstall('dist');
checkProse('dist');
independentPins();
/** @type {Map<string, Set<string>>} */
const targets = new Map();
/** @type {[string,string,string?][]} */
const links = [];
const indexed = new Set();
/** @type {Map<string,string>} */
const redirects = new Map();
for (const file of files) {
  if (!file.endsWith('.html')) continue;
  const $ = load(readFileSync(`dist/${file}`));
  targets.set(file, new Set($('[id],a[name]').map((_, e) => e.attribs.id ?? e.attribs.name).get()));
  const baseline = legacy.pages[/** @type {keyof typeof legacy.pages} */ (file)];
  if (baseline) {
    const ids = new Set($('h1,h2,h3,h4,h5,h6').map((_, e) => e.attribs.id).get());
    for (const id of baseline.headings) assert(ids.has(id), `Missing legacy heading: ${file}#${id}`);
  }
  if ($('[data-pagefind-body]').length) indexed.add(file);
  if (file.startsWith('api/')) {
    assert(!indexed.has(file));
    assert(!file.endsWith('/struct.PlannedInputs.html'));
    if ($('meta[http-equiv=refresh]').length) {
      const href = $('a').first().attr('href');
      assert(href && $('meta[http-equiv=refresh]').attr('content') === `0;URL=${href}`, file);
      const to = new URL(href, origin + base + file);
      assert(to.href.startsWith(origin + base + 'api/'));
      redirects.set(file, to.pathname.slice(base.length));
    } else {
      const nav = $('.guide-return');
      assert.equal(nav.attr('data-revision'), revision, file);
      assert(nav.text().includes(`${release} · ${revision.slice(0, 8)}`), file);
      assert.equal(nav.find('a').attr('href'), base + 'explore/api/');
      if (!/^api\/(src\/)?oce_api\//.test(file)) assert(nav.text().includes('Supporting reference'), file);
    }
  } else assert($('.guide-end').text().includes(`${release} · ${revision}`), file);
  $('a[href],link[href],img[src],script[src],source[src]').each((_, e) => {
    links.push([file, e.attribs.href ?? e.attribs.src, e.attribs['data-citation']]);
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
  if (file === 'index.html') assert.equal($('.edition').text(), `${release} · ${revision.slice(0, 8)}`);
  if (file === 'explore/library/index.html') {
    const readme = readFileSync('../README.md', 'utf8');
    for (const pin of Object.values(libraryPin)) assert(readme.includes(pin), pin);
    assert($(`a[href*="/blob/${libraryPin.tag}/"]`).length);
    assert($(`a[href$="/tree/${libraryPin.revision}"]`).length);
    assert($('main').text().includes(libraryPin.content));
  }
  if (file === 'explore/scope/index.html') assert($('main').text().includes(`Upgrading from ${upgradeFrom}`));
}

/** @param {string} file @param {string} href @param {string} [citation] */
function destination(file, href, citation) {
  const url = new URL(href, origin + base + file);
  if (url.origin !== origin) {
    if (file.startsWith('api/')) assert(!/\/oce[-_]/.test(url.pathname), `External workspace link: ${href}`);
    return checkExternal(file, url, citation);
  }
  assert(url.pathname.startsWith(base), `Outside project: ${href}`);
  let path = decodeURIComponent(url.pathname.slice(base.length));
  if (!path || path.endsWith('/')) path += 'index.html';
  assert(files.has(path), `Missing destination from ${file}: ${href}`);
  path = redirects.get(path) ?? path;
  assert(!redirects.has(path), `Chained redirect: ${path}`);
  if (url.hash) {
    const id = url.hash.slice(1);
    const ids = targets.get(path);
    const range = path.startsWith('api/src/') && /^(\d+)-(\d+)$/.exec(id);
    assert(range ? Number(range[1]) <= Number(range[2]) && ids?.has(range[1]) && ids.has(range[2])
      : ids?.has(decodeURIComponent(id)) || (path.startsWith('api/') && ids?.has(id)),
    `Missing fragment from ${file}: ${href}`);
  }
}
for (const [file, href, citation] of links) destination(file, href, citation);
const api = base + 'api/oce_api/';
assert(links.some(([file, href]) => file === 'explore/api/index.html' && href === api + 'struct.Engine.html#method.prepare_frame'));
assert.throws(() => destination('index.html', api + 'struct.Engine.html#method.unknown'), /Missing fragment/);
assert.throws(() => destination('index.html', base + 'api/src/oce_api/frame.rs.html#1-999999'), /Missing fragment/);
assert.throws(() => destination('index.html', api + 'struct.PlannedInputs.html'), /Missing destination/);
console.log(`${redirects.size} rustdoc redirects; local symbols, support, source ranges and return links passed`);
assert.throws(() => destination('print.html', 'http://example.org'), /example.org/);
assert.throws(() => destination('docs/index.html', source.replace(revision, 'development') + 'README.md'), /Unpinned/);
assert.throws(() => destination('docs/index.html', source + 'README.md', 'docs/index.html'), /Unreviewed/);
const sitemap = load(readFileSync('dist/sitemap-0.xml'), { xml: true });
sitemap('loc').each((_, node) => destination('index.html', sitemap(node).text()));
for (const [path, page] of Object.entries(legacy.pages)) {
  destination('index.html', base + path);
  for (const id of [...page.headings, ...page.names, ...page.other.flatMap(group => {
    assert.equal(group, 'chrome');
    return legacy.chrome;
  })]) destination('index.html', base + path + '#' + id);
}
/** @param {string} path */
const current = path => readFileSync(`../${path}`);
/** @param {string} path */
const built = path => readFileSync(`dist/${path}`);
currentAssets(assets, current, built);
const diagram = 'docs/diagrams/pipeline.svg';
/** @param {string} path */
const edited = path => path === diagram ? Buffer.from('<svg><!-- revised --></svg>') : current(path);
currentAssets(assets, edited, edited);
assert.throws(() => currentAssets(assets, edited, built), /Stale asset/);
assert.throws(() => currentAssets(assets.filter(p => p !== diagram), current, built), /Missing legacy asset/);
assert.throws(() => frozenAssets(() => Buffer.from('changed')), /Frozen asset mismatch/);
for (const c of chapters) assert.equal(indexed.has(c.path), !c.historical, c.path);
for (const path of ['print.html', 'quickstart.html', 'toc.html', '404.html']) assert(!indexed.has(path));
for (const path of ['archive/index.html', 'explore/api/index.html', 'start/sequence/index.html', 'start/workflow/index.html']) assert(indexed.has(path));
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
