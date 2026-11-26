import { spawnSync } from 'node:child_process';
import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { closeProvider, fixture, git, openProvider } from './test/ref-effect-fixture.ts';

import { expect, test } from 'bun:test';

import { withWorkspaceWriteLease } from '../../filesystem/write-lease.ts';
import {
  type GitPhysicalProviderCapability
} from './physical-provider.ts';
import {
  assertGitLocalRefDeleteBatchReceipt,
  assertGitRefDeleteReceipt,
  deleteExactGitRef,
  deleteExactLocalGitRefs,
  GitLocalRefDeleteAtomicityUnavailableError,
  GitLocalRefDeleteBlockedError,
  GitLocalRefDeleteResidueError,
  GitRefDeleteOutcomeUnknownError,
  LOCAL_REF_DELETE_BRANCH_CONFIG_PROCESS_COUNT,
  MAXIMUM_LOCAL_REF_DELETE_AGGREGATE_INPUT_BYTES,
  MAXIMUM_LOCAL_REF_DELETE_AGGREGATE_OUTPUT_BYTES,
  MAXIMUM_LOCAL_REF_DELETE_BATCH_OUTPUT_BYTES,
  MAXIMUM_LOCAL_REF_DELETE_BATCH_PROCESS_COUNT,
  MAXIMUM_LOCAL_REF_DELETE_ENTRY_COUNT,
  MAXIMUM_LOCAL_REF_DELETE_INPUT_BYTES,
  MAXIMUM_LOCAL_REF_DELETE_PROCESS_COUNT,
  measureExactLocalGitRefDeleteBatchAggregateInputBytes,
  measureExactLocalGitRefDeleteBatchInputBytes,
  measureExactLocalGitRefDeleteBatchOutputBytes,
  measureExactLocalGitRefDeleteBatchProcessCount
} from './ref-effect.ts';

// Native processes of the ref side of one settled local batch, on every platform.
const REF_TRANSACTION_PROCESSES = 6;

test('GitRefEffect binds an already-absent receipt to the final ref observation', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    const opened = openProvider(root);
    try {
      const receipt = await deleteExactGitRef({
        provider: opened.provider,
        ref: 'refs/remotes/origin/absent-topic',
        expectedOldSha: sha
      });
      assertGitRefDeleteReceipt(receipt);
      expect(receipt.disposition).toBe('already-absent');
      expect(receipt.updateOrdinal).toBeNull();
      // Only the second native observation can witness absence at issuance.
      expect(receipt.readbackOrdinal).toBe(2);
    } finally {
      closeProvider(opened);
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('GitRefEffect refuses local deletion before consuming its Effect capability', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['branch', 'topic']);
    git(root, ['update-ref', 'refs/remotes/origin/topic', sha]);
    const opened = openProvider(root);
    try {
      await expect(deleteExactGitRef({
        provider: opened.provider,
        ref: 'refs/heads/topic',
        expectedOldSha: sha
      })).rejects.toBeInstanceOf(GitLocalRefDeleteAtomicityUnavailableError);
      expect(opened.processSession.processCount).toBe(0);
      expect(git(root, ['rev-parse', 'refs/heads/topic'])).toBe(sha);
      const receipt = await deleteExactGitRef({
        provider: opened.provider,
        ref: 'refs/remotes/origin/topic',
        expectedOldSha: sha
      });
      assertGitRefDeleteReceipt(receipt);
      expect(receipt.ref).toBe('refs/remotes/origin/topic');
      expect(receipt.disposition).toBe('deleted');
      expect(spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/remotes/origin/topic'], { cwd: root }).status).toBe(1);
    } finally {
      closeProvider(opened);
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('GitRefEffect deletes an exact local batch under one live common-directory lease', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['branch', 'topic-a']);
    git(root, ['branch', 'topic-b']);
    const opened = openProvider(root, 2);
    try {
      const receipt = await withWorkspaceWriteLease(path.join(root, '.git'), undefined, (coordinatedLease) => (
        deleteExactLocalGitRefs({ provider: opened.provider, coordinatedLease, entries: [
          { ref: 'refs/heads/topic-a', expectedOldSha: sha },
          { ref: 'refs/heads/topic-b', expectedOldSha: sha }
        ] })
      ));
      assertGitLocalRefDeleteBatchReceipt(receipt);
      expect(receipt.entries.map((entry) => entry.ref)).toEqual(['refs/heads/topic-a', 'refs/heads/topic-b']);
      expect(spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/heads/topic-a'], { cwd: root }).status).toBe(1);
      expect(spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/heads/topic-b'], { cwd: root }).status).toBe(1);
    } finally { closeProvider(opened); }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('GitRefEffect retires the branch configuration of every deleted local ref and nothing else', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    for (const branch of ['topic-a', 'topic-b', 'topic-a.child', 'kept']) {
      git(root, ['branch', branch]);
    }
    for (const [key, value] of [
      ['branch.topic-a.remote', 'origin'],
      ['branch.topic-a.merge', 'refs/heads/topic-a'],
      ['branch.topic-a.vscode-merge-base', 'origin/main'],
      ['branch.topic-b.remote', 'origin'],
      ['branch.topic-a.child.remote', 'origin'],
      // A differently-cased section names another branch. It needs no ref: refs ignore case on Windows.
      ['branch.Topic-A.remote', 'origin'],
      ['branch.kept.remote', 'origin'],
      ['custom.note', 'retained']
    ]) {
      git(root, ['config', '--local', '--add', key, value]);
    }
    const entries = [
      { ref: 'refs/heads/topic-a', expectedOldSha: sha },
      { ref: 'refs/heads/topic-b', expectedOldSha: sha }
    ];
    const opened = openProvider(root, entries.length);
    try {
      const receipt = await withWorkspaceWriteLease(path.join(root, '.git'), undefined, (coordinatedLease) => (
        deleteExactLocalGitRefs({ provider: opened.provider, coordinatedLease, entries })
      ));
      assertGitLocalRefDeleteBatchReceipt(receipt);
      // Ref side, one inventory, one removal per present section, and the independent readback.
      expect(opened.processSession.processCount)
        .toBe(REF_TRANSACTION_PROCESSES + 1 + entries.length + 1);
    } finally { closeProvider(opened); }
    const names = git(root, ['config', '--local', '--null', '--name-only', '--list']).split('\0');
    // A case variant and a dotted extension of a deleted name belong to other branches.
    expect(names.filter((name) => name.startsWith('branch.')).sort()).toEqual([
      'branch.Topic-A.remote', 'branch.kept.remote', 'branch.topic-a.child.remote'
    ]);
    expect(names).toContain('custom.note');
    for (const entry of entries) {
      expect(spawnSync('git', ['show-ref', '--verify', '--quiet', entry.ref], { cwd: root }).status).toBe(1);
    }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('GitRefEffect leaves the local configuration byte-identical when deleted refs own no section', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['branch', 'topic']);
    git(root, ['config', '--local', '--add', 'branch.kept.remote', 'origin']);
    const config = path.join(root, '.git', 'config');
    const before = readFileSync(config);
    const entries = [{ ref: 'refs/heads/topic', expectedOldSha: sha }];
    const opened = openProvider(root, entries.length);
    try {
      await withWorkspaceWriteLease(path.join(root, '.git'), undefined, (coordinatedLease) => (
        deleteExactLocalGitRefs({ provider: opened.provider, coordinatedLease, entries })
      ));
      // Only the inventory ran: nothing of theirs was present, so nothing was removed or read back.
      expect(opened.processSession.processCount).toBe(REF_TRANSACTION_PROCESSES + 1);
    } finally { closeProvider(opened); }
    expect(readFileSync(config)).toEqual(before);
    expect(spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/heads/topic'], { cwd: root }).status).toBe(1);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('GitRefEffect deletes local refs from a repository that has no local configuration file', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['branch', 'topic']);
    rmSync(path.join(root, '.git', 'config'));
    const entries = [{ ref: 'refs/heads/topic', expectedOldSha: sha }];
    const opened = openProvider(root, entries.length);
    try {
      const receipt = await withWorkspaceWriteLease(path.join(root, '.git'), undefined, (coordinatedLease) => (
        deleteExactLocalGitRefs({ provider: opened.provider, coordinatedLease, entries })
      ));
      assertGitLocalRefDeleteBatchReceipt(receipt);
      // No configuration file: no inventory, no removal, no readback.
      expect(opened.processSession.processCount).toBe(REF_TRANSACTION_PROCESSES);
    } finally { closeProvider(opened); }
    expect(spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/heads/topic'], { cwd: root }).status).toBe(1);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('GitRefEffect reports branch configuration that outlives the deleted refs', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['branch', 'topic']);
    git(root, ['config', '--local', '--add', 'branch.topic.remote', 'origin']);
    const entries = [{ ref: 'refs/heads/topic', expectedOldSha: sha }];
    const opened = openProvider(root, entries.length);
    // Git's own lock name: the inventory still reads, the removal cannot lock the file.
    writeFileSync(path.join(root, '.git', 'config.lock'), 'contended\n', 'utf8');
    try {
      const failure = await withWorkspaceWriteLease(path.join(root, '.git'), undefined, (coordinatedLease) => (
        deleteExactLocalGitRefs({ provider: opened.provider, coordinatedLease, entries })
      )).then(() => null, (error: unknown) => error);
      expect(failure).toBeInstanceOf(GitLocalRefDeleteResidueError);
      expect((failure as Error).message).toMatch(/Local refs were deleted but Git branch configuration remains for topic/u);
    } finally { closeProvider(opened); }
    // The ref transaction had settled: the ref is gone and the section is the named residue.
    expect(spawnSync('git', ['show-ref', '--verify', '--quiet', 'refs/heads/topic'], { cwd: root }).status).toBe(1);
    expect(git(root, ['config', '--local', '--get', 'branch.topic.remote'])).toBe('origin');
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('GitRefEffect batch budget measures the exact validated native stdin', () => {
  const descriptor = JSON.parse(readFileSync(new URL('./module.json', import.meta.url), 'utf8')) as {
    operationObligations: readonly { operation: { operation: string }; resources: {
      aggregateBudgets: readonly { resource: string; maximum: number }[]
    } }[]
  };
  const budgets = descriptor.operationObligations
    .find((item) => item.operation.operation === 'deleteExactLocalGitRefs')?.resources.aggregateBudgets;
  expect(budgets?.find((budget) => budget.resource === 'input-bytes')?.maximum)
    .toBe(MAXIMUM_LOCAL_REF_DELETE_AGGREGATE_INPUT_BYTES);
  // The descriptor declares the largest admissible batch; each caller measures its own.
  expect(budgets?.find((budget) => budget.resource === 'output-bytes')?.maximum)
    .toBe(MAXIMUM_LOCAL_REF_DELETE_BATCH_OUTPUT_BYTES);
  expect(budgets?.find((budget) => budget.resource === 'processes')?.maximum)
    .toBe(MAXIMUM_LOCAL_REF_DELETE_BATCH_PROCESS_COUNT);
  const minimumEntry = Buffer.byteLength(`delete refs/heads/a ${'0'.repeat(40)}\n`);
  const framing = Buffer.byteLength('start\nprepare\ncommit\n');
  expect(MAXIMUM_LOCAL_REF_DELETE_ENTRY_COUNT * minimumEntry + framing).toBeLessThanOrEqual(MAXIMUM_LOCAL_REF_DELETE_INPUT_BYTES);
  expect((MAXIMUM_LOCAL_REF_DELETE_ENTRY_COUNT + 1) * minimumEntry + framing).toBeGreaterThan(MAXIMUM_LOCAL_REF_DELETE_INPUT_BYTES);
  expect(MAXIMUM_LOCAL_REF_DELETE_BATCH_PROCESS_COUNT).toBe(MAXIMUM_LOCAL_REF_DELETE_PROCESS_COUNT
    + LOCAL_REF_DELETE_BRANCH_CONFIG_PROCESS_COUNT + MAXIMUM_LOCAL_REF_DELETE_ENTRY_COUNT);
  const largest = Array.from({ length: MAXIMUM_LOCAL_REF_DELETE_ENTRY_COUNT }, () => ({
    ref: 'refs/heads/a', expectedOldSha: '0'.repeat(40)
  }));
  // The declared ceiling covers the largest admissible batch on every platform.
  expect(MAXIMUM_LOCAL_REF_DELETE_BATCH_PROCESS_COUNT).toBeGreaterThanOrEqual(
    measureExactLocalGitRefDeleteBatchProcessCount(largest));
  expect(measureExactLocalGitRefDeleteBatchOutputBytes(largest)).toBe(MAXIMUM_LOCAL_REF_DELETE_BATCH_OUTPUT_BYTES);
  // Two bounded inventories and, per entry, one removal of at most two small streams.
  expect(measureExactLocalGitRefDeleteBatchOutputBytes([])).toBe(MAXIMUM_LOCAL_REF_DELETE_AGGREGATE_OUTPUT_BYTES
    + LOCAL_REF_DELETE_BRANCH_CONFIG_PROCESS_COUNT * 2 * 1024 * 1024);
  expect(measureExactLocalGitRefDeleteBatchOutputBytes(largest) - measureExactLocalGitRefDeleteBatchOutputBytes([]))
    .toBe(2 * largest.length * 4096);
  expect(measureExactLocalGitRefDeleteBatchProcessCount(largest) - measureExactLocalGitRefDeleteBatchProcessCount([]))
    .toBe(largest.length);
  const sha = 'a'.repeat(40);
  const entries = Array.from({ length: 80 }, (_, index) => ({
    ref: `refs/heads/topic-${String(index).padStart(3, '0')}`,
    expectedOldSha: sha
  })).reverse();
  const expected = Buffer.byteLength([
    'start',
    ...[...entries].reverse().map((entry) => `delete ${entry.ref} ${entry.expectedOldSha}`),
    'prepare', 'commit', ''
  ].join('\n'));
  expect(expected).toBeGreaterThan(4096);
  expect(MAXIMUM_LOCAL_REF_DELETE_INPUT_BYTES).toBe(1024 * 1024);
  expect(measureExactLocalGitRefDeleteBatchInputBytes(entries)).toBe(expected);
  const patterns = Buffer.byteLength([...entries].reverse()
    .map((entry) => entry.ref.replace(/^refs\/heads\//u, 'refs/[h]eads/')).join('\n') + '\n');
  expect(measureExactLocalGitRefDeleteBatchAggregateInputBytes(entries)).toBe(expected + 2 * patterns);
  expect(() => measureExactLocalGitRefDeleteBatchInputBytes([...entries, entries[0]!])).toThrow('distinct refs');
  expect(() => measureExactLocalGitRefDeleteBatchInputBytes([
    { ref: 'refs/heads/topic\ninjected', expectedOldSha: sha }
  ])).toThrow();
});

test('GitRefEffect blocks checked-out local refs and ref drift before the native delete', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['branch', 'topic']);
    for (const entry of [
      { ref: 'refs/heads/current', expectedOldSha: sha },
      { ref: 'refs/heads/topic', expectedOldSha: '0'.repeat(40) }
    ]) {
      const opened = openProvider(root, 1);
      try {
        await expect(withWorkspaceWriteLease(path.join(root, '.git'), undefined, (coordinatedLease) => (
          deleteExactLocalGitRefs({ provider: opened.provider, coordinatedLease, entries: [entry] })
        ))).rejects.toBeInstanceOf(GitLocalRefDeleteBlockedError);
        expect(git(root, ['rev-parse', entry.ref])).toBe(sha);
      } finally { closeProvider(opened); }
    }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('GitRefEffect rejects wrong-preimage, symbolic, and foreign targets', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['update-ref', 'refs/remotes/origin/topic', sha]);
    git(root, ['symbolic-ref', 'refs/remotes/origin/HEAD', 'refs/remotes/origin/topic']);

    const foreign = openProvider(root);
    try {
      await expect(deleteExactGitRef({
        provider: { ...foreign.provider } as GitPhysicalProviderCapability,
        ref: 'refs/remotes/origin/topic',
        expectedOldSha: sha
      })).rejects.toThrow(/owner-issued physical provider/u);
    } finally {
      closeProvider(foreign);
    }

    for (const [ref, expectedOldSha] of [
      ['refs/remotes/origin/HEAD', sha],
      ['refs/remotes/origin/topic', '0'.repeat(40)]
    ] as const) {
      const opened = openProvider(root);
      try {
        await expect(deleteExactGitRef({ provider: opened.provider, ref, expectedOldSha })).rejects.toThrow();
      } finally {
        closeProvider(opened);
      }
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('GitRefEffect reports ambiguous native failure and never replays the same provider capability', async () => {
  const root = fixture();
  try {
    const sha = git(root, ['rev-parse', 'HEAD']);
    git(root, ['update-ref', 'refs/remotes/origin/topic', sha]);
    writeFileSync(path.join(root, '.git', 'refs', 'remotes', 'origin', 'topic.lock'), 'contended\n', 'utf8');
    const opened = openProvider(root);
    try {
      await expect(deleteExactGitRef({
        provider: opened.provider,
        ref: 'refs/remotes/origin/topic',
        expectedOldSha: sha
      })).rejects.toBeInstanceOf(GitRefDeleteOutcomeUnknownError);
      await expect(deleteExactGitRef({
        provider: opened.provider,
        ref: 'refs/remotes/origin/topic',
        expectedOldSha: sha
      })).rejects.toThrow(/already attempted/u);
    } finally {
      closeProvider(opened);
    }
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
