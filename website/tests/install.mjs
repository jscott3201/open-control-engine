// Assert the rendered blocks independently of the strings used by the MDX.
// Run only known arguments, never execute HTML as shell input.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { load } from 'cheerio';
import { promotion, quickstart, repository, revision, sequence, vectors, version } from '../src/guide.mjs';
import { verifyPreview } from '../rustdoc.mjs';

const tag = promotion?.publication.tagName;
const ref = tag ? `refs/tags/${tag}` : revision;
const selector = tag ? `tag = "${tag}"` : `rev = "${revision}"`;
const samples = 'time,TOut,TOutCut\n0,300,295\n60,294.5,295\n120,293,295\n180,294.5,295\n240,296,295\n';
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
  assert.deepEqual(blocks('workflow'), [
    `sequence=${sequence}
work=$(mktemp -d)
sed 's/^param dTHys : Real = 1$/param dTHys : Real = 3/' "$sequence" > "$work/wide.oce"
target/debug/oce validate "$work/wide.oce"
target/debug/oce check "$work/wide.oce"`,
    `target/debug/oce emit "$work/wide.oce" -o "$work/wide.jsonld"
target/debug/oce import "$work/wide.jsonld" -o "$work/back.oce"
target/debug/oce validate "$work/back.oce"
target/debug/oce check "$work/back.oce"`,
    `for model in "$sequence" "$work/back.oce"; do
  target/debug/oce replay "$model" - --retain-inputs <<'CSV'
${samples}CSV
done`,
  ], 'Wrong workflow commands');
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
  const work = mkdtempSync(join(env.CARGO_TARGET_DIR, 'guide-'));
  const wide = join(work, 'wide.oce');
  const cxf = join(work, 'wide.jsonld');
  const back = join(work, 'back.oce');
  const original = readFileSync(join(cwd, sequence), 'utf8');
  writeFileSync(wide, original.replace(/^param dTHys : Real = 1$/m, 'param dTHys : Real = 3'), { flag: 'wx' });
  run(cli, 'validate', wide);
  run(cli, 'emit', wide, '-o', cxf);
  run(cli, 'import', cxf, '-o', back);
  run(cli, 'validate', back);
  const variant = JSON.parse(run(cli, 'check', wide)).content_id;
  assert.notEqual(variant, JSON.parse(check).content_id);
  assert.equal(JSON.parse(run(cli, 'check', back)).content_id, variant);
  for (const model of [sequence, back]) {
    const { trace } = JSON.parse(execFileSync(cli, ['replay', model, '-', '--retain-inputs'],
      { cwd, input: samples, encoding: 'utf8' }));
    assert.deepEqual(trace.status, [0, 0, 0, 0, 0]);
    assert.deepEqual(trace.outputs[0].values, [false, false, model === sequence, model === sequence, false]);
  }
  console.log('Threshold variant: CXF round trip and both five-frame replays passed');
  if (!promotion) {
    const { counts } = JSON.parse(run(cli, 'points', '--all', sequence, '--json'));
    assert.deepEqual([counts.listed, counts.declarations, counts.connectors, counts.required_inputs,
      counts.receipts, counts.aliases], [0, 3, 5, 2, 1, 1]);
    const fixtures = 'crates/leverage/oce-bind/tests';
    const request = JSON.parse(readFileSync(join(cwd, fixtures, 'request.json'), 'utf8'));
    /** @param {number} status */
    function bind(status) {
      const decision = spawnSync(cli, ['bind', '-', '--subject', `${fixtures}/gain.cxf.json`,
        '--index', `${fixtures}/equipment.json`, '--json'], { cwd, input: JSON.stringify(request), encoding: 'utf8' });
      assert.equal(decision.status, status);
      return JSON.parse(decision.stdout);
    }
    assert.equal(bind(0).result.rows[0].selected.point, 'urn:x');
    request.host.domains = [];
    const gap = bind(1);
    assert.equal(gap.findings[0].code, 'binding-refused');
    assert.deepEqual(gap.result.rows[0].reasons, [['missing-kind', 'urn:x']]);
    request.unexpected = true;
    const invalid = bind(2);
    assert.equal(invalid.errors[0].code, 'invalid-request');
    assert(!('result' in invalid));
    console.log('Inventory roles and offline binding exits 0, 1 and 2 passed');
  }
  const expected = run('cargo', 'run', '--locked', '-p', 'oce-api', '--example', 'quickstart');
  const lines = expected.split('\n');
  assert.equal(lines.length, 5);
  for (const [i, line] of lines.entries()) {
    assert(line.startsWith(`frame ${i + 1} at ${i}: `));
    assert(line.includes(`.oa_temperature_delta", Real(${6 - i}.0)`));
  }
  const consumer = join(work, 'consumer');
  mkdirSync(join(consumer, 'src'), { recursive: true });
  const manifest = join(consumer, 'Cargo.toml');
  writeFileSync(manifest, `[package]\nname = "host-example"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n${rendered.replace(repository, pathToFileURL(local).href)}\n`, { flag: 'wx' });
  writeFileSync(join(consumer, 'src/main.rs'), readFileSync(join(cwd, quickstart)), { flag: 'wx' });
  run('cargo', 'generate-lockfile', '--manifest-path', manifest);
  const lock = readFileSync(join(consumer, 'Cargo.lock'), 'utf8');
  assert(lock.includes(`name = "oce-api"\nversion = "${version}"\nsource = "git+${pathToFileURL(local).href}?${tag ? `tag=${tag}` : `rev=${revision}`}#${revision}"`));
  assert.equal(run('cargo', 'run', '--locked', '--manifest-path', manifest), expected);
  assert.equal(run('git', 'status', '--porcelain', '--untracked-files=all'), '', 'Guide exercise changed the detached checkout');
  console.log(`Standalone ${selector} resolved to ${revision}; Quickstart and consumer matched all five frames`);
}

if (import.meta.main) exercise(process.argv[2], process.argv[3]);
