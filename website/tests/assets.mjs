import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import legacy from './book-v0.11.0.json' with { type: 'json' };

/** @param {string[]} paths @param {(path:string)=>Buffer} source @param {(path:string)=>Buffer} output */
export function currentAssets(paths, source, output) {
  for (const path of Object.keys(legacy.sha256)) {
    if (path.startsWith('docs/')) assert(paths.includes(path), `Missing legacy asset destination: ${path}`);
  }
  for (const path of paths) assert(output(path).equals(source(path)), `Stale asset: ${path}`);
}

/** @param {(path:string)=>Buffer} read */
export function frozenAssets(read) {
  for (const [path, digest] of Object.entries(legacy.sha256)) {
    assert.equal(createHash('sha256').update(read(path)).digest('hex'), digest, `Frozen asset mismatch: ${path}`);
  }
}

// This optional check reads the historical bundle, never the current site.
if (import.meta.main) {
  const directory = process.argv[2];
  assert(directory, 'Supply the frozen book asset directory');
  frozenAssets(path => readFileSync(join(directory, path)));
  console.log(`Verified ${Object.keys(legacy.sha256).length} frozen asset digests`);
}
