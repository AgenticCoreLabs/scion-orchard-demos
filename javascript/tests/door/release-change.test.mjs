// THE RELEASE OF A CHANGE MADE FROM TIGHTER MATERIAL ("orchard release").
//
// What is tested: a file made from a notes store is refused in an internal store; the refusal
// says how to get it released; the change is written into a file (--packet-out), a person with
// the right releases exactly that change, and the same command then lands it. Another change
// is not released with it, and without the right nobody releases.
//
// Run: node --test test/door/release-change.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-release-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));
const at = (...p) => path.join(tmp, ...p);

async function call(key, store, ...argv) {
  const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
  const r = await run(['--json', '--store', at(store), '--keys', at('keys'), '--folder', at(`${store}-files`), '--key', key, ...argv], { cwd: tmp, vars });
  return { exit: r.exit, ...JSON.parse(r.out || r.err) };
}
async function ok(...words) {
  const r = await call(...words);
  assert.equal(r.exit, 0, `${words.join(' ')}: ${JSON.stringify(r)}`);
  return r.result;
}

test('a change made from notes material lands in an internal store once it is released', async () => {
  for (const f of ['shop-files', 'team-files']) fs.mkdirSync(at(f));
  const own = await ok('owner', 'shop', 'key', 'make', 'owner');
  const ann = await ok('ann', 'shop', 'key', 'make', 'ann');
  await ok('owner', 'shop', 'init', '--name', 'shop', '--class', 'internal');
  await ok('owner', 'shop', 'rules', 'set', 'trusted=owner');
  await ok('owner', 'shop', 'key', 'add', '--public', ann.public, '--person', 'ann');
  await ok('owner', 'team', 'init', '--name', 'team', '--class', 'notes');
  await ok('owner', 'team', 'rules', 'set', 'trusted=owner');
  fs.writeFileSync(at('team-files', 'plan.md'), '# Plan\nThe plan of the team for the year.\n');
  await ok('owner', 'team', 'read', '--reason', 'the plan of the team');
  await ok('owner', 'shop', 'team', 'add', 'core', '--reason', 'the main team');
  await ok('owner', 'shop', 'store', 'add', at('team'), '--store-kind', 'notes', '--team', 'core', '--name', 'team', '--reason', 'the notes of the team');

  fs.writeFileSync(at('sum.md'), 'A short sum of the plan.\n');
  const add = ['--with', at('team'), 'myfiles', 'add', at('sum.md'), '--source', 'team:plan.md', '--reason', 'made from the plan'];
  const refused = await call('owner', 'shop', ...add);
  assert.equal(refused.error.code, 'NOT_ALLOWED');
  assert.match(refused.error.message, /--packet-out FILE/);

  const file = at('sum.packet');
  const written = await ok('owner', 'shop', ...add, '--packet-out', file);
  assert.equal(written.state, 'written');
  assert.equal(written.label, 'notes');
  assert.equal((await call('owner', 'shop', ...add, '--packet-out', file)).error.code, 'USAGE', 'an old file is never written over');
  assert.equal((await call('owner', 'shop', ...add)).error.code, 'NOT_ALLOWED', 'the file alone releases nothing');

  const release = ['release', '--packet', file, '--why', 'this sum may be kept in the shop store'];
  assert.equal((await call('ann', 'shop', ...release)).error.code, 'NOT_ALLOWED', 'ann does not hold the right');
  await ok('owner', 'shop', 'key', 'change', own.key || own.id, '--give-right', 'release-notes');
  const released = await ok('owner', 'shop', ...release);
  assert.equal(released.packet, written.packet);

  // Another text is another change: it was not released.
  fs.writeFileSync(at('other.md'), 'Another sum of the plan.\n');
  const other = add.map((w) => (w === at('sum.md') ? at('other.md') : w));
  assert.equal((await call('owner', 'shop', ...other)).error.code, 'NOT_ALLOWED');

  const landed = await ok('owner', 'shop', ...add);
  assert.equal(landed.state, 'landed');
  assert.equal((await ok('owner', 'shop', 'verify')).ok, true);
});
