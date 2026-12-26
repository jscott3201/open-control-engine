import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { findPackageJSON } from 'node:module';

// domutils-compat is needed while one of these asks for domutils 3, each as the one before
// it finds it. svgo is left out: it brings its own css-select and passes its own adapter.
const names = ['cheerio', 'cheerio-select', 'css-select'];
const readme = '(website/README.md, "Dependency overrides")';
/** @typedef {{ name: string, version: string, dependencies?: Record<string, string> }} Manifest */

/** @param {Manifest[]} manifests */
function checkDomutilsCompat(manifests) {
  const found = manifests.map(({ name, version }) => `${name} ${version}`);
  const missing = names[manifests.length];
  assert(!missing, `${found.at(-1)} no longer depends on ${missing}: ` +
    `check whether to remove website/domutils-compat ${readme}`);
  assert(manifests.some(({ dependencies }) => /^[~^]?3\./.test(dependencies?.domutils ?? '')),
    `${found.join(', ')} no longer ask for domutils 3: remove website/domutils-compat ${readme}`);
}

/** @type {Manifest[]} */
const installed = [];
let from = import.meta.filename;
for (const name of names) {
  const parent = installed.at(-1);
  if (parent && !parent.dependencies?.[name]) break;
  from = /** @type {string} */ (findPackageJSON(name, from));
  installed.push(JSON.parse(readFileSync(from, 'utf8')));
}
checkDomutilsCompat(installed);

/** @param {string[]} ranges */
const asking = (...ranges) => ranges.map((domutils, i) =>
  ({ name: names[i] ?? '', version: '0.0.0', dependencies: { domutils } }));
checkDomutilsCompat(asking('^3.2.2', '^4.1.2', '^4.0.2'));
checkDomutilsCompat(asking('^4.1.2', '^3.0.1', '^4.0.2'));
checkDomutilsCompat(asking('^4.1.2', '^4.1.2', '^3.0.1'));
assert.throws(() => checkDomutilsCompat(asking('^4.1.2', '^4.1.2', '^4.0.2')),
  /cheerio-select 0\.0\.0, .* no longer ask for domutils 3: remove website\/domutils-compat/);
assert.throws(() => checkDomutilsCompat(asking('^4.1.2')),
  /cheerio 0\.0\.0 no longer depends on cheerio-select: check whether to remove/);
console.log('domutils-compat still needed; refused once cheerio and its selectors all accept domutils 4');
