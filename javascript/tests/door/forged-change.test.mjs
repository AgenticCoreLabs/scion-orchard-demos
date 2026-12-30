// FORGED CHANGES. An early build kept no signature in a change, so a row in the name of
// another person, written into the store with another program, was not found. What is tested:
// the server takes no change that its author did not sign, and no bare rows at all; "verify"
// finds a change, an undo and a line that were written into the store past the door; honest
// work of every kind (votes, a merge, an undo, a redo, a new line) verifies.
//
// Run: node --test test/door/forged-change.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { stageReason } from '../../../../scion-orchard-js/src/door/intake.mjs';
import { makeRequest } from '../../../../scion-orchard-js/src/door/request.mjs';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { answer } from '../../../../scion-orchard-js/src/server/table.mjs';
import { OPS } from '../../../../scion-orchard-js/src/server/wire.mjs';
import { idToBytes } from '../../../../scion-orchard-js/src/base/hash.mjs';
import { openRecords } from '../../../../scion-orchard-js/src/storage/open.mjs';
import { encodeChange } from '../../../../scion-orchard-js/src/truth/change.mjs';
import { keyFileOf, loadKeyFile } from '../../../../scion-orchard-js/src/truth/keys.mjs';
import { encodePacket } from '../../../../scion-orchard-js/src/truth/proposals.mjs';
import { decodeMove, encodeMove, encodeRef, movesOf, readRef } from '../../../../scion-orchard-js/src/truth/refs.mjs';
import { signatureFor } from '../../../../scion-orchard-js/src/truth/signed.mjs';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';
import { verifyStore } from '../../../../scion-orchard-js/src/truth/verify.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-forged-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));
const at = (...p) => path.join(tmp, ...p);
const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
const PLAN = 'one\ntwo\nthree\nfour\nfive\nsix\nseven\n';

async function ok(store, key, ...argv) {
  const r = await run(['--json', '--store', at(store), '--keys', at('keys'), '--folder', at(`w-${key}`), '--key', key, ...argv], { cwd: tmp, vars });
  assert.ok(r.exit === 0, `${argv.join(' ')}: ${r.out}${r.err}`);
  return JSON.parse(r.out).result;
}
function put(key, text) {
  fs.mkdirSync(at(`w-${key}`), { recursive: true });
  fs.writeFileSync(at(`w-${key}`, 'plan.md'), text);
}
const signer = (name) => loadKeyFile(keyFileOf(at('keys'), name));
function look(store, what) {
  const s = openStore(at(store), { readOnly: true });
  try {
    return what(s);
  } finally {
    s.close();
  }
}

// Honest work of every kind, in one store that the other tests copy.
test('honest work verifies: votes, a merge, a side line, an undo, a redo, a line made and ended', async () => {
  await ok('store', 'owner', 'key', 'make', 'owner');
  await ok('store', 'owner', 'init', '--name', 'forged', '--class', 'internal');
  await ok('store', 'owner', 'rules', 'set', 'trusted=owner');
  await ok('store', 'owner', 'rules', 'set', 'votes.required=1');
  for (const name of ['ann', 'bob']) {
    const k = await ok('store', name, 'key', 'make', name);
    await ok('store', 'owner', 'key', 'add', '--public', k.public, '--person', name);
  }
  put('owner', PLAN);
  await ok('store', 'owner', 'read', '--reason', 'the plan');
  await ok('store', 'ann', 'checkout', '--at', 'main');
  put('ann', PLAN.replace('seven', 'SEVEN'));
  const held = await ok('store', 'ann', 'read', '--reason', 'the end of the plan');
  assert.equal(held.state, 'held', JSON.stringify(held));
  put('owner', PLAN.replace('one', 'ONE'));
  await ok('store', 'owner', 'read', '--reason', 'the start of the plan');
  const done = await ok('store', 'bob', 'vote', held.changes[0].proposal, 'yes');
  assert.equal(done.state, 'landed');
  for (const text of ['a try\n', 'a second try\n']) {
    put('owner', text);
    await ok('store', 'owner', 'read', '--line', 'try/one', '--reason', 'only a try');
  }
  await ok('store', 'owner', 'undo', '--line', 'try/one');
  await ok('store', 'owner', 'redo', '--line', 'try/one');
  await ok('store', 'ann', 'line', 'make', 'try/two', '--from', 'main', '--reason', 'another try');
  await ok('store', 'ann', 'line', 'remove', 'try/two', '--reason', 'it did not work');

  const found = await ok('store', 'owner', 'verify');
  assert.equal(found.ok, true, JSON.stringify(found.problems));
  look('store', (s) => {
    const landed = s.change(readRef(s, 'main').target);
    assert.equal(landed.extra.s[0].length, 64);
    assert.ok(landed.extra.o && landed.extra.s[4], 'the merge keeps the packet that ann signed');
  });
  const shown = await ok('store', 'owner', 'change', 'show', 'main');
  assert.equal(shown.signed.signatures[0].key, signer('ann').keyId);
});

test('the server takes no change in the name of another person', () => {
  const s = openStore(at('store'));
  try {
    const head = readRef(s, 'main').target;
    const reason = stageReason(s, 'the owner says so');
    const { bytes } = encodePacket({ storeId: s.id, ref: 'main', base: head, author: signer('owner').keyId, reason: reason.id ?? reason, entries: [{ path: 'plan.md', hash: null }] });
    const by = (name) => makeRequest(signer(name), 'propose', s.id, { packet: bytes });
    const refused = (what, code) => assert.throws(what, (err) => err.code === code, code);
    refused(() => answer(s, 'act', { body: by('ann').body, sigs: by('ann').sigs }, Date.now()), 'NOT_ALLOWED');
    // Her signature under the name of the owner's key.
    refused(() => answer(s, 'act', { body: by('ann').body, sigs: [[signer('owner').keyId, by('ann').sigs[0][1]]] }, Date.now()), 'BAD_SIGNATURE');
    refused(() => answer(s, 'act', { body: by('ann').body, sigs: [] }, Date.now()), 'BAD_SIGNATURE');
    // An undo of the owner, signed long ago, is not taken again.
    const old = makeRequest(signer('owner'), 'undo', s.id, { ref: 'main', expect: idToBytes(head, 'change'), at: Date.now() - 3_600_000 });
    refused(() => answer(s, 'act', old, Date.now()), 'STALE');
    // There is no call that hands over rows as they are.
    assert.deepEqual([...OPS], ['hello', 'act', 'ask', 'key-event', 'rules', 'door']);
    for (const op of ['log', 'rows', 'changes', 'moves', 'refs']) refused(() => answer(s, op, { rows: [] }, Date.now()), 'USAGE');
    assert.equal(readRef(s, 'main').target, head);
  } finally {
    s.close();
  }
});

test('verify finds what was written into the store past the door', async () => {
  const [owner, ann] = [signer('owner'), signer('ann')];
  const now = Date.now();
  // Writes a change and its landing with the tools of the file store alone.
  const change = (author, by, more = {}) => (s, records) => {
    const base = readRef(s, 'main').target;
    const { reason, entries } = s.change(base);
    const packet = { storeId: s.id, ref: more.signedFor || 'main', base, author: author.keyId, reason, entries: [{ path: 'plan.md', hash: null }] };
    const rest = {};
    const sig = by ? makeRequest(by, 'propose', s.id, { packet: encodePacket(packet).bytes }).sigs[0][1] : null;
    const extra = by ? { s: signatureFor({ ...packet, extra: {} }, { sig, kind: 'propose', rest }, false) } : {};
    const { id, bytes } = encodeChange({ parents: [base], author: author.keyId, time: now, reason, entries: more.other ? entries : packet.entries, extra });
    records.append('changes', id, bytes);
    return { ref: 'main', to: id, kind: 'land' };
  };
  const undo = (ref, who, by, more = {}) => (s) => {
    const from = readRef(s, ref).target;
    const sig = makeRequest(by, 'undo', s.id, { ref, expect: idToBytes(from, 'change'), at: now }).sigs[0][1];
    return { ref, to: more.to ? more.to(s, from) : s.change(from).parents[0], kind: 'undo', who: who.keyId, time: now, at: now, sig };
  };
  const again = (s) => {
    const m = s.records.find('moves', 'try/one').map((row) => decodeMove(row.body)).find((x) => x.kind === 'undo');
    return { ref: 'try/one', to: m.to, kind: 'undo', who: owner.keyId, time: now, at: m.at, sig: m.sig };
  };
  const tries = [
    ['nobody', change(owner, null), /^1 change carries no signature of the author/],
    ['wrong-key', change(owner, ann), /is not signed by the key it names as its author/],
    ['other-files', change(owner, owner, { other: true }), /is not signed by the key it names as its author/],
    ['other-line', change(owner, owner, { signedFor: 'try/one' }), /which its author signed for the line "try\/one"/],
    ['undo', undo('main', owner, ann), /is an undo that is not signed by the person it names/],
    ['undo-far', undo('main', owner, owner, { to: (s, from) => s.change(s.change(from).parents[0]).parents[0] }), /does not go where an undo goes/],
    ['undo-again', again, /repeats a signature that was used before/],
    ['line', () => ({ ref: 'try/three', to: null, kind: 'create', who: owner.keyId, time: now }), /has no signed record of the person it names/],
    ['forward', (s) => ({ ref: 'try/one', to: readRef(s, 'main').target, kind: 'forward', who: owner.keyId, time: now }), /which nobody signed/],
  ];
  for (const [name, forge, words] of tries) {
    fs.cpSync(at('store'), at(name), { recursive: true });
    const kind = JSON.parse(fs.readFileSync(at(name, 'store.json'), 'utf8')).records;
    const s = openStore(at(name), { readOnly: true });
    const records = openRecords(kind, at(name), 'records', {});
    try {
      const m = forge(s, records);
      if (m.kind === 'create') m.to = readRef(s, 'main').target;
      const row = records.get('refs', m.ref);
      const moves = movesOf(s, m.ref).length;
      records.append('moves', m.ref, encodeMove(m));
      records.set('refs', m.ref, encodeRef(m.to, moves + 1), row ? row.ver : 0);
    } finally {
      s.close();
      records.close();
    }
    const { problems } = look(name, (x) => verifyStore(x));
    assert.ok(problems.some((p) => words.test(p)), `${name}: ${JSON.stringify(problems)}`);
    // It is a finding, and no damage: the store still opens, and a backup of it can be read.
    assert.equal(look(name, (x) => verifyStore(x, { signatures: false })).problems.filter((p) => words.test(p)).length, 0, name);
  }
});
