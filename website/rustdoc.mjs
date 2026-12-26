import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { requireCleanCheckout } from './assemble.mjs';
import { base, libraryPin, release, revision, upgradeFrom, version } from './src/guide.mjs';
import { edition } from './src/identity.mjs';

// Reviewed normal workspace dependencies, not additional host entry points.
// Rustdoc links to a local dependency only if its output directory exists.
// Cargo clears each crate's directory as its job starts, so finish dependency
// docs first. Only independent crates can share a wave.
const waves = [
  ['oce-diag', 'oce-model'],
  ['oce-blocks', 'oce-expr', 'oce-semantics'],
  ['oce-cxf', 'oce-graph', 'oce-validate'],
  ['oce-api'],
];
const packages = waves.flat().sort();
const selections = waves.map(wave => wave.flatMap(name => ['-p', name]));
const crateNames = packages.map(name => name.replace('-', '_'));
const manifest = 'preview.json';
/** @param {string} tool @param {...string} args */
function run(tool, ...args) {
  return execFileSync(tool, args, { cwd: '..', encoding: 'utf8' }).trim();
}

/** @param {string} path */
function sha(path) {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

/** @param {string[]} args */
function workspaceTree(args) {
  // An inherited color policy can put ANSI escapes around Cargo's (*) marker.
  const tree = run('cargo', 'tree', '--color', 'never', '--locked', ...args, '-e', 'normal', '--prefix', 'depth', '--format', '{p}|{f}');
  return tree.split('\n').filter(line => /^\d+oce-/.test(line)).map(line => {
    const [id, v] = line.split(' ');
    assert.equal(v, `v${version}`);
    const features = line.split('|')[1].replace(/ \(\*\)$/, '').split(',').filter(Boolean);
    return { name: id.replace(/^\d+/, ''), root: id.startsWith('0'), features };
  });
}

/** @param {ReturnType<typeof workspaceTree>[]} trees */
export function documentedFeatures(trees) {
  /** @type {Record<string, string[]>} */
  const rendered = {};
  for (const tree of trees) {
    // Check the entire wave before admitting any of its roots.
    for (const { name, root, features } of tree) {
      if (root) continue;
      assert(rendered[name], `Document ${name} in an earlier wave`);
      for (const feature of features) {
        assert(rendered[name].includes(feature), `${name} documentation lacks feature ${feature}`);
      }
    }
    for (const { name, root, features } of tree) {
      if (root) rendered[name] = features;
    }
  }
  return rendered;
}

function referenceFeatures() {
  const trees = selections.map(workspaceTree);
  const documented = documentedFeatures(trees);
  const host = Object.fromEntries(workspaceTree(['-p', 'oce-api']).map(row => [row.name, row.features]));
  for (const features of [host, documented]) {
    assert.deepEqual(Object.keys(features).sort(), packages, 'Review workspace documentation closure');
  }
  return { hostFeatures: host, documentedFeatures: documented };
}

export function identity() {
  requireCleanCheckout('..', revision);
  const pin = readFileSync('../rust-toolchain.toml', 'utf8').match(/^channel = "([^"]+)"/m)?.[1];
  const rustdoc = run('rustdoc', '--version');
  const rustc = run('rustc', '--version');
  for (const tool of [rustdoc, rustc]) assert.equal(tool.split(' ')[1], pin);
  return {
    ...edition, base, libraryPin, upgradeFrom,
    astro: JSON.parse(readFileSync('node_modules/astro/package.json', 'utf8')).version,
    starlight: JSON.parse(readFileSync('node_modules/@astrojs/starlight/package.json', 'utf8')).version,
    rustdoc, rustc, cargo: run('cargo', '--version'), node: process.version,
    locks: { cargo: sha('../Cargo.lock'), npm: sha('package-lock.json') },
    surface: 'public', entry: 'oce-api', features: 'default',
    ...referenceFeatures(),
  };
}

/** @param {string} root */
export function outputs(root) {
  const files = readdirSync(root, { recursive: true, encoding: 'utf8', withFileTypes: true });
  const hashes = { guide: createHash('sha256'), api: createHash('sha256') };
  const paths = [];
  for (const file of files) {
    if (file.isDirectory()) continue;
    assert(file.isFile(), `Unexpected output: ${file.name}`);
    const path = relative(root, join(file.parentPath, file.name));
    if (path !== manifest) paths.push(path);
  }
  for (const path of paths.sort()) {
    hashes[path.startsWith('api/') ? 'api' : 'guide'].update(`${path}\0${sha(join(root, path))}\n`);
  }
  return { guide: hashes.guide.digest('hex'), api: hashes.api.digest('hex') };
}

/** @param {string} root */
export function verifyPreview(root) {
  const record = JSON.parse(readFileSync(join(root, manifest), 'utf8'));
  assert.deepEqual(record.build, identity(), 'Preview identity mismatch');
  assert.deepEqual(record.sha256, outputs(root), 'Stale preview output');
}

/** @param {string} root */
export function reserveApi(root) {
  for (const path of ['api', manifest]) assert(!existsSync(join(root, path)), `Output collision: ${path}`);
}

/** @param {string} doc */
export function integrate(doc) {
  const crates = readFileSync(join(doc, 'crates.js'), 'utf8').split(' = ')[1].split(';')[0];
  assert.deepEqual(JSON.parse(crates), crateNames);
  for (const file of readdirSync(doc, { recursive: true, encoding: 'utf8' })) {
    if (!file.endsWith('.html')) continue;
    const path = join(doc, file);
    let html = readFileSync(path, 'utf8');
    if (html.includes('<title>Redirection</title>')) continue;
    // Private modules may legitimately contain redirects for re-exports.
    // Inspect rustdoc's visibility labels, never paths or source text.
    if (file.startsWith('oce_')) {
      assert(!html.includes('title="Restricted Visibility"'), `Restricted item in ${file}`);
    }
    const host = /^(src\/)?oce_api\//.test(file);
    const label = host ? 'Host API: oce-api · other crates are supporting definitions'
      : 'Supporting reference · host API: oce-api only';
    const banner = `<nav class="guide-return" aria-label="Open Control Engine" data-revision="${revision}"
      style="padding:.6rem .8rem;margin:.5rem 0 1rem;border-left:4px solid var(--main-color);background:var(--sidebar-background-color);font-size:.95rem">
      <a style="color:inherit;text-decoration:underline;font-weight:bold" href="${base}explore/api/">← Back to the guide</a>
      · ${label} · ${release} · ${revision.slice(0, 8)}</nav>`;
    assert(html.includes('<main>'), file);
    // Rustdoc suppresses the input outline, leaving only a faint border.
    // Keep the source pane's ring inside its horizontal scroll viewport.
    html = html.replace('</head>', `<style>
      .rustdoc :is(.search-input, .guide-return a, .search-results a, #search-button a, a.src):focus-visible {
        outline: 2px solid var(--main-color); outline-offset: 2px;
      }
      .rustdoc .example-wrap[tabindex]:focus-visible {
        outline: 2px solid var(--main-color); outline-offset: -2px;
      }
    </style></head>`).replace('<main>', `<main>${banner}`);
    if (file.startsWith('src/')) {
      html = html.replace('<div class="example-wrap digits-',
        '<div tabindex="0" role="region" aria-label="Rust source" style="overflow-x:auto" class="example-wrap digits-');
    }
    if (file === 'help.html' || file === 'settings.html') {
      html = html.replaceAll('href="./index.html"', 'href="./oce_api/index.html"')
        .replace('href="javascript:void(0)" onclick="history.back();"', 'href="./oce_api/index.html"');
    }
    // Rustdoc references optional downstream implementors even when none
    // were emitted. Preserve every script that actually has a payload.
    html = html.replace(/<script src="(?:\.\.\/)+(trait\.impl\/[^"]+\.js)" async><\/script>/g,
      (tag, src) => existsSync(join(doc, src)) ? tag : '');
    writeFileSync(path, html);
  }
}

/** @param {string} out @param {NodeJS.ProcessEnv} env */
export function buildRustdoc(out, env) {
  reserveApi(out);
  mkdirSync('../target', { recursive: true });
  const target = mkdtempSync(resolve('../target/public-api-'));
  try {
    for (const args of selections) {
      execFileSync('cargo', ['doc', '--locked', '--lib', '--no-deps', ...args, '--target-dir', target], {
        cwd: '..', stdio: 'inherit',
        env: { ...env, CARGO_ENCODED_RUSTDOCFLAGS: '-Dwarnings', RUSTDOCFLAGS: '-Dwarnings' },
      });
    }
    const doc = join(target, 'doc');
    rmSync(join(doc, '.lock'), { force: true });
    integrate(doc);
    reserveApi(out);
    renameSync(doc, join(out, 'api'));
  } finally {
    rmSync(target, { recursive: true, force: true });
  }
}

/** @returns {import('astro').AstroIntegration} */
export function publicApi() {
  return { name: 'public-api', hooks: {
    'astro:build:done': ({ dir, logger }) => {
      const out = fileURLToPath(dir);
      const build = identity();
      assert(existsSync(join(out, 'pagefind/pagefind.js')), 'Index the guide before adding rustdoc');
      buildRustdoc(out, process.env);
      const sha256 = outputs(out);
      requireCleanCheckout('..', revision);
      writeFileSync(join(out, manifest), JSON.stringify({ build, sha256 }, null, 2) + '\n', { flag: 'wx' });
      logger.info(`${release} ${revision} · public oce-api SHA-256 ${sha256.api}`);
    },
  } };
}
