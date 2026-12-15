import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { basename } from 'node:path';
import record from '../tests/promotion-v0.11.0.json' with { type: 'json' };

/** @param {string} cwd @param {...string} args */
function git(cwd, ...args) {
  return execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
}

/** @param {string} version */
export function proposedTag(version) {
  assert(/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version), 'Invalid release version');
  return `v${version}`;
}

// The reviewed fixture records a past promotion and release, never authority
// to publish. Read the actual annotated object from the parent repository.
/** @param {string} repository */
export function observed(repository) {
  // Independently checked against PR #1064 and release 482502891. Changing
  // the snapshot requires a fresh review, not just internally consistent fields.
  const digest = createHash('sha256').update(readFileSync('tests/promotion-v0.11.0.json')).digest('hex');
  assert.equal(digest, 'a28f95a06d05e0be6e5da64779f6b0f2a9369c80b85c4805fd39c40a8dccb68e', 'Unreviewed promotion record');
  const tag = `refs/tags/${record.publication.tagName}`;
  return {
    revision: git('..', 'rev-parse', 'HEAD'),
    tree: git('..', 'rev-parse', 'HEAD^{tree}'),
    reviewed: git(repository, 'rev-parse', `${record.merge}^2`),
    reviewedTree: git(repository, 'rev-parse', `${record.reviewed}^{tree}`),
    tag: git(repository, 'for-each-ref', '--format=%(objecttype) %(objectname) %(tag) %(*objecttype) %(*objectname)', tag),
    publication: record.publication,
  };
}

/** @param {ReturnType<typeof observed>} facts @param {string} version */
export function qualify(facts, version) {
  const tag = proposedTag(version);
  assert.equal(record.base, 'main');
  assert.equal(facts.revision, record.merge, 'Wrong promotion SHA');
  assert.equal(facts.reviewed, record.reviewed, 'Wrong reviewed parent');
  assert.equal(facts.tree, record.tree, 'Wrong checkout tree');
  assert.equal(facts.reviewedTree, facts.tree, 'Wrong reviewed tree');
  assert.equal(facts.tag, `tag ${record.tagObject} ${tag} commit ${facts.revision}`, 'Missing or mismatched annotated tag');
  assert.deepEqual(facts.publication, record.publication, 'Missing or wrong release');
  assert.equal(facts.publication.tagName, tag);
  assert.equal(facts.publication.url, `https://github.com/jscott3201/open-control-engine/releases/tag/${tag}`);
  assert(!facts.publication.isDraft && !facts.publication.isPrerelease && facts.publication.publishedAt && facts.publication.databaseId);
  return record;
}

const revision = git('..', 'rev-parse', 'HEAD');
const tree = git('..', 'rev-parse', 'HEAD^{tree}');
const version = readFileSync('../Cargo.toml', 'utf8').match(/^\[workspace\.package\]\s+version = "([^"]+)"/m)?.[1];
assert(version && /^[a-f0-9]{40}$/.test(revision), 'Missing source identity');
const proposed = proposedTag(version);
// A normal website build has no release switch, even on an annotated tag.
const rehearsal = basename(process.cwd()) === '_renderer';
const promotion = rehearsal ? qualify(observed('../..'), version) : null;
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
