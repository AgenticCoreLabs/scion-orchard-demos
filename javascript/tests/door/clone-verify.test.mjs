// THE CHECK OF A CLONE ("orchard verify" on a store made with "orchard clone").
//
// A clone is thin: a content is fetched when it is asked for. What is tested: a content that
// was not fetched yet is counted and named, and is no problem; a content that is here and is
// damaged is a problem; in the store itself a missing content is a problem.
//
// Run: node --test test/door/clone-verify.test.mjs

import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test, { after } from 'node:test';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';
import { verifyStore } from '../../../../scion-orchard-js/src/truth/verify.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-clone-'));
const at = (...p) => path.join(tmp, ...p);
const env = { ...process.env, ORCHARD_STORE: '', ORCHARD_KEYS: at('keys'), ORCHARD_KEY: 'owner', ORCHARD_FOLDER: at('files') };
const words = (store, argv) => ['--disallow-code-generation-from-strings', fileURLToPath(new URL('../../../../scion-orchard-js/bin/orchard.mjs', import.meta.url)), '--store', at(store), ...argv];
let server = null;
after(async () => {
  if (server) {
    const closed = new Promise((done) => server.once('close', done));
    server.stdin.end();
    await Promise.race([closed, new Promise((done) => setTimeout(done, 15000))]);
    server.kill();
  }
  fs.rmSync(tmp, { recursive: true, force: true });
});

function call(store, ...argv) {
  const r = spawnSync(process.execPath, words(store, [...argv, '--json']), { cwd: tmp, env, encoding: 'utf8', timeout: 60000 });
  return { exit: r.status, ...JSON.parse(r.stdout || r.stderr) };
}
function ok(store, ...argv) {
  const r = call(store, ...argv);
  assert.equal(r.exit, 0, `${argv.join(' ')}: ${JSON.stringify(r)}`);
  return r.result;
}
function serve() {
  server = spawn(process.execPath, words('store', ['server', 'start']), { cwd: tmp, env, stdio: ['pipe', 'pipe', 'pipe'] });
  return new Promise((resolve, reject) => {
    let said = '';
    const timer = setTimeout(() => reject(new Error(`the server did not start: ${said.slice(0, 500)}`)), 30000);
    const look = (d) => {
      said += d;
      const url = said.match(/listens at (http:\/\/\S+)/);
      if (url) {
        clearTimeout(timer);
        resolve(url[1]);
      }
    };
    server.stdout.on('data', look);
    server.stderr.on('data', look);
  });
}

test('verify of a clone: not fetched yet is no problem, damaged is', async () => {
  fs.mkdirSync(at('files'));
  ok('store', 'key', 'make', 'owner');
  ok('store', 'init', '--name', 'shop', '--class', 'code');
  ok('store', 'rules', 'set', 'trusted=owner');
  for (const text of ['one\n', 'two\n', 'three\n']) {
    fs.writeFileSync(at('files', 'a.txt'), text);
    ok('store', 'read', '--reason', 'a change of the file');
  }
  const url = await serve();
  ok('store', 'clone', url, at('copy'));

  const thin = ok('copy', 'verify');
  assert.equal(thin.ok, true, JSON.stringify(thin.problems));
  assert.ok(thin.parts.records.counts.notFetched > 0);
  assert.ok(thin.says.some((s) => /has not fetched \d+ of the \d+ contents yet/.test(s) && s.includes('fill --history')), thin.says.join('\n'));

  // A backup must be whole: the refusal says what to do. The files of a clone are no strangers.
  const early = call('copy', 'backup', at('bk'));
  assert.equal(early.error.code, 'USAGE');
  assert.match(early.error.message, /fill --history/);
  assert.ok(!JSON.stringify(ok('copy', 'health')).includes('unknown-files'));

  // The same lack in a store that is no clone stays a problem.
  const store = openStore(at('copy'), { readOnly: true });
  try {
    const v = verifyStore(store, { deep: true });
    assert.equal(v.ok, false);
    assert.ok(v.problems.some((p) => /is named by a change and is not in the store/.test(p)));
  } finally {
    store.close();
  }

  ok('copy', 'fill', '--history');
  const full = ok('copy', 'verify');
  assert.equal(full.parts.records.counts.notFetched ?? 0, 0);
  assert.ok(!full.says.some((s) => s.includes('has not fetched')));

  ok('copy', 'backup', at('bk'));
  ok('copy', 'backup', 'check', at('bk'));

  // A content that is here and is damaged is a problem of the clone too.
  const packs = fs.readdirSync(at('copy'), { recursive: true }).map((f) => at('copy', f)).filter((f) => f.endsWith('.pack') && fs.statSync(f).size > 0);
  assert.ok(packs.length > 0, 'the contents lie in packs');
  for (const f of packs) {
    const bytes = fs.readFileSync(f);
    for (let i = Math.floor(bytes.length / 4); i < bytes.length; i += 40) bytes[i] ^= 0xff;
    fs.chmodSync(f, 0o644);
    fs.writeFileSync(f, bytes);
  }
  const hurt = call('copy', 'verify');
  assert.equal(hurt.exit, 3, JSON.stringify(hurt));
  assert.ok(hurt.result.problems.length > 0);
});
