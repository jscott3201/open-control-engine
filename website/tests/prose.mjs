import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { load } from 'cheerio';
import { promotion, revision, version } from '../src/guide.mjs';

const tag = promotion?.publication.tagName;
const checkout = tag ? 'the annotated release tag.' : 'this preview commit. Local commits may not be available on GitHub.';
const target = tag ? `the local ${tag} rehearsal at` : 'unreleased commit';
const label = `${tag ? `Rehearsal ${tag}` : 'Unreleased'} · ${revision}`;

/** @param {string} install @param {string} scope */
function verify(install, scope) {
  const page = load(install);
  const text = page('main').text().replace(/\s+/g, ' ');
  assert(text.includes(`Use a POSIX shell at the root of a checkout containing ${checkout}`), 'Wrong checkout prose');
  assert(text.includes(`The last line should print ${revision}.`), 'Wrong expected SHA');
  assert(text.includes(`Expect oce ${version}.`), 'Wrong CLI version');
  const limits = load(scope);
  assert(limits('main').text().replace(/\s+/g, ' ').includes(`These guides target ${target} ${revision}.`), 'Wrong scope target');
  assert.equal(limits('.print-identity').text().trim(), label, 'Wrong scope label');
  assert.equal(limits('.guide-end a[href$="/explore/scope/"]').text(), label, 'Wrong scope footer');
}

/** @param {string} root */
export function checkProse(root) {
  const install = readFileSync(join(root, 'start/install/index.html'), 'utf8');
  const scope = readFileSync(join(root, 'explore/scope/index.html'), 'utf8');
  verify(install, scope);
  const limits = load(scope)('main').text().replace(/\s+/g, ' ');
  const library = load(readFileSync(join(root, 'explore/library/index.html')))('main').text().replace(/\s+/g, ' ');
  const api = load(readFileSync(join(root, 'explore/api/index.html')))('main').text().replace(/\s+/g, ' ');
  if (promotion) {
    assert(api.includes('mirrors the full inventory. A device filter is refused.'));
    assert(limits.includes('inventory and frame methods and supply site mappings'));
    assert(library.includes('This version has no offline binding command.'));
  } else {
    assert(api.includes('Inspect semantic_interface() for ordered evidence and compare the CLI views.'));
    assert(limits.includes('inventory reports and offline binding decisions'));
    assert(limits.includes('migration checklist for models that no longer load'));
    assert(library.includes('plan lifetime and revalidation before reusing'));
  }
  assert.throws(() => verify(install.replace(checkout, 'another checkout'), scope), /Wrong checkout prose/);
  assert.throws(() => verify(install.replaceAll(revision, 'wrong'), scope), /Wrong expected SHA/);
  assert.throws(() => verify(install.replace(`oce ${version}`, 'oce wrong'), scope), /Wrong CLI version/);
  assert.throws(() => verify(install, scope.replace(target, 'another target')), /Wrong scope target/);
  const print = load(scope);
  print('.print-identity').text('wrong');
  assert.throws(() => verify(install, print.html()), /Wrong scope label/);
  const footer = load(scope);
  footer('.guide-end a[href$="/explore/scope/"]').text('wrong');
  assert.throws(() => verify(install, footer.html()), /Wrong scope footer/);
  console.log(`Rendered ${label}: CLI version, checkout prose, scope and mismatch controls passed`);
}
