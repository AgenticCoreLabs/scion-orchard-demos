// WHAT A PERSON WITH A SMALL RIGHT IS TOLD OF THE HISTORY.
// The reason of a change is shown only to a reader of every file of the change, or to the one
// who made it. The side line of an AI actor is read by the builder behind it only. Who votes
// sees the changed lines they vote on, of the files they may read.
//
// Run: node --test test/door/closed-reasons.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-closed-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

function world(name) {
  const dir = path.join(tmp, name);
  const [store, keys] = [path.join(dir, 'store'), path.join(dir, 'keys')];
  const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
  fs.mkdirSync(path.join(dir, 'w'), { recursive: true });
  const call = (key, words, json = true) => run([...(json ? ['--json'] : []), '--store', store, '--keys', keys, '--folder', path.join(dir, 'w'), '--key', key, ...words], { cwd: dir, vars });
  const ok = async (key, ...words) => {
    const r = await call(key, words);
    assert.ok(r.exit === 0, `${words.join(' ')}: ${r.out}${r.err}`);
    return JSON.parse(r.out).result;
  };
  const says = async (key, ...words) => {
    const r = await call(key, words, false);
    return { exit: r.exit, text: `${r.out}${r.err}` };
  };
  const refused = async (code, key, ...words) => {
    const r = await says(key, ...words);
    assert.notEqual(r.exit, 0, `${words.join(' ')} was not refused: ${r.text}`);
    assert.match(r.text, new RegExp(code), words.join(' '));
    return r.text;
  };
  const write = (file, text) => {
    const at = path.join(dir, 'w', file);
    fs.mkdirSync(path.dirname(at), { recursive: true });
    fs.writeFileSync(at, text);
  };
  const key = async (k, ...more) => {
    const { public: pub } = await ok(k, 'key', 'make', k);
    return ok('owner', 'key', 'add', '--public', pub, '--name', k, ...more);
  };
  return { ok, says, refused, write, key };
}

async function shop(name) {
  const w = world(name);
  await w.ok('owner', 'key', 'make', 'owner');
  await w.ok('owner', 'init', '--name', name, '--class', 'code');
  await w.ok('owner', 'rules', 'set', 'trusted=owner');
  return w;
}

test('a reason is told only to a reader of every file of the change', async () => {
  const w = await shop('reasons');
  await w.key('ann', '--person', 'ann');
  w.write('open/a.md', 'one\n');
  await w.ok('owner', 'read', '--reason', 'an open note');
  w.write('closed/pay.md', '9000\n');
  await w.ok('owner', 'read', '--reason', 'the pay of Anna');
  w.write('open/a.md', 'two\n');
  w.write('closed/pay.md', '9500\n');
  await w.ok('owner', 'read', '--reason', 'both, and more pay');
  await w.ok('owner', 'access', 'set', 'write', '--person', 'owner', '--reason', 'works on all of it');
  await w.ok('owner', 'access', 'set', 'read', '--person', 'ann', '--path', 'open', '--reason', 'reads the open folder');

  const { changes } = await w.ok('ann', 'history');
  assert.deepEqual(changes.map((c) => c.reason), [null, null, 'an open note']);
  assert.deepEqual(changes.map((c) => c.readable !== false), [true, false, true]);
  const [both, pay] = changes;
  assert.equal(both.reasonClosed, true);
  assert.equal(both.files, 1, 'only the file for her is counted');
  assert.deepEqual([pay.person, pay.author, pay.files], [null, null, 0], 'of a closed change nobody is named');

  for (const words of [['history'], ['history', '--json'], ['history', '--all'], ['change', 'show', both.change], ['file', 'list'], ['file', 'versions', 'open/a.md'], ['blame', 'open/a.md'], ['proposal', 'list']]) {
    const r = await w.says('ann', ...words);
    assert.equal(r.exit, 0, r.text);
    assert.doesNotMatch(r.text, /pay/, words.join(' '));
  }
  assert.doesNotMatch(await w.refused('NOT_ALLOWED', 'ann', 'change', 'show', pay.change), /Anna|\b9000\b/);
  assert.equal((await w.ok('ann', 'history', 'summary')).changes, 2);
  assert.deepEqual((await w.ok('owner', 'history')).changes.map((c) => c.reason), ['both, and more pay', 'the pay of Anna', 'an open note']);
});

test('the line of an AI actor is read by the builder behind it only, by its name and by an id', async () => {
  const w = await shop('lines');
  w.write('a.js', 'export const a = 1;\n');
  await w.ok('owner', 'read', '--reason', 'the first file');
  for (const k of ['ann', 'bob']) await w.key(k, '--person', k, '--right', 'code');
  const coder = await w.key('coder', '--kind', 'actor', '--person', 'ann');
  await w.ok('owner', 'actor', 'define', 'coder', '--reason', 'writes code');
  await w.ok('ann', 'actor', 'add', coder.key, '--as', 'coder', '--reason', 'works for ann');
  await w.ok('ann', 'grant', 'give', coder.key, '--minutes', '30');
  w.write('a.js', 'export const a = 2;\n');
  const line = 'actor/ann/coder';
  await w.ok('coder', 'read', '--line', line, '--reason', 'the AI tries a thing');
  const [made] = (await w.ok('ann', 'history', '--at', line)).changes;
  assert.equal(made.reason, 'the AI tries a thing');
  for (const words of [['history', '--at', line], ['file', 'list', '--at', line], ['file', 'show', 'a.js', '--at', line], ['file', 'versions', 'a.js', '--at', line], ['diff', 'main', line], ['file', 'diff', 'a.js', '--from', 'main', '--to', line], ['blame', 'a.js', '--at', line], ['change', 'show', line], ['line', 'moves', line], ['propose', '--from', line, '--reason', 'the work of another']]) {
    assert.doesNotMatch(await w.refused('NOT_ALLOWED', 'bob', ...words), /the AI tries/, words.join(' '));
  }
  await w.refused('UNKNOWN', 'bob', 'history', '--at', made.change);

  // The doors to the outside do not carry it out for another person either.
  await w.ok('owner', 'rules', 'set', 'doors.on=ci,git');
  await w.key('eve', '--person', 'eve', '--right', 'door-ci', '--right', 'door-git');
  await w.refused('UNKNOWN', 'eve', 'ci', 'changes', '--line', line);
  await w.refused('UNKNOWN', 'eve', 'ci', 'export', 'line.tar.gz', '--line', line);
  await w.refused('UNKNOWN', 'eve', 'git', 'bundle', 'line.bundle', '--line', line);
  assert.doesNotMatch((await w.says('eve', 'git', 'bundle', 'all.bundle')).text, /coder/);
  await w.ok('eve', 'ci', 'export', 'main.tar.gz', '--line', 'main');
});

test('who votes sees the changed lines, of the files they may read', async () => {
  const w = await shop('votes');
  w.write('open/a.js', 'export const a = 1;\n');
  w.write('closed/b.js', 'export const b = 1;\n');
  await w.ok('owner', 'read', '--reason', 'the first files');
  for (const k of ['ann', 'bob', 'cid']) await w.key(k, '--person', k, '--right', 'code');
  w.write('open/a.js', 'export const a = 2;\n');
  w.write('closed/b.js', 'export const b = 99;\n');
  await w.ok('ann', 'read', '--reason', 'new numbers for b');
  const [{ proposal }] = (await w.ok('bob', 'proposal', 'list')).proposals;

  const whole = await w.says('bob', 'proposal', 'show', proposal);
  assert.match(whole.text, /-export const a = 1;\n\+export const a = 2;/);
  assert.match(whole.text, /\+export const b = 99;/);
  assert.match(whole.text, /new numbers for b/);

  await w.key('dan', '--person', 'dan');
  await w.ok('owner', 'access', 'set', 'write', '--person', 'owner', '--reason', 'works on all of it');
  await w.ok('owner', 'access', 'set', 'read', '--person', 'cid', '--path', 'open', '--reason', 'reads the open folder');
  await w.ok('owner', 'access', 'set', 'read', '--person', 'dan', '--path', 'docs', '--reason', 'reads the pages only');
  const part = await w.says('cid', 'proposal', 'show', proposal);
  assert.match(part.text, /\+export const a = 2;/);
  assert.doesNotMatch(part.text, /\b99\b|closed|new numbers/);
  await w.refused('NOT_ALLOWED', 'dan', 'proposal', 'show', proposal);
  assert.deepEqual((await w.ok('dan', 'proposal', 'list')).proposals, []);
});
