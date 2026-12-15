import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';

/** @param {string} cwd @param {...string} args */
function git(cwd, ...args) {
  return execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
}

/** @param {string} version */
export function proposedTag(version) {
  assert(/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version), 'Invalid release version');
  return `v${version}`;
}

// The detached clone has no tag refs. Inspect the parent repository's
// annotated object and the actual checkout's merge parent and tree.
/** @param {string} repository @param {string} version */
export function observed(repository, version) {
  return {
    revision: git('..', 'rev-parse', 'HEAD'),
    tree: git('..', 'rev-parse', 'HEAD^{tree}'),
    reviewed: git('..', 'rev-parse', 'HEAD^2'),
    reviewedTree: git('..', 'rev-parse', 'HEAD^2^{tree}'),
    tag: git(repository, 'for-each-ref', '--format=%(objecttype) %(objectname) %(tag) %(*objecttype) %(*objectname)',
      `refs/tags/${proposedTag(version)}`),
  };
}

// Offline evidence only. Git cannot attest to an existing GitHub
// release or PR base; those fields come from a separately reviewed snapshot.
/** @typedef {typeof import('../tests/promotion-v0.11.0.json')} Snapshot */
/** @param {ReturnType<typeof observed>} facts @param {string} version @param {Snapshot} record */
export function qualify(facts, version, record) {
  const tag = proposedTag(version);
  assert.equal(record?.schema, 1, 'Wrong snapshot schema');
  assert.equal(record.promotion, 1064, 'Wrong promotion number');
  assert.equal(record.base, 'main', 'Wrong promotion base');
  assert.equal(record.version, version, 'Wrong snapshot version');
  const publication = record.publication;
  assert(publication, 'Missing release');
  assert.equal(publication.tagName, tag, 'Wrong release tag');
  assert.equal(publication.url, `https://github.com/jscott3201/open-control-engine/releases/tag/${tag}`, 'Wrong release URL');
  assert.equal(publication.publishedAt, '2026-12-15T00:41:38Z', 'Wrong publication date');
  assert.equal(publication.databaseId, 482502891, 'Wrong release ID');
  assert.equal(publication.isDraft, false, 'Unexpected draft release');
  assert.equal(publication.isPrerelease, false, 'Unexpected prerelease');
  assert.equal(facts.revision, record.merge, 'Wrong promotion SHA');
  assert.equal(facts.reviewed, record.reviewed, 'Wrong reviewed parent');
  assert.equal(facts.tree, record.tree, 'Wrong checkout tree');
  assert.equal(facts.reviewedTree, facts.tree, 'Wrong reviewed tree');
  assert.equal(facts.tag, `tag ${record.tagObject} ${tag} commit ${facts.revision}`, 'Missing or mismatched annotated tag');
  const digest = createHash('sha256').update(JSON.stringify(record, null, 2) + '\n').digest('hex');
  assert.equal(digest, '1b87f6c6794f2e142caa11fe9decf1e304ca30537e64ddfa2ed2e57ce3630dde', 'Unreviewed promotion record');
  return record;
}

const revision = git('..', 'rev-parse', 'HEAD');
const tree = git('..', 'rev-parse', 'HEAD^{tree}');
const version = readFileSync('../Cargo.toml', 'utf8').match(/^\[workspace\.package\]\s+version = "([^"]+)"/m)?.[1];
assert(version && /^[a-f0-9]{40}$/.test(revision), 'Missing source identity');
const proposed = proposedTag(version);
// A normal website build has no release switch, even on an annotated tag.
const rehearsal = basename(process.cwd()) === '_renderer';
const promotion = rehearsal ? qualify(observed('../..', version), version,
  JSON.parse(readFileSync('tests/promotion-v0.11.0.json', 'utf8'))) : null;
if (promotion) {
  assert.equal(readFileSync('../CHANGELOG.md', 'utf8').match(/^## \[(\d+\.\d+\.\d+)\] - /m)?.[1], version);
}
export const edition = {
  revision, tree, version, proposed, promotion,
  renderer: rehearsal ? git('../..', 'rev-parse', 'HEAD') : revision,
  release: promotion ? `Rehearsal ${proposed}` : 'Unreleased',
  checkout: promotion ? `refs/tags/${proposed}` : revision,
  dependency: promotion ? `tag = "${proposed}"` : `rev = "${revision}"`,
};
