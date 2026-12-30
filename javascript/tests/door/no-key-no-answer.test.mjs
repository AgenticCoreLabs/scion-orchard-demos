// WHAT A STRANGER GETS. Someone without a key of the store learns nothing about hidden text
// and leaves no row in a log; a key of a model goes only to the host it belongs to; a list of
// refused logins that is not there stops the server; a crafted ignore line stops nothing.
//
// Run: node --test test/door/no-key-no-answer.test.mjs

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { idToBytes } from '../../../../scion-orchard-js/src/base/hash.mjs';
import { openOutbound } from '../../../../scion-orchard-js/src/boundary/outbound.mjs';
import { keyEvent, setRules } from '../../../../scion-orchard-js/src/door/door.mjs';
import { makeKeyEvent, makeRequest, makeRules } from '../../../../scion-orchard-js/src/door/request.mjs';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { companyLogin } from '../../../../scion-orchard-js/src/server/auth.mjs';
import { detectProvider, keyFor, providerHeaders } from '../../../../scion-orchard-js/src/server/model-link.mjs';
import { generateKey, loadKeyFile } from '../../../../scion-orchard-js/src/truth/keys.mjs';
import { readRef } from '../../../../scion-orchard-js/src/truth/refs.mjs';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';
import { isIgnored, parseIgnore } from '../../../../scion-orchard-js/src/work/ignore.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-stranger-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

const HIDDEN = 'The quiet merger with Blue Heron closes on the ninth of May.';
const OTHER = 'Our office plants need fresh water every Monday and each Thursday.';

// A store with one hidden file, its owner, an admin, and a key that was revoked.
async function hiddenStore() {
  const work = path.join(tmp, 'work');
  const keys = path.join(tmp, 'keys');
  fs.mkdirSync(work, { recursive: true });
  const ok = async (key, ...argv) => {
    const r = await run(['--json', '--store', path.join(tmp, 'store'), '--keys', keys, '--folder', work, '--key', key, ...argv], { cwd: work, vars: { ORCHARD_KEY_PASSPHRASE: '' } });
    assert.equal(r.exit, 0, `${argv.join(' ')}: ${r.out}${r.err}`);
    return JSON.parse(r.out).result;
  };
  await ok('owner', 'key', 'make', 'owner');
  await ok('owner', 'init', '--name', 'stranger', '--class', 'code');
  const add = async (name, ...more) => {
    const k = await ok('owner', 'key', 'make', name);
    await ok('owner', 'key', 'add', '--public', k.public, '--person', `p-${name}`, ...more);
    return k;
  };
  const vault = Buffer.from(crypto.generateKeyPairSync('x25519').publicKey.export({ format: 'jwk' }).x, 'base64url').toString('hex');
  await add('chief', '--role', 'admin', '--vault', vault);
  await add('gone');
  const signer = (name) => loadKeyFile(path.join(keys, fs.readdirSync(keys).find((f) => f.startsWith(`${name}.`))));
  fs.writeFileSync(path.join(work, 'note.txt'), `${HIDDEN}\nA second line that is hidden as well.\n`);
  await ok('owner', 'read', '--line', 'work', '--reason', 'a note that is hidden later');
  const store = openStore(path.join(tmp, 'store'), { readOnly: true });
  const id = store.trees.get(store.rootOf(readRef(store, 'work').target), 'note.txt').hash;
  store.close();
  await ok('chief', 'hide', id, '--why', 'a private note, not for all');
  await ok('owner', 'key', 'revoke', signer('gone').keyId, '--why', 'left the company');
  return { store: openStore(path.join(tmp, 'store')), signer };
}

const codeOf = (fn) => {
  try {
    fn();
    return 'taken';
  } catch (err) {
    return err.code;
  }
};

test('with no good signature nobody is told that a text is hidden; who may ask still is', async () => {
  const { store, signer } = await hiddenStore();
  try {
    const now = Date.now();
    const stranger = generateKey().signer;
    const junk = [[stranger.keyId, Buffer.alloc(64)]];
    const target = signer('chief').keyId;
    const event = (who, why) => codeOf(() => keyEvent(store, who ? makeKeyEvent(store, who, 'revoke', { id: target, why }, now) : { kind: 'revoke', body: { id: idToBytes(target, 'key'), why }, time: now, signatures: junk }, now));
    const rules = (who, word) => codeOf(() => setRules(store, who ? makeRules(store, who, { 'lines.guarded': ['main', word] }, now) : { rules: { 'lines.guarded': ['main', word] }, time: now, keysSeq: store.records.head('keys').seq, signatures: junk }, now));
    for (const ask of [event, rules]) {
      for (const who of [null, stranger]) {
        assert.match(ask(who, HIDDEN), /^(NOT_ALLOWED|BAD_SIGNATURE|USAGE)$/);
        assert.equal(ask(who, HIDDEN), ask(who, OTHER), 'the hidden line and any other line get the same answer');
      }
    }
    // The check itself still stands for the ones who may do it.
    assert.equal(event(signer('owner'), HIDDEN), 'HIDDEN_CONTENT');
    assert.equal(rules(signer('owner'), 'release/*'), 'taken');

    // The outbound log: a stranger and a wrong signature leave no row, a revoked key does.
    const rows = () => store.records.head('outbound').seq;
    const send = (request) => codeOf(() => openOutbound(store, request, { now, transport: () => {} }));
    const start = rows();
    for (let i = 0; i < 5; i++) assert.equal(send(makeRequest(stranger, 'send', store.id, { door: 'git', at: now + i })), 'NOT_ALLOWED');
    const forged = makeRequest(stranger, 'send', store.id, { door: 'git', at: now });
    forged.sigs = [[signer('owner').keyId, forged.sigs[0][1]]];
    assert.equal(send(forged), 'BAD_SIGNATURE');
    for (const broken of [null, {}, { body: Buffer.from('x'), sigs: [] }, { body: Buffer.from('x'), sigs: [null] }, { body: Buffer.from('x'), sigs: [['k', 'x']] }]) assert.notEqual(send(broken), 'taken');
    assert.equal(rows(), start, 'no row was written for a stranger');
    assert.notEqual(send(makeRequest(signer('gone'), 'send', store.id, { door: 'git', at: now })), 'taken');
    assert.equal(rows(), start + 1, 'the refusal of a key the store knows is written down');
  } finally {
    store.close();
  }
});

test('the key of a model goes only to the host it belongs to', () => {
  const vars = { OPENAI_API_KEY: 'key-o', ANTHROPIC_API_KEY: 'key-a', GEMINI_API_KEY: 'key-g' };
  const at = (address, more = {}) => keyFor(address, { vars: { ...vars, ...more } });
  assert.equal(at('https://api.openai.com/v1/chat/completions'), 'key-o');
  assert.equal(at('https://API.anthropic.com/v1/messages'), 'key-a');
  assert.equal(at('https://generativelanguage.googleapis.com/v1beta/models/x:generateContent'), 'key-g');
  for (const address of [
    'http://127.0.0.1:8080/v1/messages', 'http://127.0.0.1:8080/v1/chat/completions', 'https://models.example.com/v1/messages',
    'https://api.openai.com.example.com/v1/chat/completions', 'https://example.com/api.openai.com', 'https://xapi.anthropic.com/v1/messages',
    'https://example.com/v1/x:generateContent', 'http://api.openai.com/v1/chat/completions', 'https://api.openai.com:8443/v1/chat/completions',
    'https://api.openai.com@example.com/v1/chat/completions', 'https://example.com\\api.openai.com/', 'not an address', '',
  ]) assert.equal(at(address), '', address);
  // The shape is still found by the path, so such a server works, without a key.
  assert.equal(detectProvider('https://models.example.com/v1/messages'), 'anthropic');
  assert.deepEqual(providerHeaders('anthropic', 'https://models.example.com/v1/messages', { vars }), { 'anthropic-version': '2023-06-01' });
  // The one key for any other server needs the name of that server.
  const own = { ORCHARD_LLM_API_KEY: 'key-x' };
  assert.throws(() => at('https://models.example.com/v1/messages', own), (err) => err.code === 'USAGE' && !err.message.includes('key-x'));
  own.ORCHARD_LLM_API_KEY_HOST = 'models.example.com';
  assert.equal(at('https://models.example.com/v1/messages', own), 'key-x');
  assert.equal(at('https://other.example.com/v1/messages', own), '');
  assert.equal(at('https://api.openai.com/v1/chat/completions', own), 'key-o');
  assert.equal(at('http://127.0.0.1:8080/ask', { ...own, ORCHARD_LLM_API_KEY_HOST: '127.0.0.1:8080' }), 'key-x');
  assert.equal(at('http://127.0.0.1:9090/ask', { ...own, ORCHARD_LLM_API_KEY_HOST: '127.0.0.1:8080' }), '');
});

test('a list of refused logins that is named but not there stops the server', () => {
  const jwksFile = path.join(tmp, 'jwks.json');
  fs.writeFileSync(jwksFile, JSON.stringify({ keys: [crypto.generateKeyPairSync('ed25519').publicKey.export({ format: 'jwk' })] }));
  const want = { issuer: 'https://login.example.test', audience: 'orchard', jwksFile, clock: Date.now };
  const denylistFile = path.join(tmp, 'refused.txt');
  assert.throws(() => companyLogin({ ...want, denylistFile }), (err) => err.code === 'USAGE' && err.message.includes('refused.txt'));
  fs.writeFileSync(denylistFile, '');
  assert.ok(companyLogin({ ...want, denylistFile }));
  assert.ok(companyLogin(want), 'without a list the server starts as before');
});

test('ignore patterns: every kind of step, and a crafted line that ends at once', () => {
  const fits = (pattern, rel) => parseIgnore(pattern, '.gitignore')[0].re.test(rel);
  for (const [pattern, yes, no] of [
    ['*.log', ['a.log', 'x/y/a.log', '.log'], ['a.logs', 'a.log/b']],
    ['/build', ['build'], ['x/build', 'builds']],
    ['docs/*.md', ['docs/a.md'], ['docs/x/a.md', 'x/docs/a.md']],
    ['**/cache', ['cache', 'a/cache', 'a/b/cache'], ['acache', 'a/cache/b']],
    ['a/**/b', ['a/b', 'a/x/b', 'a/x/y/b'], ['a//b', 'ab', 'a/xb']],
    ['out/**', ['out/a', 'out/a/b'], ['out', 'xout/a']],
    ['a**b', ['ab', 'axxb'], ['a/b']],
    ['fil?.[ch]', ['file.c', 'x/file.h'], ['fil.c', 'file.o', 'fil/.c']],
    ['[!a]x', ['bx'], ['ax', '/x']],
    ['v[[:digit:]]', ['v1'], ['va']],
    ['\\*x', ['*x'], ['ax']],
    ['[ab', ['[ab'], ['a']],
  ]) {
    for (const rel of yes) assert.ok(fits(pattern, rel), `${pattern} should fit ${rel}`);
    for (const rel of no) assert.ok(!fits(pattern, rel), `${pattern} should not fit ${rel}`);
  }
  const dir = path.join(tmp, 'crafted');
  fs.mkdirSync(dir);
  fs.writeFileSync(path.join(dir, '.gitignore'), `${'*a'.repeat(40)}b\n${'**/'.repeat(40)}b\n`);
  const started = process.hrtime.bigint();
  assert.equal(isIgnored(dir, `${'a/'.repeat(60)}${'a'.repeat(200)}`, { isDir: false }), false);
  assert.ok(Number(process.hrtime.bigint() - started) / 1e6 < 2000, 'a crafted line takes no time');
});
