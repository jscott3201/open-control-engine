import assert from 'node:assert/strict';
import { edition, observed, proposedTag, qualify } from '../src/identity.mjs';
import { pinsFor } from '../src/pins.mjs';
import snapshot from './promotion-v0.11.0.json' with { type: 'json' };

export function qualifyFixture() {
  const { version } = edition;
  const facts = observed('../..', version);
  qualify(facts, version, snapshot);
  /** @param {Partial<typeof facts>} patch @param {RegExp} reason */
  function gitRefusal(patch, reason) {
    assert.throws(() => qualify({ ...facts, ...patch }, version, snapshot), reason);
  }
  gitRefusal({ revision: '0'.repeat(40) }, /Wrong promotion SHA/);
  gitRefusal({ reviewed: '1'.repeat(40) }, /Wrong reviewed parent/);
  gitRefusal({ tree: '2'.repeat(40) }, /Wrong checkout tree/);
  gitRefusal({ reviewedTree: '3'.repeat(40) }, /Wrong reviewed tree/);
  for (const tag of ['', `commit ${facts.revision}`, facts.tag.replace(facts.revision, '4'.repeat(40))]) {
    gitRefusal({ tag }, /annotated tag/);
  }
  /** @param {Partial<typeof snapshot>} patch @param {RegExp} reason */
  function refuse(patch, reason) {
    assert.throws(() => qualify(facts, version, { ...snapshot, ...patch }), reason);
  }
  /** @param {Partial<typeof snapshot.publication>} patch @param {RegExp} reason */
  function publication(patch, reason) {
    refuse({ publication: { ...snapshot.publication, ...patch } }, reason);
  }
  refuse({ schema: 2 }, /snapshot schema/);
  refuse({ promotion: 1 }, /promotion number/);
  refuse({ base: 'development' }, /promotion base/);
  refuse({ version: '0.12.0' }, /snapshot version/);
  const missing = structuredClone(snapshot);
  Reflect.deleteProperty(missing, 'publication');
  assert.throws(() => qualify(facts, version, missing), /Missing release/);
  publication({ tagName: 'v0.12.0' }, /release tag/);
  publication({ url: snapshot.publication.url + '/other' }, /release URL/);
  publication({ publishedAt: 'not-a-date' }, /publication date/);
  publication({ databaseId: 1 }, /release ID/);
  publication({ isDraft: true }, /draft release/);
  publication({ isPrerelease: true }, /prerelease/);
  refuse({ pins: { ...snapshot.pins, upgradeFrom: version } }, /Unreviewed promotion record/);
  for (const value of ['v1.0.0', '01.2.3', '1.2', '1.2.3-beta']) assert.throws(() => proposedTag(value), /Invalid release version/);
  console.log('Rejected wrong SHA, trees, tag kind and target, schema, base, version, release URL, date, ID, missing/draft/prerelease and edited snapshot');
}

export function independentPins() {
  const changed = {
    tag: 'fixture-only',
    revision: '0'.repeat(40),
    content: `oce:canon1:${'1'.repeat(64)}`,
  };
  const next = pinsFor('0.12.0', null, changed);
  assert.equal(next.upgradeFrom, '0.11.0');
  assert.deepEqual(next.libraryPin, changed);
  const frozen = pinsFor('0.11.0', snapshot, changed);
  assert.equal(frozen.upgradeFrom, '0.10.0');
  assert.equal(frozen.libraryPin.tag, 'v0.3.0');
  assert.equal(frozen.libraryPin.revision, '81ca32f440a6c071e13d487ef089b8a43b5e7ef3');
  assert.equal(frozen.libraryPin.content, 'oce:canon1:2c138913093068ab32184b8f2da806c632adebf2855f88b95882a13ebf6864f9');
  assert.throws(() => pinsFor('0.12.0', snapshot, changed), /Wrong historical version/);
  console.log('Independent pins: candidate 0.12.0 from 0.11.0; historical 0.11.0 from 0.10.0 with frozen Library');
}
