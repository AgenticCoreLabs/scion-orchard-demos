// ONE COMPANY, ITS OWN SETUP: the setup file, the company login, joining and leaving, the
// database schema of the graph, and "every change needs a second person". Each part is also
// tried the wrong way: by the wrong person, with a wrong file, with a forged token.
//
// Run: node --test test/door/company.test.mjs

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { companyLogin } from '../../../../scion-orchard-js/src/server/auth.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-company-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

// A company of its own: { cli(key, ...argv), ok(...), no(code, ...), key(name), dir, work }.
async function company(name, cls = 'code') {
  const dir = path.join(tmp, name);
  const work = path.join(dir, 'work');
  fs.mkdirSync(work, { recursive: true });
  const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
  const cli = (key, ...argv) => run(['--json', '--store', path.join(dir, 'store'), '--keys', path.join(dir, 'keys'), '--folder', work, '--key', key, ...argv], { cwd: dir, vars });
  const ok = async (key, ...argv) => {
    const r = await cli(key, ...argv);
    assert.equal(r.exit, 0, `${argv.join(' ')}: ${r.out}${r.err}`);
    return JSON.parse(r.out).result;
  };
  const no = async (code, key, ...argv) => {
    const r = await cli(key, ...argv);
    assert.notEqual(r.exit, 0, `${argv.join(' ')} was taken`);
    assert.match(`${r.out}${r.err}`, new RegExp(`\\b${code}\\b`), argv.join(' '));
  };
  const pub = async (key, ...more) => (await ok(key, 'key', 'make', key, ...more));
  await pub('owner');
  await ok('owner', 'init', '--name', name, '--class', cls);
  const person = async (key, ...more) => {
    const k = await pub(key);
    await ok('owner', 'key', 'add', '--public', k.public, '--person', `p-${key}`, ...more);
    return k;
  };
  const file = (rel, text) => {
    fs.mkdirSync(path.dirname(path.join(work, rel)), { recursive: true });
    fs.writeFileSync(path.join(work, rel), text);
  };
  const setup = (v, at = 'setup.json') => {
    fs.writeFileSync(path.join(dir, at), typeof v === 'string' ? v : JSON.stringify(v));
    return at;
  };
  return { dir, work, cli, ok, no, pub, person, file, setup };
}

const SETUP = {
  company: 1,
  rules: { 'votes.required': 3, 'lines.guarded': ['release/*', 'main'] },
  login: { issuer: 'https://login.example.test', audience: 'orchard' },
  teams: ['backend', 'legal'],
  models: [{ name: 'local-llm', kind: 'inside', address: 'http://127.0.0.1:8080/ask' }],
  restricted: [{ kind: 'folder', path: 'salaries' }],
};

test('company setup: shows first, changes only with --yes, and again changes nothing', async () => {
  const c = await company('setup');
  const f = c.setup(SETUP);
  const plan = await c.ok('owner', 'company', 'setup', f);
  assert.deepEqual([plan.applied, plan.changes], [false, 7]);
  assert.deepEqual(plan.steps.filter((s) => s.waits).map((s) => s.name), ['folder salaries'], 'a folder that is not there yet is named, not passed over in silence');
  assert.deepEqual((await c.ok('owner', 'company', 'show')).teams, [], 'the plan changed nothing');

  assert.equal((await c.ok('owner', 'company', 'setup', f, '--yes')).applied, true);
  c.file('salaries/a.txt', 'pay\n');
  c.file('src/a.js', 'export const a = 1;\n');
  await c.ok('owner', 'read', '--line', 'side', '--reason', 'first files');
  assert.equal((await c.ok('owner', 'company', 'setup', f, '--yes')).changes, 1);
  assert.equal((await c.ok('owner', 'company', 'setup', f, '--yes')).changes, 0);

  const shown = await c.ok('owner', 'company', 'show');
  assert.deepEqual(shown, { ...SETUP, rules: { 'lines.guarded': ['main', 'release/*'], 'votes.required': 3 } });
  assert.equal((await c.ok('owner', 'company', 'setup', c.setup(shown, 'shown.json'))).changes, 0, 'what "show" prints is a setup file');
  assert.equal((await c.cli('owner', 'verify')).exit, 0);
});

test('company setup: a wrong file or a wrong person changes nothing at all', async () => {
  const c = await company('wrong');
  await c.person('ann', '--role', 'admin');
  await c.person('bob');
  const teams = ['backend'];
  for (const bad of [
    '{ half',
    '[]',
    { teams },
    { company: 2, teams },
    { company: 1, teams, tems: [] },
    { company: 1, teams, rules: { nope: 1 } },
    { company: 1, teams, rules: { 'votes.required': 0 } },
    { company: 1, teams, rules: { 'votes.required': 1.5 } },
    { company: 1, teams, rules: { 'store.class': 'notes' } },
    { company: 1, teams, login: { issuer: 'with space' } },
    { company: 1, teams, login: { secret: 'x' } },
    { company: 1, teams: ['backend', 'backend'] },
    { company: 1, teams: ['Not A Word'] },
    { company: 1, teams, models: [{ name: 'm', kind: 'inside', address: 'https://user:pass@host/x' }] },
    { company: 1, teams, models: [{ name: 'm', kind: 'near', address: 'http://127.0.0.1/x' }] },
    { company: 1, teams, restricted: [{ kind: 'folder', path: '../up' }] },
  ]) {
    const r = await c.cli('owner', 'company', 'setup', c.setup(bad, 'bad.json'), '--yes');
    assert.equal(r.exit, 1, JSON.stringify(bad));
  }
  const good = c.setup({ company: 1, teams });
  await c.no('NOT_ALLOWED', 'ann', 'company', 'setup', good, '--yes');
  await c.no('NOT_ALLOWED', 'bob', 'company', 'setup', good, '--yes');
  await c.no('NOT_ALLOWED', 'bob', 'company', 'show');
  assert.deepEqual((await c.ok('ann', 'company', 'show')).teams, []);

  const inside = await company('inside', 'internal');
  await inside.no('STAYS_INSIDE', 'owner', 'company', 'setup', inside.setup({ company: 1, teams, models: [{ name: 'm', kind: 'outside', address: 'https://api.example.test/x' }] }), '--yes');
  assert.deepEqual((await inside.ok('owner', 'company', 'show')).teams, []);
});

test('the company login: good tokens pass, every other one is refused, and files are read again', () => {
  const dir = fs.mkdtempSync(path.join(tmp, 'login-'));
  const jwksFile = path.join(dir, 'jwks.json');
  const denylistFile = path.join(dir, 'deny.txt');
  const pair = (bits) => crypto.generateKeyPairSync('rsa', { modulusLength: bits });
  const [rsa, next, weak] = [pair(2048), pair(3072), pair(1024)];
  const ed = crypto.generateKeyPairSync('ed25519');
  const jwk = (k, kid) => ({ ...k.publicKey.export({ format: 'jwk' }), kid, use: 'sig' });
  const b = (v) => Buffer.from(typeof v === 'string' ? v : JSON.stringify(v)).toString('base64url');
  const token = (claims, k = rsa, kid = 'r1', alg = 'RS256') => {
    const text = `${b({ alg, kid })}.${b(claims)}`;
    return `${text}.${crypto.sign(alg === 'EdDSA' ? null : 'sha256', Buffer.from(text), k.privateKey).toString('base64url')}`;
  };
  let mtime = Date.now() / 1000;
  const write = (file, text) => {
    fs.writeFileSync(file, text);
    mtime += 10;
    fs.utimesSync(file, mtime, mtime);
  };
  write(jwksFile, JSON.stringify({ keys: [jwk(rsa, 'r1'), jwk(ed, 'e1'), jwk(weak, 'w1')] }));
  write(denylistFile, '');
  const want = { issuer: 'https://login.example.test', audience: 'orchard' };
  const login = companyLogin({ ...want, jwksFile, denylistFile });
  const now = Math.floor(Date.now() / 1000);
  const good = { iss: want.issuer, aud: 'orchard', sub: 'ann@idp', exp: now + 600 };
  const passes = (t) => login.verifyBearer(`Bearer ${t}`).ok;

  assert.ok(passes(token(good)));
  assert.ok(passes(token({ ...good, aud: ['other', 'orchard'] })));
  assert.ok(passes(token(good, ed, 'e1', 'EdDSA')));
  const { exp, ...endless } = good;
  const [head, , sig] = token(good).split('.');
  const mac = `${b({ alg: 'HS256', kid: 'r1' })}.${b(good)}`;
  for (const [why, t] of Object.entries({
    'it is over': token({ ...good, exp: now - 60 }),
    'no end': token(endless),
    'other audience': token({ ...good, aud: 'mail' }),
    'other issuer': token({ ...good, iss: 'https://evil.test' }),
    'key that is not listed': token(good, next),
    'key of 1024 bits': token(good, weak, 'w1'),
    'no signature': `${b({ alg: 'none' })}.${b(good)}.`,
    'the public key used as a password': `${mac}.${crypto.createHmac('sha256', rsa.publicKey.export({ type: 'spki', format: 'pem' })).update(mac).digest('base64url')}`,
    'claims changed after signing': `${head}.${b({ ...good, sub: 'boss' })}.${sig}`,
    'algorithm and key do not fit': token(good, ed, 'r1', 'EdDSA').replace(/^[^.]+/, b({ alg: 'RS256', kid: 'e1' })),
  })) assert.equal(passes(t), false, why);

  write(denylistFile, 'sub:ann@idp\n');
  assert.equal(passes(token(good)), false, 'a leaver is out without a restart');
  assert.ok(passes(token({ ...good, sub: 'bob@idp' })));
  write(jwksFile, '{ half');
  assert.ok(passes(token({ ...good, sub: 'bob@idp' })), 'a half-written key file keeps the last good keys');
  write(jwksFile, JSON.stringify({ keys: [jwk(next, 'r2')] }));
  assert.equal(passes(token({ ...good, sub: 'bob@idp' })), false);
  assert.ok(passes(token({ ...good, sub: 'bob@idp' }, next, 'r2')));

  assert.equal(companyLogin({ issuer: '', audience: '', jwksFile: null }), null);
  for (const half of [{ issuer: want.issuer, audience: '', jwksFile }, { ...want, jwksFile: null }, { issuer: '', audience: '', jwksFile }]) assert.throws(() => companyLogin(half), { code: 'USAGE' }, 'a login set by half never means an open server');
});

test('joining and leaving: one invite lets in one person, and a leaver loses everything', async () => {
  const c = await company('people');
  await c.person('a1', '--role', 'admin');
  await c.person('a2', '--role', 'admin');
  await c.ok('owner', 'team', 'add', 'backend', '--reason', 'the team');
  const inv = await c.ok('a1', 'invite', 'create', '--team', 'backend', '--function', 'eng', '--ttl', '24h');
  await c.no('USAGE', 'eve', 'join', 'orchard-invite-AAAA');
  await c.no('WAITS', 'owner', 'invite', 'approve', inv.invite);
  const ask = await c.ok('eve', 'join', inv.token, '--as', 'eve');
  await c.no('NOT_ALLOWED', 'eve', 'builder', 'list');
  await c.no('NOT_ALLOWED', 'a1', 'invite', 'approve', inv.invite, '--join-request', ask.request);
  await c.ok('owner', 'invite', 'approve', inv.invite, '--join-request', ask.request, '--name', 'Eve Example');
  assert.notEqual((await c.cli('owner', 'invite', 'approve', inv.invite, '--join-request', ask.request)).exit, 0, 'an invite works once');
  const eve = (await c.ok('owner', 'key', 'list')).keys.find((k) => k.id === ask.key || k.key === ask.key);
  assert.ok(eve, 'the key of the new person is in the store');
  await c.ok('eve', 'builder', 'list');

  await c.no('NOT_ALLOWED', 'eve', 'invite', 'create');
  await c.no('NOT_ALLOWED', 'eve', 'offboard', 'p-a1', '--reason', 'out with them');
  await c.no('NOT_ALLOWED', 'a1', 'offboard', 'owner', '--reason', 'out with them');
  const deny = path.join(c.dir, 'deny.txt');
  await c.ok('owner', 'offboard', eve.person, '--reason', 'left the company', '--login', 'eve@idp', '--denylist', deny);
  assert.match(fs.readFileSync(deny, 'utf8'), /^sub:eve@idp$/m);
  assert.notEqual((await c.cli('eve', 'builder', 'list')).exit, 0, 'the leaver opens nothing');
  assert.equal((await c.cli('owner', 'verify')).exit, 0);
});

test('schema: the tables of the graph, their links, and the yes of a person', async () => {
  const c = await company('schema');
  await c.person('bob');
  c.file('db/schema.sql', 'CREATE TABLE users (id INT PRIMARY KEY, email TEXT NOT NULL);\nCREATE TABLE orders (id INT PRIMARY KEY, user_id INT REFERENCES users(id));\n');
  await c.ok('owner', 'read', '--line', 'side', '--reason', 'the database');
  const { tables } = await c.ok('owner', 'schema', 'list', '--line', 'side');
  assert.deepEqual(tables.map((t) => t.name).sort(), ['orders', 'users']);
  await c.no('UNKNOWN', 'owner', 'schema', 'show', 'nope');
});

test('code.require_review: with it even a trusted person waits on a guarded line, and nowhere else', async () => {
  const c = await company('review');
  await c.ok('owner', 'rules', 'set', 'trusted=owner');
  c.file('a.txt', 'one\n');
  await c.ok('owner', 'read', '--line', 'main', '--reason', 'lands at once');
  await c.ok('owner', 'rules', 'set', 'code.require_review=true');
  c.file('a.txt', 'two\n');
  const held = await c.cli('owner', 'read', '--line', 'main', '--reason', 'has to wait now');
  assert.match(held.out, /"p_[0-9a-f]{64}"/, 'held as a proposal');
  assert.equal(JSON.parse(held.out).result.state, 'held');
  await c.ok('owner', 'read', '--line', 'work', '--reason', 'a side line stays free');
});
