import assert from 'node:assert/strict';
import { repository, source } from '../src/guide.mjs';

// Historical references in the canonical Markdown, not generated source links.
const historical = '2a2def117c087f0749ab2d3f5c742821af2679a7';
const citations = new Map([
  ['docs/index.html', [`${historical}/docs/design/aligned-grid-steps.md`, `${historical}/docs/design/trend-gaps.md`]],
  ['docs/design/commissioning.html', ['development/docs/design/aligned-grid-steps.md', 'development/docs/design/trend-gaps.md']],
  ['docs/design/funnel-window-time.html', ['development/docs/design/aligned-grid-steps.md']],
]);

/** @param {string} file @param {URL} url @param {string} [citation] */
export function checkExternal(file, url, citation) {
  assert.equal(url.protocol, 'https:', `${file}: ${url.href}`);
  if (citation) {
    assert(file === citation || file === 'print.html', `Misplaced citation: ${file}`);
    assert(citations.get(citation)?.some(ref => url.href === `${repository}/blob/${ref}`),
      `Unreviewed citation: ${url.href}`);
  } else if (url.href.startsWith(`${repository}/blob/`) || url.href.startsWith(`${repository}/tree/`)) {
    assert(url.href.startsWith(source), `Unpinned source: ${url.href}`);
  }
}
