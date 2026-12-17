import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { requireCleanCheckout } from '../assemble.mjs';
import { draftFiles, drafts } from '../src/chapters.mjs';
import { checkManifest } from '../src/reference.mjs';

// Exercise the index and worktree independently without touching the user's files.
const root = mkdtempSync(join(tmpdir(), 'guide-checkout-'));
/** @param {string[]} args */
function git(...args) {
  return execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();
}
try {
  const manifest = join(root, 'drafts.json');
  const read = () => draftFiles(false, manifest);
  assert.throws(read, /ENOENT/);
  assert.deepEqual(draftFiles(true, manifest), [
    'docs/design/aligned-grid-steps.md', 'docs/design/trend-gaps.md',
  ]);
  writeFileSync(manifest, '[invalid');
  assert.throws(read, SyntaxError);
  writeFileSync(manifest, '[]');
  assert.deepEqual(read(), []);
  writeFileSync(manifest, '[]'.padEnd(65537));
  assert.throws(read, /small regular draft manifest/);
  for (const data of [null, {}, 'note', [1], [['note']], ['note', 'note'], [''], ['../note'],
    ['a/b'], ['note.md'], ['Note'], ['a--b'], ['a-'], ['note\n'], ['a_b'], ['x%2fy']]) {
    writeFileSync(manifest, JSON.stringify(data));
    assert.throws(read, /draft/i);
  }
  writeFileSync(manifest, '["new-note"]');
  assert.deepEqual(read(), ['docs/design/new-note.md']);
  const link = join(root, 'link.json');
  symlinkSync(manifest, link);
  assert.throws(() => draftFiles(false, link), /regular/);
  rmSync(link);
  rmSync(manifest);
  const files = execFileSync('git', ['ls-files', '-z', 'docs'], { cwd: '..', encoding: 'utf8' })
    .split('\0').filter(Boolean);
  checkManifest(files);
  assert.throws(() => checkManifest([...files, 'docs/design/unregistered.md']));
  const omitted = drafts[0] ?? 'docs/README.md';
  assert.throws(() => checkManifest(files.filter(file => file !== omitted)));
  console.log('Draft syntax, promotion pins and exact documentation inventory checked');

  git('init', '-q');
  const chapter = join(root, 'chapter.md');
  writeFileSync(chapter, 'original');
  git('add', 'chapter.md');
  git('-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
    '-c', 'commit.gpgsign=false', 'commit', '-qm', 'fixture');
  const head = git('rev-parse', 'HEAD');
  const check = () => requireCleanCheckout(root, head);
  check();
  assert.throws(() => requireCleanCheckout(root, '0'.repeat(40)), /HEAD changed/);
  writeFileSync(chapter, 'edited');
  assert.throws(check, /clean checkout/);
  git('add', 'chapter.md');
  assert.throws(check, /clean checkout/);
  git('restore', '--source=HEAD', '--staged', '--worktree', 'chapter.md');
  check();
  writeFileSync(join(root, 'new.mdx'), 'untracked');
  assert.throws(check, /clean checkout/);
  console.log('Clean checkout accepted; changed HEAD, unstaged, staged and untracked inputs refused');
} finally {
  rmSync(root, { recursive: true, force: true });
}
