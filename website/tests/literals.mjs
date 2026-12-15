import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';

const examples = [
  '[link](../_spec/absent.md) ![image](../_spec/absent.png)',
  '</code><img src="missing"><script>bad()</script><code>',
  '&amp; &#91;historical&#93; `|` **strong** Δ\r\n\t[ref]: ../missing',
  '{{#include ../README.md}}',
  '{{#rustdoc_include ../missing.rs:section}} {{#playground ../missing.rs}}',
];

// Use the actual projection encoder. Exercise these rows inside the staged
// Astro authority page, then remove them before publication or indexing.
export function probe() {
  return execFileSync('python3', ['-B', '-c', `
import json, sys
from render import code
print("\\n\\n| Probe |\\n| --- |")
for value in json.load(sys.stdin):
    print("| " + code(value) + " |")
`], { cwd: '../scripts/authority_claims', input: JSON.stringify(examples), encoding: 'utf8' });
}

/** @param {import('cheerio').CheerioAPI} $ */
export function verifyProbe($) {
  const table = $('.reference table').last();
  assert.equal(table.find('th').text(), 'Probe');
  assert.deepEqual(table.find('td code').map((_, node) => $(node).text()).get(), examples);
  assert.equal(table.find('td *:not(code)').length, 0);
  table.remove();
}
