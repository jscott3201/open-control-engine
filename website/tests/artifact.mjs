import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { buildRustdoc, integrate, reserveApi, verifyPreview } from '../rustdoc.mjs';

// Compare against this checkout's normal build, including re-export redirects
// and associated items on otherwise public pages. No frozen symbol inventory.
/** @param {string} doc */
function pages(doc) {
  return readdirSync(doc, { recursive: true, encoding: 'utf8' })
    .filter(path => path.startsWith('oce_') && path.endsWith('.html')).sort();
}

verifyPreview('dist');
const root = mkdtempSync('../target/oce-preview-');
try {
  reserveApi(root);
  const doc = join(root, 'api');
  const expected = pages('dist/api');
  const crates = Object.keys(JSON.parse(readFileSync('dist/preview.json', 'utf8')).build.documentedFeatures);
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
    console.log(`${flag}=--document-private-items: ${expected.length} public HTML files identical across ${crates.length} crates`);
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
