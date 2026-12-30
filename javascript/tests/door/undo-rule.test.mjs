// THE SETTING "land.machine_checked": the undo of a change lands without votes when the owner
// allows it and it brings back exactly an earlier state that another person looked at.
// Everything else waits for votes, also a change that only says that it is such an undo.
//
// Run: node --test test/door/undo-rule.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { stageReason } from '../../../../scion-orchard-js/src/door/intake.mjs';
import { propose } from '../../../../scion-orchard-js/src/door/door.mjs';
import { makeRequest } from '../../../../scion-orchard-js/src/door/request.mjs';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { keyFileOf, loadKeyFile } from '../../../../scion-orchard-js/src/truth/keys.mjs';
import { encodePacket } from '../../../../scion-orchard-js/src/truth/proposals.mjs';
import { readRef } from '../../../../scion-orchard-js/src/truth/refs.mjs';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-undo-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

// A code store in which ann and bob hold the code right, so every change waits for one of them.
async function world(name) {
  const dir = path.join(tmp, name);
  const [store, keys] = [path.join(dir, 'store'), path.join(dir, 'keys')];
  const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
  const folder = (f) => path.join(dir, f);
  fs.mkdirSync(folder('w'), { recursive: true });
  const ok = async (key, at, ...argv) => {
    const r = await run(['--json', '--store', store, '--keys', keys, '--folder', folder(at), '--key', key, ...argv], { cwd: dir, vars });
    assert.ok(r.exit === 0, `${argv.join(' ')}: ${r.out}${r.err}`);
    return JSON.parse(r.out).result;
  };
  await ok('owner', 'w', 'key', 'make', 'owner');
  await ok('owner', 'w', 'init', '--name', name, '--class', 'code');
  for (const k of ['ann', 'bob']) {
    const { public: pub } = await ok(k, 'w', 'key', 'make', k);
    await ok('owner', 'w', 'key', 'add', '--public', pub, '--person', k, '--right', 'code');
  }
  const rule = (words) => ok('owner', 'w', 'rules', 'set', words);
  const head = (line = 'main') => {
    const s = openStore(store, { readOnly: true });
    try { return readRef(s, line)?.target ?? null; } finally { s.close(); }
  };
  // Ann changes one file of a line, in a new folder; bob votes when the change waits.
  // Returns the change.
  let count = 0;
  const change = async (file, text, line = 'main') => {
    const at = `f${count++}`;
    fs.mkdirSync(folder(at));
    const from = head(line) ? line : 'main';
    if (head(from)) await ok('ann', at, 'checkout', '--at', from);
    fs.writeFileSync(path.join(folder(at), file), text);
    await ok('ann', at, 'read', '--line', line, '--reason', `a change of ${file}`);
    await approve();
    return head(line);
  };
  const approve = async () => {
    for (const p of (await ok('bob', 'w', 'proposal', 'list')).proposals) await ok('bob', 'w', 'vote', p.proposal, 'yes');
  };
  const undo = async (id, line = 'main') => (await ok('ann', 'w', 'revert', id, '--line', line, '--reason', 'it was not right')).answer.state;
  return { dir, store, keys, ok, rule, head, change, approve, undo };
}

test('an exact undo lands at once, and only when the owner allows it', async () => {
  const w = await world('exact');
  await w.change('a.txt', 'one\n');
  const two = await w.change('a.txt', 'two\n');
  const three = await w.change('b.txt', 'b\n');
  assert.equal(await w.undo(three), 'held', 'the setting is empty at first');
  await w.approve();
  const four = await w.change('b.txt', 'b\n');
  await w.rule('land.machine_checked=["revert"]');
  assert.equal(await w.undo(two), 'held', 'the state without this older change never was on the line');
  await w.ok('ann', 'w', 'proposal', 'withdraw', (await w.ok('ann', 'w', 'proposal', 'list')).proposals[0].proposal);
  assert.equal(await w.undo(four), 'landed');
  assert.equal(await w.undo(two), 'landed', 'one after the other, back to the first state');
  await w.ok('ann', 'see', 'checkout', '--at', 'main');
  assert.equal(fs.readFileSync(path.join(w.dir, 'see', 'a.txt'), 'utf8'), 'one\n');
  assert.equal(fs.existsSync(path.join(w.dir, 'see', 'b.txt')), false);
  await w.rule('code.require_review=true');
  assert.equal(await w.undo(w.head()), 'held', 'here every change needs another person');
});

test('an undo never brings back a state that nobody looked at', async () => {
  const w = await world('unseen');
  await w.rule('land.machine_checked=["revert"]');
  await w.change('a.txt', 'a\n');
  await w.change('e.txt', 'an emergency\n', 'fix');
  await w.ok('ann', 'w', 'propose', '--from', 'fix', '--to', 'main', '--reason', 'the shop is down', '--break-glass', 'the shop is down since nine and nobody else is awake');
  const glass = w.head();
  const later = await w.change('b.txt', 'b\n');
  assert.equal(await w.undo(later), 'held');
  await w.ok('bob', 'w', 'review', glass, 'ok');
  assert.equal(await w.undo(later), 'landed', 'bob looked at it now');
});

test('the mark of an undo alone proves nothing', async () => {
  const w = await world('mark');
  await w.rule('land.machine_checked=["revert"]');
  await w.rule('lines.guarded=["main","release/*"]');
  await w.change('s.txt', 'one\n');
  const one = await w.change('s.txt', 'never looked at\n', 'side');
  const two = await w.change('s.txt', 'two\n', 'side');
  // On a side line ann marks her own change as an undo. It lands there without anybody.
  const store = openStore(w.store);
  try {
    const now = Date.now();
    const signer = loadKeyFile(keyFileOf(w.keys, 'ann'));
    const [was] = store.change(one).entries;
    const reason = stageReason(store, 'an undo of my own', { now, who: signer.keyId });
    const offer = (line, base, entries) => propose(store, makeRequest(signer, 'propose', store.id, { packet: encodePacket({ storeId: store.id, ref: line, base, author: signer.keyId, reason: reason.id, entries, extra: { k: 'revert' }, flags: {} }).bytes }), now);
    assert.equal(offer('side', two, [was]).state, 'landed');
    assert.throws(() => offer('main', w.head(), [was]), { code: 'NOT_ALLOWED' }, 'main never was in this state');
  } finally {
    store.close();
  }
  const three = await w.change('s.txt', 'three\n', 'side');
  await w.ok('ann', 'w', 'propose', '--from', 'side', '--to', 'release/1', '--reason', 'the first release');
  await w.approve();
  assert.equal(await w.undo(three, 'release/1'), 'held', 'the state before it was never looked at, whatever its mark says');
});
