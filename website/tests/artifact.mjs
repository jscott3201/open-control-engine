import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { load } from 'cheerio';
import { buildRustdoc, documentedFeatures, identity, integrate, reserveApi, verifyPreview } from '../rustdoc.mjs';

// Compare against this checkout's normal build, including re-export redirects
// and associated items on otherwise public pages. No frozen symbol inventory.
/** @param {string} doc */
function pages(doc) {
  return readdirSync(doc, { recursive: true, encoding: 'utf8' })
    .filter(path => path.startsWith('oce_') && path.endsWith('.html')).sort();
}

// Equal bytes alone would also accept three builds missing the same links.
/** @param {string} html */
function checkPointKey(html) {
  const $ = load(html);
  for (const section of ['.item-decl', '.top-doc', '[id="variant.Connector"]', '[id="method.from_connector"]']) {
    assert($(`${section} a[href="../oce_model/struct.ConnectorId.html"]`).length,
      `PointKey must link to ConnectorId locally in ${section}`);
  }
}

verifyPreview('dist');
const model = { name: 'oce-model', root: true, features: ['alloc', 'default', 'std'] };
const semantics = { name: 'oce-semantics', root: true, features: [] };
const dependency = { ...model, root: false, features: ['alloc', 'std'] };
const consumer = [semantics, dependency];
assert.deepEqual(documentedFeatures([[model], consumer])['oce-model'], model.features);
assert.throws(() => documentedFeatures([consumer, [model]]), /oce-model in an earlier wave/);
assert.throws(() => documentedFeatures([[model, ...consumer]]), /oce-model in an earlier wave/);
assert.throws(() => documentedFeatures([[{ ...model, features: ['alloc'] }], consumer]),
  /oce-model documentation lacks feature std/);
console.log('Rejected reversed and same-wave dependencies and missing documented features');
const pointKey = readFileSync('dist/api/oce_semantics/enum.PointKey.html', 'utf8');
checkPointKey(pointKey);
assert.throws(() => checkPointKey(pointKey.replace('../oce_model/struct.ConnectorId.html', '#')),
  /PointKey must link/);
// Challenge metadata generation outside the CI wrapper. Comparing two
// identities alone would miss an equally malformed duplicate marker in both.
const build = JSON.parse(readFileSync('dist/preview.json', 'utf8')).build;
const color = process.env.CARGO_TERM_COLOR;
try {
  process.env.CARGO_TERM_COLOR = 'always';
  const forced = identity();
  for (const key of /** @type {const} */ (['hostFeatures', 'documentedFeatures'])) {
    assert.deepEqual(forced[key], build[key]);
    for (const [crate, names] of Object.entries(forced[key])) {
      const defaults = key === 'hostFeatures' ? ['alloc', 'std'] : ['alloc', 'default', 'std'];
      assert.deepEqual(names, ['oce-blocks', 'oce-expr', 'oce-graph', 'oce-model'].includes(crate) ? defaults : [], crate);
    }
  }
  console.log('Forced Cargo color: manifest host and documented feature names exact across all nine crates');
} finally {
  if (color === undefined) delete process.env.CARGO_TERM_COLOR;
  else process.env.CARGO_TERM_COLOR = color;
}
const root = mkdtempSync('../target/oce-preview-');
try {
  reserveApi(root);
  const doc = join(root, 'api');
  const expected = pages('dist/api');
  const crates = Object.keys(build.documentedFeatures);
  for (const crate of crates) assert(expected.includes(`${crate.replace('-', '_')}/index.html`), crate);
  for (const flag of ['RUSTDOCFLAGS', 'CARGO_ENCODED_RUSTDOCFLAGS']) {
    const env = { ...process.env };
    delete env.RUSTDOCFLAGS;
    delete env.CARGO_ENCODED_RUSTDOCFLAGS;
    env[flag] = '--document-private-items';
    buildRustdoc(root, env);
    assert.deepEqual(pages(doc), expected, `${flag} changed the public page set`);
    for (const path of expected) {
      assert(readFileSync(join(doc, path)).equals(readFileSync(join('dist/api', path))), `${flag}: ${path}`);
    }
    console.log(`Sanitized inherited ${flag}=--document-private-items: ${expected.length} public HTML files identical across ${crates.length} crates`);
    rmSync(doc, { recursive: true });
  }
  mkdirSync(join(doc, 'oce_graph'), { recursive: true });
  cpSync('dist/api/crates.js', join(doc, 'crates.js'));
  writeFileSync(join(doc, 'oce_graph/index.html'), '<main><span title="Restricted Visibility">🔒</span></main>');
  assert.throws(() => reserveApi(root), /collision/);
  assert.throws(() => integrate(doc), /Restricted item in oce_graph/);
  rmSync(doc, { recursive: true });
  cpSync('dist', root, { recursive: true });
  const manifest = join(root, 'preview.json');
  const original = readFileSync(manifest, 'utf8');
  const record = JSON.parse(original);
  const check = () => verifyPreview(root);
  for (const patch of [{ revision: '0'.repeat(40) }, { features: 'all' }, { surface: 'private' },
    { documentedFeatures: record.build.hostFeatures },
    { version: '0.0.0' }, { rustdoc: 'another toolchain' }]) {
    writeFileSync(manifest, JSON.stringify({ ...record, build: { ...record.build, ...patch } }));
    assert.throws(check, /identity mismatch/);
  }
  writeFileSync(manifest, original);
  const asset = join(doc, 'search.index/root.js');
  const search = readFileSync(asset);
  rmSync(asset);
  assert.throws(check, /Stale preview output/);
  writeFileSync(asset, search);
  writeFileSync(join(doc, 'oce_api/struct.Engine.html'), 'old signatures');
  assert.throws(check, /Stale preview output/);
  cpSync('dist/api/oce_api/struct.Engine.html', join(doc, 'oce_api/struct.Engine.html'));
  writeFileSync(join(root, 'explore/api/index.html'), 'another guide');
  assert.throws(check, /Stale preview output/);
  console.log('Matched preview; rejected collisions, restricted item, mismatched identities, missing search, stale API and guide');
} finally {
  rmSync(root, { recursive: true, force: true });
}
