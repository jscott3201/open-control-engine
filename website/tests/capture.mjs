// Supply a clean release book output and the #1078 live JSONL appendix.
// Emit only after comparing every candidate with the public deployment.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { load } from 'cheerio';

const [directory, appendix] = process.argv.slice(2);
const base = 'https://jscott3201.github.io/open-control-engine/';
const release = 'ae0c91e42f491fc08f2c685111229ed7243a09a3';
const rows = readFileSync(appendix, 'utf8').trim().split('\n').map(line => JSON.parse(line));
const files = readdirSync(directory, { recursive: true, withFileTypes: true })
  .filter(f => f.isFile() && f.name !== '.nojekyll')
  .map(f => `${f.parentPath}/${f.name}`.slice(directory.length + 1)).sort();
assert.deepEqual(files.filter(p => p.endsWith('.html')), rows.map(r => r.path).filter(Boolean).sort());
const paths = ['', ...files];
const targets = new Map();
const assets = new Map();
for (let i = 0; i < paths.length; i += 5) {
  await Promise.all(paths.slice(i, i + 5).map(async path => {
    const response = await fetch(base + path);
    assert.equal(response.status, 200, path);
    const bytes = Buffer.from(await response.arrayBuffer());
    const local = readFileSync(`${directory}/${path || 'index.html'}`);
    if (path && !path.endsWith('.html')) {
      assert(bytes.equals(local), path);
      assets.set(path, createHash('sha256').update(bytes).digest('hex'));
      return;
    }
    /** @param {Buffer} data */
    function inventory(data) {
      const $ = load(data);
      const headings = 'h1,h2,h3,h4,h5,h6';
      return {
        headings: $(headings).map((_, e) => e.attribs.id).get(),
        other: $('[id]').not(headings).map((_, e) => e.attribs.id).get(),
        names: $('a[name]').map((_, e) => e.attribs.name).get(),
      };
    }
    const entry = inventory(bytes);
    assert.deepEqual(entry.headings, rows.find(r => r.path === path).ids, path);
    assert.deepEqual(entry, inventory(local), path);
    targets.set(path, entry);
  }));
}
const chrome = targets.get('').other;
for (const [path, entry] of targets) {
  assert.deepEqual(entry.other, path === 'toc.html' ? [] : chrome);
  entry.other = path === 'toc.html' ? [] : ['chrome'];
}
console.log(JSON.stringify({ release, base, chrome,
  pages: Object.fromEntries([...targets].sort()),
  sha256: Object.fromEntries([...assets].sort()) }, null, 2));
