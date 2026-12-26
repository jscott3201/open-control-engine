import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { load } from 'cheerio';
import { assets, chapters } from './src/chapters.mjs';
import { base, origin, revision } from './src/guide.mjs';
import legacy from './tests/book-v0.11.0.json' with { type: 'json' };
import { verifyProbe } from './tests/literals.mjs';

export const fontLicence = '_astro/IBM-Plex-LICENSE.txt';

/** @param {string} root @param {string} expected */
export function requireCleanCheckout(root, expected) {
  const options = { cwd: root, encoding: /** @type {const} */ ('utf8') };
  const changes = execFileSync('git', ['status', '--porcelain=v1', '--untracked-files=all'], options);
  if (changes) throw Error(`Production preview requires a clean checkout. Use npm run dev for edits.\n${changes}`);
  assert.equal(execFileSync('git', ['rev-parse', 'HEAD'], options).trim(), expected, 'Preview HEAD changed');
}

function corpusDigest() {
  return execFileSync('python3', ['-B', '-c', `
import sys
sys.path.insert(0, 'scripts/docs')
from check_integrity import corpus_manifest, repository_root
print(corpus_manifest(repository_root())[1])
`], { cwd: '..', encoding: 'utf8' }).trim();
}

/** @returns {import('astro').AstroIntegration} */
export function engineeringFiles() {
  let before = '';
  return {
    name: 'engineering-files',
    hooks: {
      'astro:config:setup': ({ command }) => {
        if (command === 'build') requireCleanCheckout('..', revision);
      },
      'astro:build:start': () => { before = corpusDigest(); },
      'astro:build:done': options => {
        assemble(options);
        assert.equal(corpusDigest(), before, 'Engineering source bytes changed during build');
        requireCleanCheckout('..', revision);
        options.logger.info(`Verified docs source SHA-256: ${before}`);
      },
    },
  };
}

/** @param {string} file */
function reserve(file) {
  assert(!existsSync(file), `Output collision: ${file}`);
  mkdirSync(dirname(file), { recursive: true });
}

// Astro's guide uses directory routes. Finish file routes before Starlight
// discovers documents for Pagefind, so search never sees a staging URL.
/** @param {{dir:URL}} options */
function assemble({ dir }) {
  const out = fileURLToPath(dir);
  for (const asset of assets) {
    const target = join(out, asset);
    reserve(target);
    copyFileSync(`../${asset}`, target);
  }
  // Astro writes the fonts to _astro/. Serve their licence beside them.
  const licence = join(out, fontLicence);
  reserve(licence);
  copyFileSync('src/theme/fonts/LICENSE.txt', licence);
  const paths = [...chapters.map(c => c.path), 'quickstart.html', 'print.html', 'toc.html'];
  for (const path of [...paths, 'index.html', '404.html']) {
    const target = join(out, path);
    const staged = paths.includes(path);
    const input = staged ? join(out, 'reference', path.replaceAll('/', '-'), 'index.html') : target;
    const $ = load(readFileSync(input, 'utf8'));
    if (process.env.CHECK_LITERALS && path === 'docs/authority-claims.html') verifyProbe($);
    if (process.env.CHECK_LITERALS && path === 'print.html') {
      const section = $('#authority-claims-and-supersession').closest('section');
      assert.equal(section.find('table').last().find('th').text(), 'Probe');
      section.find('table').last().remove();
    }
    if (staged || path === '404.html') {
      const url = origin + base + path;
      $('link[rel=canonical]').attr('href', url);
      $('meta[property="og:url"]').attr('content', url);
    }
    if (staged) {
      reserve(target);
      unlinkSync(input);
      rmdirSync(dirname(input));
    }
    const id = path === 'index.html' ? 'oce-title' : path === '404.html' ? 'document-not-found-404'
      : path === 'quickstart.html' ? 'embed-the-engine' : $('div.reference').attr('data-title-id');
    if (id) {
      $('h1').attr('id', id).wrapInner('<span id="_top" tabindex="-1"></span>');
    }
    // Old UI bookmarks land at the start of the new document, without
    // shipping the old interactive chrome or its scripts.
    if (path !== 'toc.html') {
      for (const id of legacy.chrome) $('main').prepend($('<span>').attr('id', id));
    }
    writeFileSync(target, $.html().replaceAll('\r', '&#13;'));
  }
}
