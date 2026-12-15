import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { integrate, reserveApi, verifyPreview } from '../rustdoc.mjs';

verifyPreview('dist');
const root = mkdtempSync(join(tmpdir(), 'oce-preview-'));
try {
  reserveApi(root);
  const doc = join(root, 'api');
  mkdirSync(join(doc, 'oce_api/frame'), { recursive: true });
  writeFileSync(join(doc, 'oce_api/frame/index.html'), 'private');
  assert.throws(() => reserveApi(root), /collision/);
  assert.throws(() => integrate(doc), /Private module/);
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
  console.log('Matched preview; rejected collisions, private module, mismatched identities, missing search, stale API and guide');
} finally {
  rmSync(root, { recursive: true, force: true });
}
