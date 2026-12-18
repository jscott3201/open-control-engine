import assert from 'node:assert/strict';

// Review these with the candidate README and migration notes. The Library
// moves independently of engine releases; never derive it from an engine tag.
const candidateLibrary = {
  tag: 'v0.3.0',
  revision: '81ca32f440a6c071e13d487ef089b8a43b5e7ef3',
  content: 'oce:canon1:2c138913093068ab32184b8f2da806c632adebf2855f88b95882a13ebf6864f9',
};
const baselines = new Map([
  ['0.11.0', '0.10.0'],
  ['0.12.0', '0.11.0'],
  ['0.13.0', '0.12.0'],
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
