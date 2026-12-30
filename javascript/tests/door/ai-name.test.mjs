// What an AI does carries its own name, and a question goes to a model under its real name.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { Worker } from 'node:worker_threads';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-ai-name-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

// A store with one file, made by its owner "me". out(key, ...words) -> { exit, out, err }.
async function desk(name) {
  const dir = path.join(tmp, name);
  for (const who of ['me', 'helper']) fs.mkdirSync(path.join(dir, who), { recursive: true });
  fs.writeFileSync(path.join(dir, 'me', 'tax.js'), 'export function tax(p) {\n  return p * 2;\n}\n');
  const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
  const out = (key, ...argv) => run(['--store', path.join(dir, 'store'), '--keys', path.join(dir, 'keys'), '--folder', path.join(dir, key), '--key', key, ...argv], { cwd: dir, vars });
  const ok = async (key, ...argv) => {
    const r = await out(key, ...argv);
    assert.equal(r.exit, 0, `${argv.join(' ')}: ${r.out}${r.err}`);
    return r.out;
  };
  const json = async (key, ...argv) => JSON.parse(await ok(key, '--json', ...argv)).result;
  await ok('me', 'key', 'make', 'me');
  await ok('me', 'init', '--name', 'shop', '--class', 'code');
  await ok('me', 'rules', 'set', 'trusted=owner');
  await ok('me', 'read', '--reason', 'the first files');
  return { dir, out, ok, json };
}

test('a change of an AI carries the name of the AI', async () => {
  const d = await desk('name');
  const key = await d.json('me', 'key', 'make', 'helper');
  await d.ok('me', 'key', 'add', '--public', key.public, '--name', 'helper', '--kind', 'actor', '--person', 'owner');
  await d.ok('me', 'actor', 'define', 'helper', '--reason', 'helps with code');
  await d.ok('me', 'actor', 'add', key.key, '--as', 'helper', '--reason', 'my AI helper');
  await d.ok('me', 'access', 'set', 'write', '--person', 'owner', '--reason', 'only I use it');
  await d.ok('me', 'grant', 'give', key.key, '--minutes', '30');
  const line = 'actor/owner/helper';
  await d.ok('helper', 'checkout');
  fs.writeFileSync(path.join(d.dir, 'helper', 'tax.js'), 'export function tax(p) {\n  return p * 3;\n}\n');
  await d.ok('helper', 'read', '--line', line, '--reason', 'tax by three');
  await d.ok('helper', 'propose', '--from', line, '--reason', 'please take it');

  const AI = 'helper (AI of owner)';
  const history = await d.ok('me', 'history', '--at', line);
  const [ofAi, ofPerson] = history.split(/^(?=c_)/m);
  assert.ok(ofAi.includes(`  ${AI}  `) && ofAi.includes('tax by three'), history);
  assert.ok(ofPerson.includes('  owner  ') && !ofPerson.includes('AI of'), history);

  const list = await d.ok('me', 'proposal', 'list');
  assert.ok(list.includes(`on "main" by ${AI}  `), list);
  const proposal = /p_[0-9a-f]{64}/.exec(list)[0];
  assert.match(await d.ok('me', 'proposal', 'show', proposal), /helper/);

  const { changes } = await d.json('me', 'history', '--at', line);
  assert.deepEqual(changes.map((c) => [c.person, c.actor]), [['owner', 'helper'], ['owner', null]]);
  const p = await d.json('me', 'proposal', 'show', proposal);
  assert.deepEqual([p.by, p.actor], ['owner', 'helper']);

  const change = await d.ok('me', 'change', 'show', changes[0].change);
  assert.ok(change.includes(`made by ${AI} (key `), change);
  const blame = await d.ok('me', 'blame', 'tax.js', '--at', line);
  const rows = blame.split('\n');
  assert.ok(rows[1].includes(AI) && rows[1].includes('p * 3'), blame);
  assert.ok(rows[0].includes(' owner ') && !rows[0].includes('AI of'), blame);
  assert.ok((await d.ok('me', 'file', 'list', '--at', line)).includes(AI));
  assert.ok((await d.ok('me', 'file', 'versions', 'tax.js', '--at', line)).includes(AI));
  assert.ok((await d.ok('me', 'line', 'moves', line)).includes(AI));

  // The vote of an AI counts nothing, and the answer says so.
  const vote = await d.ok('helper', 'vote', proposal, 'yes');
  assert.match(vote, /The vote of an AI is kept as advice and does not count\.\nYes: \(none\); no: \(none\)/);
  // The person cannot vote for the own AI. Who is on the list "trusted" is told the way that is open.
  const refused = await d.out('me', 'vote', proposal, 'yes');
  assert.notEqual(refused.exit, 0);
  assert.ok(refused.err.includes(`another person must approve it. You are on the list "trusted" of this store, so you can also bring its work in under your own name: orchard propose --from ${line} --to main --reason "..."`), refused.err);
  assert.match(await d.ok('me', 'propose', '--from', line, '--to', 'main', '--reason', 'I read it and it is right'), /Landed as change c_/);
  await d.ok('me', 'rules', 'set', 'trusted=');
  const plain = await d.out('me', 'vote', proposal, 'yes');
  assert.ok(plain.err.includes('another person must approve it') && !plain.err.includes('trusted'), plain.err);
});

// Answers as Ollama does, in a thread of its own: `ask` keeps this thread waiting.
async function smallModel() {
  const code = `
    const http = require('node:http');
    const { parentPort } = require('node:worker_threads');
    const server = http.createServer((req, res) => {
      let body = '';
      req.on('data', (part) => { body += part; });
      req.on('end', () => {
        parentPort.postMessage({ asked: JSON.parse(body) });
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ message: { content: 'It doubles the price.' } }));
      });
    });
    server.listen(0, '127.0.0.1', () => parentPort.postMessage({ port: server.address().port }));
  `;
  const worker = new Worker(code, { eval: true });
  const next = () => new Promise((done) => worker.once('message', done));
  const { port } = await next();
  return { port, asked: next(), end: () => worker.terminate() };
}

test('a model keeps its real name', async () => {
  const d = await desk('model');
  const model = await smallModel();
  try {
    await d.ok('me', 'model', 'add', 'qwen2.5:1.5b', '--inside', '--address', `http://127.0.0.1:${model.port}/api/chat`, '--reason', 'a small one');
    assert.match(await d.ok('me', 'model', 'list'), /qwen2\.5:1\.5b/);
    assert.match(await d.ok('me', 'ask', 'what does tax do?'), /It doubles the price\./);
    assert.equal((await model.asked).asked.model, 'qwen2.5:1.5b', 'the name goes out as it was given');
    assert.match(await d.ok('me', '--json', 'admin', 'log'), /"model": ?"qwen2\.5:1\.5b"/);
  } finally {
    await model.end();
  }
  const add = (name) => d.out('me', 'model', 'add', name, '--inside', '--address', 'http://127.0.0.1:1/api/chat', '--reason', 'another one');
  assert.equal((await add('team/llama3.1:8b-q4_K_M')).exit, 0);
  for (const bad of ['two words', 'name?', 'a\\b', 'a"b', ':1b']) assert.notEqual((await add(bad)).exit, 0, `the name ${bad} was taken`);
});

test('a model that is not there is named, and the advice is about it', async () => {
  const d = await desk('away');
  // A port that was free a moment ago: nobody answers there.
  const port = await new Promise((done) => {
    const s = http.createServer().listen(0, '127.0.0.1', () => {
      const at = s.address().port;
      s.close(() => done(at));
    });
  });
  await d.ok('me', 'model', 'add', 'small', '--inside', '--address', `http://127.0.0.1:${port}/api/chat`, '--reason', 'a small one');
  const r = await d.out('me', 'ask', 'what does tax do?');
  assert.equal(r.exit, 2, r.err);
  assert.ok(r.err.includes('OFFLINE') && r.err.includes('model "small"'), r.err);
  assert.ok(r.err.includes('orchard model list') && r.err.includes('--budget'), r.err);
  assert.ok(!/the server/i.test(r.err) && !r.err.includes('server status') && !r.err.includes('remote list'), r.err);
});
