import assert from 'node:assert/strict';

// Review these with the candidate README and migration notes. The Library
// moves independently of engine releases; never derive it from an engine tag.
const candidateLibrary = {
  tag: 'v0.3.1',
  revision: '5fafc77c4fca5fb148edc37a3fcb79693fd873c2',
  content: 'oce:canon1:6178acd87dbc5ff9e5df103dc8b20f95f96630020c857c31c65a3ae3713fd9dc',
};
const baselines = new Map([
  ['0.11.0', '0.10.0'],
  ['0.12.0', '0.11.0'],
  ['0.13.0', '0.12.0'],
  ['0.14.0', '0.13.0'],
]);

/** @param {string} version @param {typeof import('./identity.mjs').edition.promotion} historical
 * @param {typeof candidateLibrary} [libraryPin] */
export function pinsFor(version, historical, libraryPin = candidateLibrary) {
  if (historical) {
    assert.equal(historical.version, version, 'Wrong historical version');
    return historical.pins;
  }
  const upgradeFrom = baselines.get(version);
  assert(upgradeFrom, `Review the upgrade baseline for ${version}`);
  return { upgradeFrom, libraryPin };
}
