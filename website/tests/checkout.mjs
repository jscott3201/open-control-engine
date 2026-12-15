import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { requireCleanCheckout } from '../assemble.mjs';

// Exercise the index and worktree independently without touching the user's files.
const root = mkdtempSync(join(tmpdir(), 'guide-checkout-'));
/** @param {string[]} args */
function git(...args) {
  return execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();
}
try {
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
