// WHAT WAS SEALED STAYS CLOSED TO OTHERS WHEN IT IS OPENED
//
// "secret read" and "hidden read" open a sealed value into a new file. On Linux and macOS a new
// file is readable by every user of the computer unless the program says otherwise, so both
// commands make the file with the rights 0600 (its user alone).
//
// Run: node --test test/door/opened-secret-file.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-opened-secret-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

test('an opened secret and an opened hidden content are readable by their user alone', async (t) => {
  const [store, keys, folder] = ['store', 'keys', 'work'].map((d) => path.join(tmp, d));
  fs.mkdirSync(folder);
  const ok = async (key, argv) => {
    const res = await run(['--json', '--store', store, '--keys', keys, ...(key ? ['--key', key] : []), '--folder', folder, ...argv], {
      cwd: tmp,
      vars: { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: 'a test passphrase' },
    });
    assert.equal(res.exit, 0, `${argv.join(' ')}: ${res.out} ${res.err}`);
    return JSON.parse(res.out).result;
  };
  await ok(null, ['key', 'make', 'owner']);
  const admin = await ok(null, ['key', 'make', 'adm', '--with-vault']);
  await ok('owner', ['init', '--name', 'Sealed', '--class', 'code']);
  await ok('owner', ['key', 'add', '--public', admin.public, '--role', 'admin', '--vault', admin.vault, '--name', 'adm']);

  const value = `ghp_${'a1B2c3D4e5F6'.repeat(3)}`;
  fs.writeFileSync(path.join(folder, 'config.txt'), `token = "${value}"\n`);
  fs.writeFileSync(path.join(folder, 'plan.txt'), 'a plan that should never have been written down here\n');
  await ok('owner', ['read', '--line', 'work', '--reason', 'the first files']);
  const plan = await ok('owner', ['file', 'show', 'plan.txt', '--at', 'work', '--out', path.join(tmp, 'plain.txt')]);
  await ok('adm', ['hide', plan.content, '--why', 'a leaked plan']);

  const made = new Map();
  const write = fs.writeFileSync;
  t.mock.method(fs, 'writeFileSync', (file, bytes, opts) => {
    made.set(String(file), opts);
    return write(file, bytes, opts);
  });
  const { secrets } = await ok('adm', ['secret', 'list']);
  const files = [path.join(tmp, 'secret.txt'), path.join(tmp, 'hidden.txt')];
  await ok('adm', ['secret', 'read', String(secrets[0].seq), '--out', files[0]]);
  await ok('adm', ['hidden', 'read', plan.content, '--out', files[1]]);
  assert.ok(fs.readFileSync(files[0], 'utf8').includes(value));
  assert.match(fs.readFileSync(files[1], 'utf8'), /a plan that should never/);
  for (const file of files) {
    assert.equal(made.get(file)?.mode, 0o600, `${path.basename(file)} is made with rights for others`);
    if (process.platform !== 'win32') assert.equal(fs.statSync(file).mode & 0o777, 0o600);
  }
});
