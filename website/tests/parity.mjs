// Compare production output to staged Markdown on every preview. Promotion
// additionally compares it to the independently rendered book of this commit.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { load } from 'cheerio';
import { chapters } from '../src/chapters.mjs';
import { base, origin, revision } from '../src/guide.mjs';
import { markdown } from '../src/reference.mjs';

const rendered = process.argv[2] === '--rendered';
const directory = rendered ? 'target/docs-book' : 'target/website-parity';
const options = { cwd: '..', stdio: /** @type {const} */ ('inherit') };
if (!rendered) {
  execFileSync('python3', ['scripts/docs/check_integrity.py', '--output', directory, '--revision', revision], options);
}
assert.equal(readFileSync(`../${directory}/source-revision.txt`, 'utf8').trim(), revision);

const headings = 'h1,h2,h3,h4,h5,h6';
/** @param {string} file */
const read = file => readFileSync(`../${directory}/src/${file}`, 'utf8');
const files = markdown(read('SUMMARY.md'))('a').toArray().map(a => a.attribs.href);
assert.deepEqual(files, ['index.md', 'quickstart.md', ...chapters.map(c => c.file)]);

/** @param {string} path */
function staged(path) {
  // The default error page is renderer-owned; keep its old bookmark pinned.
  if (path === '404.html') return load('<h1 id="document-not-found-404"></h1>', null, false);
  const file = chapters.find(c => c.path === path)?.file ?? path.replace(/\.html$/, '.md');
  const sources = path === 'print.html' ? files : [file];
  const seen = new Map();
  return load(sources.map(source => {
    if (source === 'index.md') return read(source);
    const $ = markdown(read(source));
    $('pre code.language-rust\\,ignore').attr('class', 'language-rust ignore');
    $(headings).each((_, h) => {
      const key = $(h).text().toLowerCase().replace(/[^a-z0-9_ -]/g, '').replaceAll(' ', '-');
      const count = seen.get(key) ?? 0;
      $(h).attr('id', count ? `${key}-${count}` : key);
      seen.set(key, count + 1);
    });
    if (path === 'print.html') {
      $('img').each((_, img) => {
        img.attribs.src = new URL(img.attribs.src, origin + base + source).href;
      });
    }
    return $.html().replaceAll('\r', '&#13;');
  }).join('\n'), null, false);
}
/** @param {string} value */
function prose(value) {
  return value.replace(/[‘’]/g, "'").replace(/[“”]/g, '"').replaceAll('…', '...')
    .replaceAll('—', '---').replaceAll('–', '--').replace(/\s+/g, ' ').trim();
}

/** @param {string} path @param {boolean} book */
function content(path, book) {
  if (book && !rendered) return staged(path);
  const $ = load(readFileSync(`${book ? `../${directory}/book` : 'dist'}/${path}`));
  if (book) {
    $('main span.boring, main label.checkbox-label span img').remove();
    $('main input[type=checkbox][disabled]').each((_, e) => {
      $(e).replaceWith($(e).is('[checked]') ? '[x]' : '[ ]');
    });
    return load($('main').html() ?? '', null, false);
  }
  $('.history,.chapter-links,.print-identity,.guide-end,footer,script').remove();
  if (path === 'index.html') return load($('.welcome').toString(), null, false);
  if (path === '404.html') return load($('main').html() ?? '', null, false);
  const title = path === 'print.html' ? '' : $('main h1').toString();
  return load(title + $('.reference').html(), null, false);
}

/** @param {import('cheerio').CheerioAPI} $ @param {string} path @param {boolean} printShift */
function snapshot($, path, printShift) {
  const outline = $(headings).toArray().map(h => ({
    level: Math.min(6, Number(h.name[1]) + Number(printShift)),
    id: h.attribs.id, text: prose($(h).text()),
  }));
  const tables = $('table').toArray().map(table => $(table).find('tr').toArray().map(row =>
    $(row).children('th,td').toArray().map(cell => [cell.name, prose($(cell).text())])));
  const fences = $('pre code').toArray().map(e => [e.attribs.class, $(e).text().replace(/\n$/, '')]);
  // Starlight presents each chapter's title as plain text, including inline names.
  const inline = $('code').not(path === 'print.html' ? 'pre code' : 'pre code,h1 code').toArray().map(e => $(e).text());
  const images = $('img').toArray().map(e => [
    new URL(e.attribs.src, origin + base + path).href, prose(e.attribs.alt),
  ]);
  // mdBook and Markdown-it insert different whitespace between blocks.
  const copy = $.root().clone();
  copy.find('h1,h2,h3,h4,h5,h6,td,th,p,li,pre,blockquote,a.oce-action').before(' ').after(' ');
  return { outline, tables, fences, inline, images, text: prose(copy.text()) };
}

/** @param {string} path @param {ReturnType<typeof snapshot>} expected @param {ReturnType<typeof snapshot>} actual */
function compare(path, expected, actual) {
  for (const key of /** @type {const} */ (['outline', 'tables', 'fences', 'inline', 'images', 'text'])) {
    const left = JSON.stringify(expected[key]);
    const right = JSON.stringify(actual[key]);
    if (left === right) continue;
    let i = 0;
    while (left[i] === right[i]) i++;
    throw Error(`${path}: ${key} differs at ${i}: ${left.slice(i, i + 100)} vs ${right.slice(i, i + 100)}`);
  }
}

for (const path of [...chapters.map(c => c.path), 'quickstart.html', 'print.html']) {
  const expected = snapshot(content(path, true), path, path === 'print.html');
  const page = content(path, false);
  const actual = snapshot(page, path, false);
  compare(path, expected, actual);
  console.log(`${path}: ${actual.outline.length} headings (${actual.outline.filter(h => h.id).length} with IDs), ` +
    `${actual.tables.length} tables, ${actual.fences.length} fences, ${actual.images.length} images`);
  if (path === 'quickstart.html') {
    page('blockquote').remove();
    assert.throws(() => compare(path, expected, snapshot(page, path, false)), /text differs/);
  }
  if (path === 'docs/architecture.html') {
    page('img').first().attr('alt', '');
    assert.throws(() => compare(path, expected, snapshot(page, path, false)), /images differs/);
    page('td').first().remove();
    assert.throws(() => compare(path, expected, snapshot(page, path, false)), /tables differs/);
  }
  if (path === 'print.html') {
    page('#choose-path').replaceWith('<p id="choose-path">Choose your path</p>');
    assert.throws(() => compare(path, expected, snapshot(page, path, false)), /outline differs/);
  }
}

// These two guide-owned surfaces intentionally replace the book copy. Check
// legacy heading destinations and separately pin the reviewed replacement text.
for (const path of ['index.html', '404.html']) {
  const prior = snapshot(content(path, true), path, false);
  const guide = snapshot(content(path, false), path, false);
  const outline = (/** @type {typeof guide} */ page) =>
    page.outline.filter(h => h.id).map(h => [h.level, h.id]);
  assert.deepEqual(outline(guide), outline(prior), path);
  const digest = createHash('sha256').update(guide.text.replaceAll(revision.slice(0, 8), 'HEAD')).digest('hex');
  const reviewed = path === 'index.html' ? '821d4b613915337580a0556d484b5cf1eac4cf8726091e9aba35c1d0c5da9081'
    : '453470bbb06c8fb1e456f50974ea768f7ebfc20276d55abfccd40b502eabc1be';
  console.log(`${path}: ${guide.outline.length} guide headings, ${outline(guide).length} legacy heading IDs, copy ${digest}`);
  assert.equal(digest, reviewed, `${path}: review the guide copy change`);
}
console.log('Current-source parity and dropped heading/prose controls passed');
