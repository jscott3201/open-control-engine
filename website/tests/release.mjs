// Run from website/ after the clean preview. No public mode, ref updates,
// deployment or writes into the preview. Retain the private scratch evidence.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { edition, observed, proposedTag, qualify } from '../src/identity.mjs';
import { verifyPreview } from '../rustdoc.mjs';
import { checkInstall } from './install.mjs';
import promotion from './promotion-v0.11.0.json' with { type: 'json' };

/** @param {string} cwd @param {string} tool @param {...string} args */
function run(cwd, tool, ...args) {
  execFileSync(tool, args, {
    cwd, stdio: 'inherit',
    env: { ...process.env, ASTRO_TELEMETRY_DISABLED: '1', CHECK_LITERALS: '1', PYTHONDONTWRITEBYTECODE: '1' },
  });
}

function qualifyFixture() {
  assert(edition.promotion);
  const facts = observed('../..');
  qualify(facts, edition.version);
  for (const patch of [{ revision: '0'.repeat(40) }, { reviewed: '1'.repeat(40) },
    { tree: '2'.repeat(40) }, { reviewedTree: '3'.repeat(40) }, { tag: '' },
    { tag: `commit ${facts.revision}` }, { tag: facts.tag.replace(facts.revision, '4'.repeat(40)) },
    { publication: { ...facts.publication, isDraft: true } }, { publication: { ...facts.publication, databaseId: 1 } }]) {
    assert.throws(() => qualify({ ...facts, ...patch }, edition.version), assert.AssertionError);
  }
  const missing = structuredClone(facts);
  Reflect.deleteProperty(missing, 'publication');
  assert.throws(() => qualify(missing, edition.version), /Missing or wrong release/);
  assert.throws(() => qualify(facts, '0.0.0'), /annotated tag/);
  for (const version of ['v1.0.0', '01.2.3', '1.2', '1.2.3-beta']) assert.throws(() => proposedTag(version));
  console.log('Rejected wrong promotion, parent, trees, absent/lightweight/wrong tag, invalid version and missing/draft/wrong release');
}

/** @param {string} root @param {string} preview */
function challenge(root, preview) {
  verifyPreview(root);
  const manifest = join(root, 'preview.json');
  const original = readFileSync(manifest);
  const expected = JSON.parse(original.toString());
  const other = JSON.parse(readFileSync(join(preview, 'preview.json'), 'utf8'));
  assert.equal(other.build.release, 'Unreleased');
  assert.equal(expected.build.renderer, other.build.revision);
  assert.equal(expected.build.revision, promotion.merge);
  assert.notEqual(expected.sha256.guide, other.sha256.guide);
  assert.notEqual(expected.sha256.api, other.sha256.api);
  for (const key of ['libraryPin', 'upgradeFrom', 'checkout', 'dependency', 'renderer', 'promotion']) {
    writeFileSync(manifest, JSON.stringify({ ...expected, build: { ...expected.build, [key]: null } }));
    assert.throws(() => verifyPreview(root), /identity mismatch/);
  }
  writeFileSync(manifest, original);
  for (const path of ['start/install/index.html', 'start/rust/index.html', 'api/oce_api/index.html']) {
    const file = join(root, path);
    const bytes = readFileSync(file);
    copyFileSync(join(preview, path), file);
    assert.throws(() => verifyPreview(root), /Stale preview output/);
    if (path.startsWith('start/')) assert.throws(() => checkInstall(root), /Wrong checkout commands|Wrong dependency pin/);
    writeFileSync(file, bytes);
  }
  verifyPreview(root);
  console.log('Rejected mixed preview/release guide and API, wrong rendered install pins and stale manifest fields');
}

/** @param {string} scratch @param {string} revision */
function detached(scratch, revision) {
  const path = join(scratch, revision);
  run('.', 'git', 'clone', '--local', '--no-tags', '--no-checkout', resolve('..'), path);
  run(path, 'git', 'switch', '--detach', revision);
  return path;
}

/** @param {string} archive */
function rehearse(archive) {
  assert(!edition.promotion);
  verifyPreview('dist');
  const preview = readFileSync('dist/preview.json');
  const manifest = JSON.parse(preview.toString());
  assert.equal(manifest.build.release, 'Unreleased');
  assert.equal(manifest.build.checkout, edition.revision);
  assert.equal(manifest.build.dependency, `rev = "${edition.revision}"`);
  mkdirSync('../_proof', { recursive: true });
  const scratch = mkdtempSync(resolve('../_proof/identity-'));
  console.log(`Rehearsal evidence: ${scratch}`);
  const candidate = detached(scratch, edition.revision);
  run('.', 'node', 'tests/install.mjs', candidate, resolve('..'));
  const historical = detached(scratch, promotion.merge);
  // This tag predates the guide. Supply only tracked renderer inputs from the
  // reviewed head; the old checkout supplies all engine, book and API bytes.
  const renderer = join(historical, '_renderer');
  const files = execFileSync('git', ['ls-files', '-z', '--', '.'], { encoding: 'utf8' }).split('\0').filter(Boolean);
  for (const file of files) {
    const output = join(renderer, file);
    mkdirSync(dirname(output), { recursive: true });
    copyFileSync(file, output);
  }
  run(renderer, 'npm', 'ci', '--offline', '--no-fund', '--no-audit');
  run(renderer, 'node', 'tests/release.mjs', 'fixture', archive, resolve('dist'), resolve('..'));
  for (const file of files) assert(readFileSync(file).equals(readFileSync(join(renderer, file))), file);
  verifyPreview('dist');
  assert(preview.equals(readFileSync('dist/preview.json')));
  console.log('Original preview intact, historical source and current renderer identities checked');
}

console.time('Identity rehearsal');
if (edition.promotion) {
  assert.equal(process.argv[2], 'fixture');
  qualifyFixture();
  run('.', 'npm', 'run', 'build');
  run('.', 'node', 'tests/book-rehearsal.mjs', 'stage', process.argv[3], '_compat');
  renameSync('dist', '_without-assets');
  renameSync('_compat/site', 'dist');
  challenge('dist', process.argv[4]);
  run('.', 'node', 'tests/install.mjs', resolve('..'), process.argv[5]);
  run('.', 'npm', 'test');
  console.log('Historical fixture manifest:', readFileSync('dist/preview.json', 'utf8'));
} else {
  assert(process.argv[2], 'Supply the verified book archive directory');
  rehearse(resolve(process.argv[2]));
}
console.timeEnd('Identity rehearsal');
