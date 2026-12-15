// Assert the rendered blocks independently of the strings used by the MDX.
// Run only known arguments, never execute HTML as shell input.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { load } from 'cheerio';
import { promotion, quickstart, repository, revision, sequence, vectors, version } from '../src/guide.mjs';
import { verifyPreview } from '../rustdoc.mjs';

const tag = promotion?.publication.tagName;
const ref = tag ? `refs/tags/${tag}` : revision;
const selector = tag ? `tag = "${tag}"` : `rev = "${revision}"`;
const dependency = `[dependencies]\noce-api = { git = "${repository}", ${selector} }`;

/** @param {string} root */
export function checkInstall(root) {
  /** @param {string} slug */
  function blocks(slug) {
    const $ = load(readFileSync(join(root, 'start', slug, 'index.html')));
    return $('main pre code').toArray().map(e => $(e).find('.ec-line .code').toArray().map(line => $(line).text()).join('\n'));
  }
  const install = blocks('install');
  assert.deepEqual(install, [`git switch --detach ${ref}\ngit rev-parse HEAD`, 'cargo build --locked -p oce-cli\ntarget/debug/oce --version'], 'Wrong checkout commands');
  const rust = blocks('rust');
  assert.equal(rust.length, 3);
  assert.equal(rust[0], 'cargo run --locked -p oce-api --example quickstart');
  assert.equal(rust[2], dependency, 'Wrong dependency pin');
  assert.deepEqual(blocks('sequence'), [`target/debug/oce check ${sequence}`,
    `target/debug/oce verify \\\n${vectors} \\\n--subject ${sequence}`, 'target/debug/oce check econ_enable.oce']);
  return rust[2];
}

/** @param {string} checkout @param {string} local */
function exercise(checkout, local) {
  verifyPreview('dist');
  const rendered = checkInstall('dist');
  const cwd = resolve(checkout);
  const env = { ...process.env, CARGO_TARGET_DIR: join(cwd, 'target') };
  /** @param {string} tool @param {...string} args */
  function run(tool, ...args) {
    return execFileSync(tool, args, { cwd, env, encoding: 'utf8' }).trim();
  }
  assert.equal(run('git', 'rev-parse', 'HEAD'), revision);
  const expectedTree = promotion?.tree ?? run('git', '-C', local, 'rev-parse', `${revision}^{tree}`);
  assert.equal(run('git', 'rev-parse', 'HEAD^{tree}'), expectedTree, 'Unexpected detached checkout tree');
  assert.equal(run('git', 'status', '--porcelain'), '');
  assert.equal(spawnSync('git', ['symbolic-ref', '-q', 'HEAD'], { cwd }).status, 1);
  assert.equal(run('git', '-C', local, 'rev-parse', `${ref}^{commit}`), revision);
  run('cargo', 'build', '--locked', '-p', 'oce-cli');
  const cli = 'target/debug/oce';
  assert.equal(run(cli, '--version'), `oce ${version}`);
  const check = run(cli, 'check', sequence);
  assert(JSON.parse(check).ok && JSON.parse(check).block_count === 2);
  const { body } = JSON.parse(run(cli, 'verify', vectors, '--subject', sequence));
  assert.equal(body.status, 'pass');
  assert.equal(body.scenarios.length, 2);
  for (const [i, scenario] of body.scenarios.entries()) {
    assert.equal(scenario.name, ['warm_outside_air', 'cool_outside_air'][i]);
    assert.equal(scenario.frames.executed, 11);
    assert.equal(scenario.instants.passed, 11);
  }
  const missing = spawnSync(cli, ['check', 'econ_enable.oce'], { cwd, encoding: 'utf8' });
  assert.equal(missing.status, 2);
  const refusal = JSON.parse(missing.stdout);
  assert.equal(refusal.ok, false);
  assert.equal(refusal.errors[0].code, 'not-found');
  assert.equal(run(cli, 'check', sequence), check);
  console.log(`Detached ${revision}: oce ${version}, both 11-frame cases, exit 2 not-found and recovery passed`);
  const expected = run('cargo', 'run', '--locked', '-p', 'oce-api', '--example', 'quickstart');
  const lines = expected.split('\n');
  assert.equal(lines.length, 5);
  for (const [i, line] of lines.entries()) {
    assert(line.startsWith(`frame ${i + 1} at ${i}: `));
    assert(line.includes(`.oa_temperature_delta", Real(${6 - i}.0)`));
  }
  const consumer = join(cwd, '_consumer');
  mkdirSync(join(consumer, 'src'), { recursive: true });
  const manifest = join(consumer, 'Cargo.toml');
  writeFileSync(manifest, `[package]\nname = "host-example"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n${rendered.replace(repository, pathToFileURL(local).href)}\n`, { flag: 'wx' });
  writeFileSync(join(consumer, 'src/main.rs'), readFileSync(join(cwd, quickstart)), { flag: 'wx' });
  run('cargo', 'generate-lockfile', '--manifest-path', manifest);
  const lock = readFileSync(join(consumer, 'Cargo.lock'), 'utf8');
  assert(lock.includes(`name = "oce-api"\nversion = "${version}"\nsource = "git+${pathToFileURL(local).href}?${tag ? `tag=${tag}` : `rev=${revision}`}#${revision}"`));
  assert.equal(run('cargo', 'run', '--locked', '--manifest-path', manifest), expected);
  console.log(`Standalone ${selector} resolved to ${revision}; Quickstart and consumer matched all five frames`);
}

if (import.meta.main) exercise(process.argv[2], process.argv[3]);
