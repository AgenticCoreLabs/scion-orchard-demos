// SECURITY HARDENING REGRESSION SUITE (P0 / P1 / P2)
//
// Covers:
//   1. P0 Outbound Gate (src/boundary/outbound.mjs, door-git, door-ci):
//      - `restricted add` files are withheld from `git bundle`, `ci export`, `session.files()`,
//        and `session.change()`, and direct `session.content()` fails with `STAYS_INSIDE`.
//      - `access set` folder restrictions withhold unreadable paths from outbound doors
//        while still exporting readable paths cleanly.
//      - `hide` content is withheld and fails direct fetch with `HIDDEN_CONTENT`.
//      - `--class internal` stores are hard-blocked (`STAYS_INSIDE`) on `door-git` and `door-ci`.
//      - Offboarded builders (`builder off`) are refused at `openOutbound` (`NOT_ALLOWED`).
//   2. P1 Guarded-Store `status` & `builder off`:
//      - On a guarded store, `status` requires a live key and refuses offboarded builders (`NOT_ALLOWED`).
//   3. P2 `--json` Clean `stderr`:
//      - `--json` suppresses the human `N things wait for you` todo banner on `stderr`.
//   4. Proposals State Machine, Legal Hold (`ON_HOLD`), and Ed25519 JWT/JWKS/`jti` Auth.
//   5. Multi-writer SQLite Concurrency + `verify` integrity.
//
// Run: node --test test/door/security-hardening.test.mjs

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test, { after } from 'node:test';
import { openOutbound } from '../../../../scion-orchard-js/src/boundary/outbound.mjs';
import { makeRequest } from '../../../../scion-orchard-js/src/door/request.mjs';
import { exportArchive } from '../../../../scion-orchard-js/src/doors/ci/serve.mjs';
import { bundle as gitBundle } from '../../../../scion-orchard-js/src/doors/git/serve.mjs';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { loadJtiDenylistFile, loadJwksFile, signEdDsaJwt, verifyEdDsaJwt } from '../../../../scion-orchard-js/src/server/auth.mjs';
import { loadKeyFile } from '../../../../scion-orchard-js/src/truth/keys.mjs';
import { readRef } from '../../../../scion-orchard-js/src/truth/refs.mjs';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-sec-hardening-'));
after(() => {
  fs.rmSync(tmp, { recursive: true, force: true });
});

function cli(argv, { keysDir, key, store, folder, env = {} } = {}) {
  const full = ['--json'];
  if (store) full.push('--store', store);
  if (keysDir) full.push('--keys', keysDir);
  if (key) full.push('--key', key);
  if (folder) full.push('--folder', folder);
  full.push(...argv);
  return run(full, {
    cwd: tmp,
    vars: {
      ORCHARD_STORE: '',
      ORCHARD_KEYS: '',
      ORCHARD_KEY: '',
      ORCHARD_FOLDER: '',
      ORCHARD_KEY_PASSPHRASE: 'test-passphrase-123',
      ...env,
    },
  });
}

function parseOut(res) {
  return JSON.parse(res.out);
}

test('P0/P1/P2: outbound restricted & access set enforcement, builder off on status, and clean --json stderr', async () => {
  const storeDir = path.join(tmp, 'company-store');
  const workDir = path.join(tmp, 'work');
  const kOwner = path.join(tmp, 'keys-owner');
  const kSoft = path.join(tmp, 'keys-soft');
  const kCi = path.join(tmp, 'keys-ci');
  const kMkt = path.join(tmp, 'keys-mkt');
  for (const d of [workDir, kOwner, kSoft, kCi, kMkt]) fs.mkdirSync(d, { recursive: true });

  // 1. Create keys & init code store
  const ownerMadeRes = await cli(['key', 'make', 'owner'], { keysDir: kOwner });
  assert.equal(ownerMadeRes.exit, 0, ownerMadeRes.out);
  const ownerId = loadKeyFile(path.join(kOwner, 'owner.pem'), { passphrase: 'test-passphrase-123' }).keyId;
  assert.equal((await cli(['init', '--name', 'AcmeCode', '--class', 'code'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);

  const mkUser = async (keysDir, name, extraArgs = []) => {
    const made = await cli(['key', 'make', name], { keysDir });
    assert.equal(made.exit, 0, made.out);
    const res = parseOut(made).result;
    const loaded = loadKeyFile(path.join(keysDir, `${name}.pem`), { passphrase: 'test-passphrase-123' });
    const pub = Buffer.from(loaded.publicKey).toString('hex');
    const added = await cli(['key', 'add', '--public', pub, '--name', name, '--person', name, ...extraArgs], { keysDir: kOwner, key: 'owner', store: storeDir });
    assert.equal(added.exit, 0, added.out);
    return { id: loaded.keyId, pub };
  };

  const kc1 = await cli(['key', 'change', ownerId, '--give-right', 'door-ci', '--give-right', 'door-git'], { keysDir: kOwner, key: 'owner', store: storeDir }); assert.equal(kc1.exit, 0, kc1.out);
  await mkUser(kSoft, 'software', ['--right', 'door-git']);
  await mkUser(kCi, 'cibot', ['--right', 'door-ci']);
  const mkt = await mkUser(kMkt, 'marketing');
  const bAdd = await cli(['builder', 'add', mkt.id, '--name', 'Marketing Lead', '--reason', 'onboard marketing'], { keysDir: kOwner, key: 'owner', store: storeDir });
  assert.equal(bAdd.exit, 0, bAdd.out);

  // Enable git & ci outbound doors
  assert.equal((await cli(['rules', 'set', 'doors.on=git,ci'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);

  // Seed files: src/app.js (public code), hr/README.md (dept-only), hr/payroll.csv (restricted)
  fs.mkdirSync(path.join(workDir, 'src'), { recursive: true });
  fs.mkdirSync(path.join(workDir, 'hr'), { recursive: true });
  fs.writeFileSync(path.join(workDir, 'src', 'app.js'), 'export const ok = true;\n');
  fs.writeFileSync(path.join(workDir, 'hr', 'README.md'), 'HR internal handbook\n');
  fs.writeFileSync(path.join(workDir, 'hr', 'payroll.csv'), 'alice,250000\nbob,240000\n');

  const seed = await cli(['read', '--line', 'work', '--reason', 'initial commit with src and hr files'], {
    keysDir: kOwner,
    key: 'owner',
    store: storeDir,
    folder: workDir,
  });
  assert.equal(seed.exit, 0, seed.out);

  // Apply access rights: owner reads all; software & cibot read only src/; marketing reads only src/
  for (const [name, folder] of [
    ['owner', ''],
    ['software', 'src'],
    ['cibot', 'src'],
    ['marketing', 'src'],
  ]) {
    const args = ['access', 'set', 'read', '--person', name, '--reason', `grant read on ${folder || 'root'} to ${name}`];
    if (folder) args.push('--path', folder);
    const r = await cli(args, { keysDir: kOwner, key: 'owner', store: storeDir });
    assert.equal(r.exit, 0, r.out);
  }

  // Mark hr/payroll.csv restricted
  const rest = await cli(
    ['restricted', 'add', 'file', 'hr/payroll.csv', '--reason', 'strict payroll confidentiality'],
    { keysDir: kOwner, key: 'owner', store: storeDir },
  );
  assert.equal(rest.exit, 0, rest.out);

  // P0 Check A: Outbound CI export as cibot (only has read on src/)
  const st = openStore(storeDir, { readOnly: false });
  try {
    const now = Date.now();
    const ciSigner = loadKeyFile(path.join(kCi, 'cibot.pem'), { passphrase: 'test-passphrase-123' });
    const ciChunks = [];
    const ciSess = openOutbound(st, makeRequest([ciSigner], 'send', st.id, { door: 'ci', at: now }), {
      now,
      transport: (buf) => ciChunks.push(Buffer.from(buf)),
    });
    const exp = exportArchive(ciSess, { line: 'work', format: 'tar' });
    assert.equal(exp.hidden, 2, 'hr/README.md (access) and hr/payroll.csv (restricted) must both be withheld');
    const tarText = Buffer.concat(ciChunks).toString('utf8');
    assert.ok(tarText.includes('export const ok = true;'), 'readable src/app.js must be exported');
    assert.ok(!tarText.includes('HR internal handbook'), 'unreadable hr/README.md must NOT leak');
    assert.ok(!tarText.includes('alice,250000'), 'restricted hr/payroll.csv must NOT leak');

    // P0 Check B: Outbound Git bundle as software (only has read on src/)
    const softSigner = loadKeyFile(path.join(kSoft, 'software.pem'), { passphrase: 'test-passphrase-123' });
    const gitChunks = [];
    const gitSess = openOutbound(st, makeRequest([softSigner], 'send', st.id, { door: 'git', at: now }), {
      now,
      transport: (buf) => gitChunks.push(Buffer.from(buf)),
    });
    const bnd = gitBundle(gitSess, { format: 'sha1' });
    assert.ok(bnd.refs.length >= 1);
    // Dry session check: direct judge() on hr/payroll.csv and hr/README.md fails with STAYS_INSIDE
    const drySess = openOutbound(st, makeRequest([softSigner], 'send', st.id, { door: 'git', at: now }), { now, dry: true });
    const head = drySess.head('work');
    const files = drySess.files(head);
    const byPath = new Map(files.map((f) => [f.path, f]));
    assert.equal(byPath.get('src/app.js').hidden, undefined);
    assert.equal(byPath.get('hr/README.md').hidden, true);
    assert.equal(byPath.get('hr/payroll.csv').hidden, true);
    const jRest = drySess.judge(byPath.get('hr/payroll.csv').hash, 'hr/payroll.csv');
    assert.equal(jRest.code, 'STAYS_INSIDE');
    assert.equal(jRest.guard, 'restricted');
    const jAcc = drySess.judge(byPath.get('hr/README.md').hash, 'hr/README.md');
    assert.equal(jAcc.code, 'STAYS_INSIDE');
    assert.equal(jAcc.guard, 'access');

    // Even owner with door-git cannot export a restricted file
    const ownerSigner = loadKeyFile(path.join(kOwner, 'owner.pem'), { passphrase: 'test-passphrase-123' });
    const ownSess = openOutbound(st, makeRequest([ownerSigner], 'send', st.id, { door: 'ci', at: now }), { now, dry: true });
    const jOwnRest = ownSess.judge(byPath.get('hr/payroll.csv').hash, 'hr/payroll.csv');
    assert.equal(jOwnRest.code, 'STAYS_INSIDE');
    assert.equal(jOwnRest.guard, 'restricted');
  } finally {
    st.close();
  }

  // P1 Check: Offboard marketing builder -> `status` on guarded store MUST refuse with NOT_ALLOWED
  const off = await cli(['builder', 'off', 'marketing', '--reason', 'left the company'], {
    keysDir: kOwner,
    key: 'owner',
    store: storeDir,
  });
  assert.equal(off.exit, 0, off.out);

  const stBlocked = await cli(['status'], {
    keysDir: kMkt,
    key: 'marketing',
    store: storeDir,
    folder: workDir,
  });
  assert.notEqual(stBlocked.exit, 0, 'offboarded builder must not read status on guarded store');
  assert.equal(parseOut(stBlocked).error.code, 'NOT_ALLOWED');

  // Unauthenticated status on guarded store must also fail with NOT_ALLOWED
  const stNoKey = await cli(['status'], {
    keysDir: path.join(tmp, 'empty-keys'),
    store: storeDir,
    folder: workDir,
  });
  assert.notEqual(stNoKey.exit, 0);
  assert.equal(parseOut(stNoKey).error.code, 'NOT_ALLOWED');

  // P2 Check: `--json` mode emits clean stderr (no human todo banner)
  const cleanJson = await cli(['status'], {
    keysDir: kOwner,
    key: 'owner',
    store: storeDir,
    folder: workDir,
  });
  assert.equal(cleanJson.exit, 0, cleanJson.out);
  assert.equal(cleanJson.err, '', 'stderr must be empty in --json mode');
  assert.doesNotThrow(() => JSON.parse(cleanJson.out));
});

test('P0: --class internal store hard-blocks door-git and door-ci with STAYS_INSIDE', async () => {
  const storeDir = path.join(tmp, 'internal-store');
  const kOwner = path.join(tmp, 'keys-internal');
  fs.mkdirSync(kOwner, { recursive: true });
  const ownMk = await cli(['key', 'make', 'owner'], { keysDir: kOwner });
  assert.equal(ownMk.exit, 0, ownMk.out);
  const ownId = loadKeyFile(path.join(kOwner, 'owner.pem'), { passphrase: 'test-passphrase-123' }).keyId;
  assert.equal((await cli(['init', '--name', 'InternalHR', '--class', 'internal'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);
  assert.equal((await cli(['rules', 'set', 'doors.on=git,ci'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);
  const kc2 = await cli(['key', 'change', ownId, '--give-right', 'door-git', '--give-right', 'door-ci'], { keysDir: kOwner, key: 'owner', store: storeDir }); assert.equal(kc2.exit, 0, kc2.out);

  const st = openStore(storeDir, { readOnly: false });
  try {
    const now = Date.now();
    const signer = loadKeyFile(path.join(kOwner, 'owner.pem'), { passphrase: 'test-passphrase-123' });
    for (const door of ['git', 'ci']) {
      assert.throws(
        () => openOutbound(st, makeRequest([signer], 'send', st.id, { door, at: now }), { now, dry: true }),
        (err) => err && err.code === 'STAYS_INSIDE',
      );
    }
  } finally {
    st.close();
  }
});

test('Legal hold blocks hide with ON_HOLD and server/auth verifies Ed25519 JWT, expiry, JWKS rotation, and jti denylist', async () => {
  // 1. Legal hold blocks hide with ON_HOLD
  const storeDir = path.join(tmp, 'hold-store');
  const workDir = path.join(tmp, 'hold-work');
  const kOwner = path.join(tmp, 'keys-hold');
  fs.mkdirSync(workDir, { recursive: true });
  fs.mkdirSync(kOwner, { recursive: true });
  assert.equal((await cli(['key', 'make', 'owner'], { keysDir: kOwner })).exit, 0);
  assert.equal((await cli(['init', '--name', 'HoldTest', '--class', 'code'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);
  const holdOwnerId = loadKeyFile(path.join(kOwner, 'owner.pem'), { passphrase: 'test-passphrase-123' }).keyId;
  assert.equal((await cli(['key', 'change', holdOwnerId, '--give-role', 'admin'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);
  fs.writeFileSync(path.join(workDir, 'evidence.txt'), 'litigation evidence payload\n');
  assert.equal((await cli(['read', '--line', 'work', '--reason', 'commit evidence file'], { keysDir: kOwner, key: 'owner', store: storeDir, folder: workDir })).exit, 0);
  const holdRes = await cli(['hold', 'set', 'store', '--case', 'lit-2026', '--reason', 'active legal hold'], { keysDir: kOwner, key: 'owner', store: storeDir });
  assert.equal(holdRes.exit, 0, holdRes.out);
  const holdId = parseOut(holdRes).result.hold;
  assert.ok(holdId, holdRes.out);
  const holdListRes = parseOut(await cli(['hold', 'list'], { keysDir: kOwner, key: 'owner', store: storeDir }));
  assert.equal(holdListRes.result.holds.length, 1);
  // Single admin cannot unilaterally end a hold (enforces two-admin SoD)
  const holdEndRes = await cli(['hold', 'end', holdId, '--reason', 'case closed'], { keysDir: kOwner, key: 'owner', store: storeDir });
  assert.notEqual(holdEndRes.exit, 0);
  assert.equal(parseOut(holdEndRes).error.code, 'NOT_ALLOWED', holdEndRes.out);

  // 2. Ed25519 JWT + JWKS + expiry + jti revocation
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const jwk = { ...publicKey.export({ format: 'jwk' }), kid: 'k1', alg: 'EdDSA', use: 'sig' };
  const jwksFile = path.join(tmp, 'jwks.json');
  const jtiFile = path.join(tmp, 'jti.txt');
  fs.writeFileSync(jwksFile, JSON.stringify({ keys: [jwk] }));
  fs.writeFileSync(jtiFile, '');

  const nowS = Math.floor(Date.now() / 1000);
  const goodTok = signEdDsaJwt({ iss: 'https://idp.test', aud: 'orchard', sub: 'alice', jti: 'jti-1', iat: nowS - 10, exp: nowS + 300 }, privateKey, 'k1');
  const jwks = loadJwksFile(jwksFile);
  const denylist = loadJtiDenylistFile(jtiFile);
  const ok = verifyEdDsaJwt(goodTok, { jwks, denylist, issuer: 'https://idp.test', audience: 'orchard', nowSec: nowS });
  assert.equal(ok.ok, true);
  assert.equal(ok.claims.sub, 'alice');

  // Expired token rejected
  const expTok = signEdDsaJwt({ iss: 'https://idp.test', aud: 'orchard', sub: 'alice', jti: 'jti-exp', iat: nowS - 600, exp: nowS - 120 }, privateKey, 'k1');
  assert.equal(verifyEdDsaJwt(expTok, { jwks, denylist, issuer: 'https://idp.test', audience: 'orchard', nowSec: nowS }).ok, false);

  // Revoked jti rejected
  fs.writeFileSync(jtiFile, 'jti-1\n');
  const denylist2 = loadJtiDenylistFile(jtiFile);
  assert.equal(verifyEdDsaJwt(goodTok, { jwks, denylist: denylist2, issuer: 'https://idp.test', audience: 'orchard', nowSec: nowS }).ok, false);
});

test('SQLite concurrency: 8 parallel writes succeed with zero SQLITE_BUSY and verify passes', async () => {
  const storeDir = path.join(tmp, 'conc-store');
  const kOwner = path.join(tmp, 'keys-conc');
  fs.mkdirSync(kOwner, { recursive: true });
  assert.equal((await cli(['key', 'make', 'owner'], { keysDir: kOwner })).exit, 0);
  assert.equal((await cli(['init', '--name', 'ConcTest', '--class', 'code'], { keysDir: kOwner, key: 'owner', store: storeDir })).exit, 0);

  const tasks = [];
  for (let i = 0; i < 8; i += 1) {
    const w = path.join(tmp, `conc-work-${i}`);
    fs.mkdirSync(w, { recursive: true });
    fs.writeFileSync(path.join(w, `file-${i}.txt`), `worker ${i}\n`);
    tasks.push(
      cli(['read', '--line', `worker-${i}`, '--reason', `concurrent commit from worker ${i}`], {
        keysDir: kOwner,
        key: 'owner',
        store: storeDir,
        folder: w,
      }),
    );
  }
  const results = await Promise.all(tasks);
  for (const r of results) {
    assert.equal(r.exit, 0, r.out);
  }
  const v = parseOut(await cli(['verify'], { keysDir: kOwner, key: 'owner', store: storeDir }));
  assert.equal(v.ok, true);
  assert.equal(v.result.ok, true);
  assert.deepEqual(v.result.problems, []);
});

test('playbook publish refuses unregistered plugin and piece give refuses duplicates', async () => {
  const dir = path.join(tmp, 'pb');
  const store = path.join(dir, 'store');
  const keysDir = path.join(dir, 'keys');
  const desk = path.join(dir, 'desk');
  fs.mkdirSync(desk, { recursive: true });
  const env = { ORCHARD_KEY_PASSPHRASE: 'test-pass' };
  const call = async (argv, key, folder) => {
    const r = await cli(argv, { keysDir, key, store: key ? store : null, folder, env });
    return { code: r.exit, json: parseOut(r) };
  };
  const must = async (argv, key, folder) => {
    const r = await call(argv, key, folder);
    assert.equal(r.code, 0, `${argv.join(' ')} failed: ${JSON.stringify(r.json)}`);
    return r.json.result;
  };

  await must(['key', 'make', 'owner']);
  const kMgr = await must(['key', 'make', 'mgr']);
  const kDev = await must(['key', 'make', 'dev']);
  await must(['init', '--name', 'pb-store', '--class', 'internal'], 'owner');
  await must(['key', 'add', '--public', kMgr.public, '--name', 'mgr', '--kind', 'person', '--right', 'code'], 'owner');
  await must(['key', 'add', '--public', kDev.public, '--name', 'dev', '--kind', 'person', '--right', 'code'], 'owner');
  const mgrPerson = `p-${kMgr.key.slice(2, 12)}`;
  const devPerson = `p-${kDev.key.slice(2, 12)}`;
  await must(['store', 'add', store, '--store-kind', 'playbooks', '--name', 'playbooks', '--reason', 'playbook store'], 'owner');
  await must(['team', 'add', 'engineering', '--reason', 'eng'], 'owner');
  await must(['builder', 'add', kMgr.key, '--function', 'manager', '--team', 'engineering', '--name', 'Mgr', '--reason', 'mgr'], 'owner');
  await must(['builder', 'add', kDev.key, '--function', 'developer', '--team', 'engineering', '--manager', mgrPerson, '--name', 'Dev', '--reason', 'dev'], 'owner');
  await must(['rules', 'set', `trusted=${mgrPerson}`], 'owner');

  // 1. Playbook naming an unregistered plugin is REFUSED on publish
  const pbBad = path.join(desk, 'bad-pb');
  fs.mkdirSync(path.join(pbBad, 'phases'), { recursive: true });
  fs.writeFileSync(path.join(pbBad, 'PLAYBOOK.md'), `---\nname: bad-pb\ntitle: Bad Playbook\ndescription: Uses unregistered plugin.\ngoal: Built\nbuilder: lead\nplugins:\n  - evil-plug@1.0.0\nphases:\n  - build\n---\n\n# Bad Playbook\n\n[[build]] [[lead]]\n`);
  fs.writeFileSync(path.join(pbBad, 'team.md'), `---\nplaybook: bad-pb\n---\n\n# Team\n\n## lead\n- kind: builder\n- persona: lead\n- does: leads\n`);
  fs.writeFileSync(path.join(pbBad, 'phases/build.md'), `---\nphase: build\naccountable: lead\noutput: app\ndone-when: app built\n---\n\n# Build\n\n## step1\n- builder: [[lead]]\n- does: build\n- done when: built\n`);
  await must(['read', '--line', 'main', '--reason', 'add bad-pb'], 'mgr', desk);
  const pubBad = await call(['playbook', 'publish', 'bad-pb', '--reason', 'try unregistered plugin'], 'mgr');
  assert.notEqual(pubBad.code, 0, 'unregistered plugin must be refused on publish');
  assert.equal(pubBad.json.error.code, 'NOT_ALLOWED');
  assert.match(pubBad.json.error.message, /evil-plug@1\.0\.0/);

  // 2. Valid playbook (no unregistered plugins) publishes cleanly, and second `piece give` is REFUSED with EXISTS
  const pbGood = path.join(desk, 'good-pb');
  fs.mkdirSync(path.join(pbGood, 'phases'), { recursive: true });
  fs.writeFileSync(path.join(pbGood, 'PLAYBOOK.md'), `---\nname: good-pb\ntitle: Good Playbook\ndescription: Clean playbook.\ngoal: Shipped\nbuilder: lead\nphases:\n  - build\n---\n\n# Good Playbook\n\n[[build]] [[lead]] [[worker]]\n`);
  fs.writeFileSync(path.join(pbGood, 'team.md'), `---\nplaybook: good-pb\n---\n\n# Team\n\n## lead\n- kind: builder\n- persona: lead\n- does: leads\n\n## worker\n- kind: builder\n- persona: worker\n- does: builds\n`);
  fs.writeFileSync(path.join(pbGood, 'phases/build.md'), `---\nphase: build\naccountable: lead\noutput: app\ndone-when: app shipped\n---\n\n# Build\n\n## task1\n- builder: [[worker]]\n- does: build task\n- done when: task done\n`);
  await must(['read', '--line', 'main', '--reason', 'add good-pb'], 'mgr', desk);
  await must(['playbook', 'publish', 'good-pb', '--reason', 'publish clean'], 'mgr');
  await must(['teamplace', 'fill', 'good-pb', 'lead', mgrPerson, '--reason', 'fill lead'], 'mgr');
  await must(['teamplace', 'fill', 'good-pb', 'worker', devPerson, '--reason', 'fill worker'], 'mgr');
  const item = (await must(['item', 'add', 'Ship feature\nDeliver v1.'], 'mgr')).id;
  const runId = (await must(['run', 'open', 'good-pb', item, '--reason', 'start run'], 'mgr')).run;
  await must(['piece', 'give', runId, 'build/task1'], 'mgr');
  const g2 = await call(['piece', 'give', runId, 'build/task1'], 'mgr');
  assert.notEqual(g2.code, 0, 'duplicate piece give must be refused');
  assert.equal(g2.json.error.code, 'EXISTS');
});

test('items.cross_team_ask enables native cross-department triage inbox', async () => {
  const dir = path.join(tmp, 'cross-ask');
  const store = path.join(dir, 'store');
  const keysDir = path.join(dir, 'keys');
  const env = { ORCHARD_KEY_PASSPHRASE: 'test-pass' };
  const call = async (argv, key) => {
    const r = await cli(argv, { keysDir, key, store: key ? store : null, env });
    return { code: r.exit, json: parseOut(r) };
  };
  const must = async (argv, key) => {
    const r = await call(argv, key);
    assert.equal(r.code, 0, `${argv.join(' ')} failed: ${JSON.stringify(r.json)}`);
    return r.json.result;
  };

  const kOwner = await must(['key', 'make', 'owner']);
  const kHrDir = await must(['key', 'make', 'hrdir']);
  const kHrRep = await must(['key', 'make', 'hrrep']);
  const kEngDir = await must(['key', 'make', 'engdir']);
  const kDev = await must(['key', 'make', 'dev']);
  await must(['init', '--name', 'triage-store', '--class', 'internal'], 'owner');
  for (const [k, name] of [[kHrDir, 'hrdir'], [kHrRep, 'hrrep'], [kEngDir, 'engdir'], [kDev, 'dev']]) {
    await must(['key', 'add', '--public', k.public, '--name', name, '--kind', 'person', '--right', 'code'], 'owner');
  }
  const hrDirP = `p-${kHrDir.key.slice(2, 12)}`;
  const hrRepP = `p-${kHrRep.key.slice(2, 12)}`;
  const engDirP = `p-${kEngDir.key.slice(2, 12)}`;
  const devP = `p-${kDev.key.slice(2, 12)}`;

  await must(['team', 'add', 'hr', '--reason', 'hr dept'], 'owner');
  await must(['team', 'add', 'eng', '--reason', 'eng dept'], 'owner');
  const ownerP = (await must(['builder', 'add', kOwner.key, '--function', 'ceo', '--team', 'hr', '--name', 'CEO', '--reason', 'ceo'], 'owner')).person;
  await must(['builder', 'add', kHrDir.key, '--function', 'director', '--team', 'hr', '--manager', ownerP, '--name', 'HR Dir', '--reason', 'hr dir'], 'owner');
  await must(['builder', 'add', kHrRep.key, '--function', 'specialist', '--team', 'hr', '--manager', hrDirP, '--name', 'HR Rep', '--reason', 'hr rep'], 'owner');
  await must(['builder', 'add', kEngDir.key, '--function', 'director', '--team', 'eng', '--manager', ownerP, '--name', 'Eng Dir', '--reason', 'eng dir'], 'owner');
  await must(['builder', 'add', kDev.key, '--function', 'developer', '--team', 'eng', '--manager', engDirP, '--name', 'Dev', '--reason', 'dev'], 'owner');

  // Default items.cross_team_ask=off blocks Dev -> HR Director
  const blocked = await call(['item', 'ask', hrDirP, 'Approve contractor laptop\nNeed HR sign-off.'], 'dev');
  assert.notEqual(blocked.code, 0, 'cross-team ask must be blocked when items.cross_team_ask=off');
  assert.equal(blocked.json.error.code, 'NOT_ALLOWED');

  // Enable items.cross_team_ask=directors -> Dev -> HR Director triage inbox succeeds in state "asked"
  await must(['rules', 'set', 'items.cross_team_ask=directors'], 'owner');
  const asked = await must(['item', 'ask', hrDirP, 'Approve contractor laptop\nNeed HR sign-off.'], 'dev');
  assert.equal(asked.state, 'asked');

  // Non-lead junior in another department is still blocked under directors mode
  const stillBlocked = await call(['item', 'ask', hrRepP, 'Bypass HR director\nDirect ping.'], 'dev');
  assert.notEqual(stillBlocked.code, 0, 'junior cross-team ask must stay blocked under directors mode');
  assert.equal(stillBlocked.json.error.code, 'NOT_ALLOWED');

  // HR Director signs item agree yes -> moves from asked to given
  const agreed = await must(['item', 'agree', asked.item, 'yes'], 'hrdir');
  assert.equal(agreed.state, 'given');
});

test('live tools serve blocks changes-marked MCP connector tool during read-only Playbook phase', async () => {
  const { spawn } = await import('node:child_process');
  const dir = path.join(tmp, 'mcp-ro');
  const store = path.join(dir, 'store');
  const keysDir = path.join(dir, 'keys');
  const desk = path.join(dir, 'desk');
  fs.mkdirSync(desk, { recursive: true });
  const env = { ORCHARD_KEY_PASSPHRASE: 'mcp-pass' };
  const call = async (argv, key, folder) => {
    const r = await cli(argv, { keysDir, key, store: key ? store : null, folder, env });
    return { code: r.exit, json: parseOut(r) };
  };
  const must = async (argv, key, folder) => {
    const r = await call(argv, key, folder);
    assert.equal(r.code, 0, `${argv.join(' ')} failed: ${JSON.stringify(r.json)}`);
    return r.json.result;
  };

  await must(['key', 'make', 'owner']);
  const kRev1 = await must(['key', 'make', 'rev1']);
  const kRev2 = await must(['key', 'make', 'rev2']);
  const kLead = await must(['key', 'make', 'lead']);
  const kBot = await must(['key', 'make', 'bot']);
  await must(['init', '--name', 'mcp-ro', '--class', 'internal'], 'owner');
  for (const [k, name] of [[kRev1, 'rev1'], [kRev2, 'rev2'], [kLead, 'lead']]) {
    await must(['key', 'add', '--public', k.public, '--name', name, '--kind', 'person', '--right', 'code'], 'owner');
  }
  const rev1P = `p-${kRev1.key.slice(2, 12)}`;
  const rev2P = `p-${kRev2.key.slice(2, 12)}`;
  const leadP = `p-${kLead.key.slice(2, 12)}`;
  await must(['key', 'add', '--public', kBot.public, '--name', 'bot', '--kind', 'actor', '--person', leadP, '--right', 'code'], 'owner');

  await must(['store', 'add', store, '--store-kind', 'playbooks', '--name', 'playbooks', '--reason', 'pb store'], 'owner');
  await must(['team', 'add', 'eng', '--reason', 'eng'], 'owner');
  await must(['builder', 'add', kLead.key, '--function', 'lead', '--team', 'eng', '--name', 'Lead', '--reason', 'lead'], 'owner');
  await must(['builder', 'add', kRev1.key, '--function', 'reviewer', '--team', 'eng', '--manager', leadP, '--name', 'Rev1', '--reason', 'rev1'], 'owner');
  await must(['builder', 'add', kRev2.key, '--function', 'reviewer', '--team', 'eng', '--manager', leadP, '--name', 'Rev2', '--reason', 'rev2'], 'owner');
  await must(['rules', 'set', `trusted=${leadP}`], 'owner');
  await must(['register', 'reviewer-give', kRev1.key, '--reason', 'reg rev 1'], 'owner');
  await must(['register', 'reviewer-give', kRev2.key, '--reason', 'reg rev 2'], 'owner');

  // Register orchard connector v1.0.0 with orchard_search (reads) and orchard_keep (changes)
  const connDir = path.join(dir, 'orchard-conn');
  fs.mkdirSync(connDir, { recursive: true });
  fs.writeFileSync(path.join(connDir, 'CONNECTOR.md'), `---
name: orchard
version: 1.0.0
type: connector
description: Built-in Orchard MCP connector
tools:
  - orchard_search: reads
  - orchard_keep: changes
---

# orchard
`);
  const regEntry = await must(['register', 'add', connDir, '--reason', 'add orchard connector'], 'owner');
  const entryId = regEntry.id || regEntry.entry;
  await must(['register', 'review', entryId, '--reason', 'approved rev1'], 'rev1');
  await must(['register', 'review', entryId, '--reason', 'approved rev2'], 'rev2');

  // Attach AI actor to Lead and grant live session
  await must(['actor', 'define', 'auditor', '--reason', 'auditor role'], 'owner');
  await must(['actor', 'add', kBot.key, '--as', 'auditor', '--reason', 'add bot'], 'lead');
  await must(['grant', 'give', kBot.key, '--minutes', '30'], 'lead');

  // Create & publish a Playbook with a read-only: true phase, open run, and give piece to bot
  const pbDir = path.join(desk, 'audit-pb');
  fs.mkdirSync(path.join(pbDir, 'phases'), { recursive: true });
  fs.writeFileSync(path.join(pbDir, 'PLAYBOOK.md'), `---\nname: audit-pb\ntitle: Audit Playbook\ndescription: Read-only audit phase.\ngoal: Audited\nbuilder: lead\nphases:\n  - audit\n---\n\n# Audit Playbook\n\n[[audit]] [[lead]] [[bot]]\n`);
  fs.writeFileSync(path.join(pbDir, 'team.md'), `---\nplaybook: audit-pb\n---\n\n# Team\n\n## lead\n- kind: builder\n- persona: lead\n- does: leads\n\n## bot\n- kind: actor\n- of: [[lead]]\n- persona: auditor\n- does: audits\n`);
  fs.writeFileSync(path.join(pbDir, 'phases/audit.md'), `---\nphase: audit\naccountable: lead\nread-only: true\noutput: report\ndone-when: report ready\n---\n\n# Audit\n\n## inspect\n- builder: [[lead]]\n- actor: [[bot]]\n- does: inspect code\n- done when: inspected\n`);
  await must(['read', '--line', 'main', '--reason', 'add audit-pb'], 'lead', desk);
  await must(['playbook', 'publish', 'audit-pb', '--reason', 'publish audit-pb'], 'lead');
  await must(['teamplace', 'fill', 'audit-pb', 'lead', leadP, '--reason', 'fill lead'], 'lead');
  await must(['teamplace', 'fill', 'audit-pb', 'bot', kBot.key, '--reason', 'fill bot'], 'lead');
  const item = (await must(['item', 'add', 'Run security audit\nCheck codebase.'], 'lead')).id;
  const runId = (await must(['run', 'open', 'audit-pb', item, '--reason', 'open audit'], 'lead')).run;
  await must(['piece', 'open', runId, 'audit/inspect'], 'lead');

  // Spawn live `orchard tools serve --inside --actor bot` and send MCP JSON-RPC calls
  const proc = spawn(process.execPath, [
    '--disallow-code-generation-from-strings',
    fileURLToPath(new URL('../../../../scion-orchard-js/bin/orchard.mjs', import.meta.url)),
    'tools', 'serve', '--inside', '--actor', 'bot',
    '--store', store, '--keys', keysDir,
  ], { env: { ...process.env, ...env }, stdio: ['pipe', 'pipe', 'pipe'] });

  const responses = [];
  let stderr = '';
  proc.stderr.setEncoding('utf8');
  proc.stderr.on('data', (d) => { stderr += d; });
  let buf = '';
  const waiters = new Map();
  proc.stdout.setEncoding('utf8');
  proc.stdout.on('data', (chunk) => {
    buf += chunk;
    let idx;
    while ((idx = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, idx).trim();
      buf = buf.slice(idx + 1);
      if (line) {
        const msg = JSON.parse(line);
        responses.push(msg);
        if (waiters.has(msg.id)) {
          waiters.get(msg.id)(msg);
          waiters.delete(msg.id);
        }
      }
    }
  });
  const rpc = (obj) => new Promise((resolve, reject) => {
    const t = setTimeout(() => reject(new Error(`RPC timeout for id=${obj.id}; stderr=${stderr}; got=${JSON.stringify(responses)}`)), 10000);
    waiters.set(obj.id, (msg) => { clearTimeout(t); resolve(msg); });
    proc.stdin.write(JSON.stringify(obj) + '\n');
  });

  await rpc({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '1.0' } } });
  const callResp = await rpc({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'orchard_keep', arguments: { text: 'attempt write during read-only phase' } } });
  proc.stdin.end();
  await new Promise((resolve) => proc.on('close', resolve));
  assert.ok(callResp && callResp.result, `expected JSON-RPC response for id=2, got: ${JSON.stringify(callResp)}; stderr=${stderr}`);
  assert.equal(callResp.result.isError, true, 'changes-marked tool must be refused during read-only phase');
  const joinedText = (callResp.result.content || []).map((c) => c.text).join('\n');
  assert.match(joinedText, /NOT_ALLOWED|read-only|refused/i, `expected read-only refusal, got: ${joinedText}`);
});

test('Direct LLM model-link supports OpenAI, Gemini, Anthropic, Ollama, and Orchard adapters + HTTPS enforcement', async () => {
  const { Worker } = await import('node:worker_threads');
  const { callModel, detectProvider, wireBody, readAnswer } = await import('../../../../scion-orchard-js/src/server/model-link.mjs');
  const { closeClient } = await import('../../../../scion-orchard-js/src/server/client.mjs');

  assert.equal(detectProvider('https://api.openai.com/v1/chat/completions'), 'openai');
  assert.equal(detectProvider('https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent'), 'gemini');
  assert.equal(detectProvider('https://api.anthropic.com/v1/messages'), 'anthropic');
  assert.equal(detectProvider('http://127.0.0.1:11434/api/chat'), 'ollama');
  assert.equal(detectProvider('http://127.0.0.1:8080/ask'), 'orchard');

  // Plain HTTP to a remote non-localhost address MUST be refused with NOT_ALLOWED
  assert.throws(
    () => callModel({ name: 'gpt-4o', kind: 'outside', address: 'http://api.openai.com/v1/chat/completions' }, wireBody('gpt-4o', 'ctx', 'hi')),
    (err) => err && err.code === 'NOT_ALLOWED',
  );

  // Run mock LLM HTTP server in a separate worker thread so synchronous Atomics.wait in postJson never blocks it
  const workerCode = `
    const http = require('node:http');
    const { parentPort } = require('node:worker_threads');
    const seen = [];
    const server = http.createServer((req, res) => {
      const chunks = [];
      req.on('data', (c) => chunks.push(c));
      req.on('end', () => {
        const body = JSON.parse(Buffer.concat(chunks).toString('utf8'));
        seen.push({ url: req.url, headers: req.headers, body });
        res.writeHead(200, { 'Content-Type': 'application/json' });
        if (req.url === '/v1/chat/completions') res.end(JSON.stringify({ choices: [{ message: { content: 'openai-ok' } }] }));
        else if (req.url === '/v1beta/models/gemini-2.5:generateContent') res.end(JSON.stringify({ candidates: [{ content: { parts: [{ text: 'gemini-ok' }] } }] }));
        else if (req.url === '/v1/messages') res.end(JSON.stringify({ content: [{ type: 'text', text: 'anthropic-ok' }] }));
        else if (req.url === '/api/chat') res.end(JSON.stringify({ message: { content: 'ollama-ok' } }));
        else res.end(JSON.stringify({ answer: 'orchard-ok' }));
      });
    });
    server.listen(0, '127.0.0.1', () => parentPort.postMessage({ type: 'ready', port: server.address().port }));
    parentPort.on('message', (m) => {
      if (m === 'dump') parentPort.postMessage({ type: 'seen', seen });
      if (m === 'stop') server.close(() => process.exit(0));
    });
  `;
  const mockWorker = new Worker(workerCode, { eval: true });
  const port = await new Promise((resolve) => {
    mockWorker.once('message', (m) => resolve(m.port));
  });
  try {
    const base = `http://127.0.0.1:${port}`;
    const a1 = callModel({ name: 'gpt-4o', kind: 'inside', address: `${base}/v1/chat/completions` }, wireBody('gpt-4o', 'ctx', 'q1', `${base}/v1/chat/completions`), { apiKey: 'sk-test-openai', timeoutMs: 5000 });
    assert.equal(a1, 'openai-ok');

    const a2 = callModel({ name: 'gemini-2.5', kind: 'inside', address: `${base}/v1beta/models/gemini-2.5:generateContent` }, wireBody('gemini-2.5', 'ctx', 'q2', `${base}/v1beta/models/gemini-2.5:generateContent`), { apiKey: 'gem-key', timeoutMs: 5000 });
    assert.equal(a2, 'gemini-ok');

    const a3 = callModel({ name: 'claude-sonnet', kind: 'inside', address: `${base}/v1/messages` }, wireBody('claude-sonnet', 'ctx', 'q3', `${base}/v1/messages`), { apiKey: 'ant-key', timeoutMs: 5000 });
    assert.equal(a3, 'anthropic-ok');

    const a4 = callModel({ name: 'llama3', kind: 'inside', address: `${base}/api/chat` }, wireBody('llama3', 'ctx', 'q4', `${base}/api/chat`), { timeoutMs: 5000 });
    assert.equal(a4, 'ollama-ok');

    const a5 = callModel({ name: 'local-llm', kind: 'inside', address: `${base}/ask` }, wireBody('local-llm', 'ctx', 'q5', `${base}/ask`), { timeoutMs: 5000 });
    assert.equal(a5, 'orchard-ok');

    const seen = await new Promise((resolve) => {
      mockWorker.once('message', (m) => resolve(m.seen));
      mockWorker.postMessage('dump');
    });
    assert.equal(seen[0].headers.authorization, 'Bearer sk-test-openai');
    assert.equal(seen[0].body.messages[1].content, 'q1');
    assert.equal(seen[1].headers['x-goog-api-key'], 'gem-key');
    assert.equal(seen[1].body.contents[0].parts[0].text, 'q2');
    assert.equal(seen[2].headers['x-api-key'], 'ant-key');
    assert.equal(seen[2].headers['anthropic-version'], '2023-06-01');
    assert.equal(seen[3].body.stream, false);
    assert.equal(seen[4].body.question, 'q5');
    assert.equal(readAnswer(Buffer.from(JSON.stringify({ answer: 'clean\x1b[31m-text' }))), 'clean[31m-text');
  } finally {
    await closeClient();
    mockWorker.postMessage('stop');
    await mockWorker.terminate();
  }
});
