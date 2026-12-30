// ONE FOLDER, SEVERAL LINES. A person works in one folder and reads it into line A, then into
// line B, then into line A again. What is tested: the folder never gets stuck, the work of
// other people is neither lost nor taken back, "read --replace" makes the folder the truth of
// the line at any time, and the way out that a conflict names works.
//
// Run: node --test test/work/switch-lines.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test, { after } from 'node:test';

const BIN = fileURLToPath(new URL('../../../../scion-orchard-js/bin/orchard.mjs', import.meta.url));
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-lines-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

// A store of its own, with the key of one person who may land alone.
function world(name) {
  const at = (...p) => path.join(tmp, name, ...p);
  fs.mkdirSync(at('one'), { recursive: true });
  fs.mkdirSync(at('two'), { recursive: true });
  const env = { ...process.env, ORCHARD_STORE: '', ORCHARD_KEYS: at('keys'), ORCHARD_KEY: '', ORCHARD_FOLDER: '' };
  const run = (key, folder, argv) => spawnSync(process.execPath, ['--disallow-code-generation-from-strings', BIN, '--store', at('store'), '--folder', at(folder), '--key', key, ...argv], { cwd: at(), env, encoding: 'utf8', timeout: 60000 });
  const as = (key, folder, ...argv) => {
    const r = run(key, folder, [...argv, '--json']);
    return { exit: r.status, ...JSON.parse(r.stdout || r.stderr) };
  };
  const ok = (key, folder, ...argv) => {
    const r = as(key, folder, ...argv);
    assert.equal(r.exit, 0, `${argv.join(' ')}: ${JSON.stringify(r)}`);
    return r.result;
  };
  const w = {
    ok,
    call: as,
    text: (folder, ...argv) => {
      const r = run('owner', folder, argv);
      return { exit: r.status, said: r.stdout + r.stderr };
    },
    put: (folder, rel, text) => fs.writeFileSync(at(folder, rel), text),
    drop: (folder, rel) => fs.rmSync(at(folder, rel)),
    get: (folder, rel) => fs.readFileSync(at(folder, rel), 'utf8'),
    read: (folder, line, ...more) => ok('owner', folder, 'read', '--line', line, '--reason', 'a change for the test', ...more),
    // What a line holds, as { path: text }, written into a new folder.
    holds: (line) => {
      const out = fs.mkdtempSync(at('look-'));
      ok('owner', path.basename(out), 'checkout', '--at', line, '--read-only');
      return Object.fromEntries(fs.readdirSync(out).filter((f) => f !== '.orchard').sort().map((f) => [f, fs.readFileSync(path.join(out, f), 'utf8')]));
    },
  };
  ok('owner', 'one', 'key', 'make', 'owner');
  ok('owner', 'one', 'init', '--name', name, '--class', 'internal');
  ok('owner', 'one', 'rules', 'set', 'trusted=owner');
  return w;
}

test('line A, line B, line A again, and on: every read lands', () => {
  const w = world('switch');
  w.put('one', 'a.txt', 'one\n');
  assert.equal(w.read('one', 'main').state, 'landed');
  w.put('one', 'own.txt', '1\n');
  assert.equal(w.read('one', 'own').state, 'landed');
  w.put('one', 'shared.txt', '1\n');
  assert.equal(w.read('one', 'shared').state, 'landed');
  for (const [n, line] of ['own', 'shared', 'own', 'main', 'own'].entries()) {
    w.put('one', 'own.txt', `${n + 2}\n`);
    const r = w.read('one', line);
    assert.equal(r.state, 'landed', `read ${n + 1}, to ${line}: ${JSON.stringify(r)}`);
  }
  assert.deepEqual(w.holds('own'), { 'a.txt': 'one\n', 'own.txt': '6\n', 'shared.txt': '1\n' });
  assert.deepEqual(w.holds('shared'), { 'a.txt': 'one\n', 'own.txt': '3\n', 'shared.txt': '1\n' });
});

test('back on line A, the work that others landed there meanwhile stays', () => {
  const w = world('others');
  w.put('one', 'a.txt', 'one\n');
  w.put('one', 'b.txt', 'one\n');
  w.read('one', 'main');
  w.put('one', 'a.txt', 'two\n');
  w.read('one', 'own');
  w.ok('owner', 'two', 'checkout', '--at', 'main');
  w.put('two', 'b.txt', 'of another folder\n');
  w.put('two', 'c.txt', 'new, of another folder\n');
  // (One line has one editing folder on a computer, so the second folder offers its work.)
  w.read('two', 'other');
  assert.equal(w.ok('owner', 'two', 'propose', '--from', 'other', '--to', 'main', '--reason', 'the work of the other folder').state, 'landed');
  w.put('one', 'a.txt', 'three\n');
  assert.equal(w.read('one', 'main').state, 'landed');
  assert.deepEqual(w.holds('main'), { 'a.txt': 'three\n', 'b.txt': 'of another folder\n', 'c.txt': 'new, of another folder\n' });
});

test('a checkout starts the memory of the lines again', () => {
  const w = world('fresh');
  w.put('one', 'a.txt', 'one\n');
  w.read('one', 'main');
  w.put('one', 'a.txt', 'two\n');
  w.read('one', 'own');
  w.ok('owner', 'one', 'checkout', '--at', 'main');
  assert.equal(w.get('one', 'a.txt'), 'one\n');
  w.put('one', 'b.txt', 'one\n');
  // The folder was made from "main" again and holds the old a.txt. It must not take the
  // newer a.txt of "own" back.
  assert.equal(w.read('one', 'own').state, 'landed');
  assert.deepEqual(w.holds('own'), { 'a.txt': 'two\n', 'b.txt': 'one\n' });
});

test('read --replace: the folder is the truth of the line, from any folder', () => {
  const w = world('replace');
  w.put('one', 'a.txt', 'one\n');
  w.put('one', 'gone.txt', 'one\n');
  w.read('one', 'own');
  // A folder that knows nothing of the line.
  w.put('two', 'a.txt', 'two\n');
  w.put('two', 'new.txt', 'two\n');
  const plain = w.call('owner', 'two', 'read', '--line', 'own', '--reason', 'without the option');
  assert.equal(plain.exit, 2);
  assert.equal(plain.result.state, 'conflict');
  assert.deepEqual(w.holds('own'), { 'a.txt': 'one\n', 'gone.txt': 'one\n' });
  // After that conflict the folder counts as a folder of the line. The option still works.
  assert.equal(w.read('two', 'own', '--replace').state, 'landed');
  assert.deepEqual(w.holds('own'), { 'a.txt': 'two\n', 'new.txt': 'two\n' });
  // And with nothing to change it changes nothing.
  assert.equal(w.read('two', 'own', '--replace').state, 'nothing-to-do');
});

test('read --replace never deletes a file that this key may not read', () => {
  const w = world('closed');
  w.put('one', 'a.txt', 'one\n');
  w.put('one', 'pay.txt', 'closed\n');
  w.read('one', 'main');
  const sam = w.ok('sam', 'two', 'key', 'make', 'sam');
  w.ok('owner', 'one', 'key', 'add', '--public', sam.public, '--person', 'sam');
  w.ok('owner', 'one', 'builder', 'add', sam.key, '--name', 'Sam', '--reason', 'works on the texts');
  w.ok('owner', 'one', 'access', 'set', 'write', '--person', 'owner', '--reason', 'works on all of it');
  w.ok('owner', 'one', 'access', 'set', 'write', '--person', 'sam', '--path', 'a.txt', '--reason', 'works on this text');
  w.put('two', 'a.txt', 'of sam\n');
  const r = w.call('sam', 'two', 'read', '--line', 'main', '--reason', 'the text of sam', '--replace');
  assert.equal(r.result.counts.deleted, 0, JSON.stringify(r));
  assert.equal(r.result.counts.notHere, 1);
  assert.deepEqual(r.result.held, []);
});

test('the way out that a conflict names works', () => {
  const w = world('out');
  w.put('one', 'a.txt', 'one\n');
  w.read('one', 'own');
  w.put('two', 'a.txt', 'two\n');
  const said = w.text('two', 'read', '--line', 'own', '--reason', 'a second folder');
  assert.equal(said.exit, 2, said.said);
  const step = said.said.match(/^ {2}orchard (checkout --at own --mine a\.txt)$/m);
  assert.ok(step, said.said);
  w.ok('owner', 'two', ...step[1].split(' '));
  assert.equal(w.get('two', 'a.txt'), 'two\n');
  assert.equal(w.read('two', 'own').state, 'landed');
  assert.deepEqual(w.holds('own'), { 'a.txt': 'two\n' });
});
