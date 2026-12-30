// ONE FOLDER, OVER THE SERVER. A person with a right to one folder makes no clone: a clone
// holds the records of all folders. They work with a link. What is tested: the refusal of the
// clone names the commands of the link, and these commands do what it says.
//
// Run: node --test test/door/one-folder-link.test.mjs

import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test, { after } from 'node:test';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-link-'));
const at = (...p) => path.join(tmp, ...p);
const env = { ...process.env, ORCHARD_STORE: '', ORCHARD_KEYS: at('keys'), ORCHARD_KEY: '', ORCHARD_FOLDER: at('files') };
const words = (key, store, argv) => ['--disallow-code-generation-from-strings', fileURLToPath(new URL('../../../../scion-orchard-js/bin/orchard.mjs', import.meta.url)), '--store', at(store), '--key', key, ...argv];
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

function call(key, store, ...argv) {
  const r = spawnSync(process.execPath, words(key, store, [...argv, '--json']), { cwd: tmp, env, encoding: 'utf8', timeout: 60000 });
  return { exit: r.status, ...JSON.parse(r.stdout || r.stderr) };
}
function ok(key, store, ...argv) {
  const r = call(key, store, ...argv);
  assert.equal(r.exit, 0, `${argv.join(' ')}: ${JSON.stringify(r)}`);
  return r.result;
}
function serve() {
  server = spawn(process.execPath, words('owner', 'store', ['server', 'start']), { cwd: tmp, env, stdio: ['pipe', 'pipe', 'pipe'] });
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
const put = (rel, text) => {
  fs.mkdirSync(path.dirname(at(rel)), { recursive: true });
  fs.writeFileSync(at(rel), text);
};

test('a person with one folder is told of the link, and works with it', async () => {
  put('files/sales/offers.md', '# Offers\n');
  put('files/docs/plan.md', '# The plan\n');
  ok('owner', 'store', 'key', 'make', 'owner');
  ok('owner', 'store', 'init', '--name', 'shop', '--class', 'internal');
  ok('owner', 'store', 'rules', 'set', 'trusted=owner', 'votes.required=1');
  ok('owner', 'store', 'read', '--reason', 'the first files');
  const sam = ok('sam', 'store', 'key', 'make', 'sam');
  ok('owner', 'store', 'key', 'add', '--public', sam.public, '--person', 'sam');
  ok('owner', 'store', 'builder', 'add', sam.key, '--name', 'Sam', '--reason', 'joins sales');
  ok('owner', 'store', 'access', 'set', 'write', '--person', 'sam', '--path', 'sales', '--reason', 'leads sales');
  ok('owner', 'store', 'access', 'set', 'write', '--person', 'owner', '--reason', 'works on all of it');
  const url = await serve();

  const no = call('sam', 'store', 'clone', url, at('copy'));
  assert.equal(no.error.code, 'NOT_ALLOWED');
  for (const named of ['orchard server link SERVER INTO', 'orchard link pull DIR', 'orchard link push DIR --reason TEXT']) assert.ok(no.error.message.includes(named), no.error.message);
  assert.ok(!fs.existsSync(at('copy')));

  ok('sam', 'store', 'server', 'link', url, at('link'));
  ok('sam', 'link', 'link', 'pull', at('mine'));
  assert.equal(fs.readFileSync(at('mine/sales/offers.md'), 'utf8'), '# Offers\n');
  assert.ok(!fs.existsSync(at('mine/docs')), 'the other folder is not there');

  put('mine/sales/offers.md', '# Offers\n\nTen per cent off.\n');
  const sent = ok('sam', 'link', 'link', 'push', at('mine'), '--reason', 'a new offer');
  assert.equal(sent.state, 'held', JSON.stringify(sent));
  // While it waits, his edit is his own: a pull does not write over it.
  const early = call('sam', 'link', 'link', 'pull', at('mine'));
  assert.equal(early.error?.code, 'USAGE', JSON.stringify(early));
  assert.match(fs.readFileSync(at('mine/sales/offers.md'), 'utf8'), /Ten per cent off/);
  ok('owner', 'store', 'vote', sent.proposal, 'yes');
  ok('owner', 'store', 'checkout');
  assert.match(fs.readFileSync(at('files/sales/offers.md'), 'utf8'), /Ten per cent off/);

  // It has landed, so the folder of Sam is as the line is, and he goes on.
  assert.equal(ok('sam', 'link', 'link', 'pull', at('mine')).written, 0);

  // Outside the folder nothing is taken.
  put('mine/docs/plan.md', '# My plan\n');
  const out = call('sam', 'link', 'link', 'push', at('mine'), '--reason', 'my own plan');
  assert.equal(out.error?.code, 'NOT_ALLOWED', JSON.stringify(out));
});
