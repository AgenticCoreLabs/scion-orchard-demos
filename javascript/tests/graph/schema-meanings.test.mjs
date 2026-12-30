// WHAT THE DATA MEANS, HANDED ON: the meaning of a table reaches the context of a piece with
// whether a person checked it; a change says which checks it made out of date and what uses
// the table; the person who checked it is told, and nobody else. Each part is also tried the
// wrong way: a file that may not be read, an outside model, a view whose words stayed.
//
// Run: node --test test/graph/schema-meanings.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { contextFor } from '../../../../scion-orchard-js/src/graph/context.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-meanings-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

const VIEW = 'db/active_customers.sql';
const view = (says, counts) => `-- @business-def An active customer bought something in the last ${says} days.\nCREATE VIEW active_customers AS\n  SELECT customer_id FROM orders o -- the paid ones\n  WHERE o.ordered_at > CURRENT_DATE - INTERVAL '${counts} days'\n`;

// A shop: owner (writes, trusted), finance (checks the meanings), dev.
async function shop(name) {
  const dir = path.join(tmp, name);
  const work = path.join(dir, 'work');
  const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };
  fs.mkdirSync(dir, { recursive: true });
  const go = async (key, json, argv) => {
    const r = await run([...(json ? ['--json'] : []), '--store', path.join(dir, 'store'), '--keys', path.join(dir, 'keys'), '--folder', work, '--key', key, ...argv], { cwd: dir, vars });
    assert.ok(r.exit === 0 || r.exit === 2, `${argv.join(' ')}: ${r.out}${r.err}`);
    return r.out;
  };
  const ok = async (key, ...argv) => JSON.parse(await go(key, true, argv)).result;
  const text = (key, ...argv) => go(key, false, argv);
  const file = (rel, body) => {
    fs.mkdirSync(path.dirname(path.join(work, rel)), { recursive: true });
    fs.writeFileSync(path.join(work, rel), body);
  };
  // Takes the folder in and gives the id of the change.
  const land = async (why, key = 'owner') => {
    await ok(key, 'read', '--reason', why);
    return /c_[0-9a-f]{64}/.exec(await go('owner', true, ['history']))[0];
  };
  file('db/orders.sql', "-- @business-def One paid order of a customer.\nCREATE TABLE orders (\n  id INTEGER PRIMARY KEY,\n  customer_id INTEGER NOT NULL, -- @pii\n  ordered_at DATE NOT NULL\n);\n");
  file(VIEW, view(90, 90));
  file('reports/discount.js', "export function discountReport(db) {\n  return db.query('SELECT customer_id FROM active_customers');\n}\n");
  await ok('owner', 'key', 'make', 'owner');
  await ok('owner', 'init', '--name', name, '--class', 'code');
  await ok('owner', 'rules', 'set', 'trusted=owner');
  for (const who of ['finance', 'dev']) {
    const k = await ok(who, 'key', 'make', who);
    await ok('owner', 'key', 'add', '--public', k.public, '--name', who, '--person', who);
  }
  await land('the first files of the shop');
  const check = (why) => ok('finance', 'schema', 'certify', 'active_customers', '--reason', why);
  const context = (who, ...more) => ok(who, 'context', 'reports/discount.js::discountReport', ...more);
  return { ok, text, file, land, check, context };
}

const notices = async (s, who) => [...(await s.text(who, 'todo', 'list')).matchAll(/checked-meaning-changed {2}(\S+)@(c_[0-9a-f]{64})/g)].map((m) => m[2]);

test('the fingerprint of a view holds its query, without comments and spacing, and is the one of the Rust version', async () => {
  const s = await shop('mark');
  const mark = async () => (await s.ok('dev', 'schema', 'show', 'active_customers')).mark;
  const first = await mark();
  assert.equal(first, '5aa04e6fa786dc2144aa78485721d684b0c2f72bf335f0a110d4d191d58b323e');
  assert.equal((await s.ok('dev', 'schema', 'show', 'orders')).mark, 'ac0ae589f1efa3cc11ae402a9abfce9f0047572825a79a821faddf88897dd19b', 'a plain table keeps the fingerprint it had before the query was part of it');
  s.file(VIEW, `-- one more comment\n\n${view(90, 90).replace('  SELECT', '\n      SELECT  /* a note */ ')}`);
  await s.land('only a comment and spacing');
  assert.equal(await mark(), first);
  s.file(VIEW, view(90, 30));
  await s.land('only the SQL counts otherwise');
  assert.notEqual(await mark(), first);
});

test('the context says what each table means and whether a person checked it, inside the budget', async () => {
  const s = await shop('context');
  let c = await s.context('dev');
  assert.match(c.text, /== what the data means ==\nactive_customers \(view, db\/active_customers\.sql:2\): An active customer bought something in the last 90 days\.\n {4}NOT CHECKED: no person has checked it yet\.\n/);
  assert.match(c.text, /orders \(table, db\/orders\.sql:2\): One paid order of a customer\.\n {4}NOT CHECKED[^\n]*\n {4}column customer_id: personal data\n/);
  await s.check('Finance agreed on 90 days');
  c = await s.context('dev');
  assert.match(c.text, /last 90 days\.\n {4}CHECKED by finance on \d{4}-\d\d-\d\d\.\n/);
  assert.deepEqual(c.meanings.map((m) => [m.table, m.checked, m.by]), [['active_customers', 'yes', 'finance'], ['orders', 'no', null]]);
  s.file(VIEW, view(60, 60));
  await s.land('active is 60 days now');
  c = await s.context('dev');
  assert.match(c.text, /last 60 days\.\n {4}OUT OF DATE: checked by finance on [^\n]*Ask a person before you rely on it\.\n/);
  for (const budget of [50, 60, 80, 100, 130, 170, 250, 400, 1000]) {
    const small = await s.context('dev', '--budget', String(budget));
    assert.ok(Buffer.byteLength(small.text) <= budget * 4, `the budget of ${budget} is kept`);
    for (const m of small.text.matchAll(/^(active_customers|orders) \((?:view|table), [^\n]*\n([^\n]*)/gm)) assert.match(m[2], /^ {4}(NOT CHECKED|CHECKED|OUT OF DATE)/, 'no meaning without its check');
    assert.equal(small.meanings.length + small.leftOut.meanings, 2, 'what did not fit is counted');
  }
});

test('a table with no words is named as one that nobody explained, and code with no table gets no such part', async () => {
  const s = await shop('silent');
  s.file('db/raw.sql', 'CREATE TABLE raw_import (id INT, blob_1 TEXT);\n');
  s.file('src/plain.js', 'export function plain() {\n  return 1;\n}\n');
  await s.land('a table with no words');
  assert.match((await s.ok('dev', 'context', 'raw_import')).text, /No meaning is written for: raw_import\. Do not guess it: ask a person\.\n/);
  s.file('db/many.sql', `${Array.from({ length: 12 }, (_, i) => `CREATE TABLE m${i} (id INT);\n`).join('')}CREATE VIEW all_m AS SELECT * FROM ${Array.from({ length: 12 }, (_, i) => `m${i}`).join(', ')};\n`);
  await s.land('twelve tables with no words');
  assert.match((await s.ok('dev', 'context', 'all_m')).text, /No meaning is written for: all_m(, m\d+){7} and 5 more\. Do not guess it/);
  const c = await s.ok('dev', 'context', 'src/plain.js::plain');
  assert.doesNotMatch(c.text, /what the data means/);
  assert.equal(c.meanings, undefined);
});

test('a change says which check it made out of date, what uses the table, and tells the checker only', async () => {
  const s = await shop('impact');
  await s.check('Finance agreed on 90 days');
  s.file(VIEW, view(60, 60));
  const change = await s.land('active is 60 days now');
  const [m] = (await s.ok('dev', 'impact', change)).meanings;
  assert.deepEqual([m.table, m.made, m.checked, m.by, m.reworded, m.gone], ['active_customers', true, 'out of date', 'finance', true, false]);
  assert.match(`${m.before} ${m.after}`, /90 days\. .*60 days\./);
  assert.deepEqual(m.usedBy, ['reports/discount.js::discountReport']);
  assert.match(await s.text('dev', 'impact', change), /active_customers {2}\(view, [^)]*\) {2}NOW OUT OF DATE: finance had checked it/);
  assert.deepEqual([await notices(s, 'finance'), await notices(s, 'dev'), await notices(s, 'owner')], [[change], [], []]);
  assert.doesNotMatch((await s.text('finance', 'todo', 'list')).match(/checked-meaning-changed[^\n]*\n[^\n]*/)[0], /active_customers|db\//, 'a notice names no table and no path');

  // Checked again: the notice goes, and the old change says so.
  await s.check('Finance agreed on 60 days');
  assert.deepEqual(await notices(s, 'finance'), []);
  assert.equal((await s.ok('dev', 'impact', change)).meanings[0].checked, 'yes');

  // The words stay and the SQL changes: the quiet mistake.
  s.file(VIEW, view(60, 30));
  const quiet = await s.land('only the SQL counts otherwise');
  const [q] = (await s.ok('dev', 'impact', quiet)).meanings;
  assert.deepEqual([q.made, q.reworded, q.checked, q.before === q.after], [true, false, 'out of date', true]);
  assert.match(await s.text('dev', 'impact', quiet), /CAREFUL: the words stayed the same, but what it holds or counts changed/);
  assert.deepEqual(await notices(s, 'finance'), [quiet]);

  // A change of something else says nothing about meanings, and the notice stays on its change.
  s.file('reports/discount.js', 'export function discountReport() {\n  return 2;\n}\n');
  const other = await s.land('the report only');
  assert.deepEqual((await s.ok('dev', 'impact', other)).meanings, []);
  assert.deepEqual(await notices(s, 'finance'), [quiet]);

  // The table goes away.
  fs.rmSync(path.join(tmp, 'impact', 'work', VIEW));
  const gone = await s.land('the view is taken out');
  const [g] = (await s.ok('dev', 'impact', gone)).meanings;
  assert.deepEqual([g.gone, g.after, g.checked], [true, null, 'out of date']);
  assert.equal((await s.ok('owner', 'verify')).ok, true);
});

test('the maker of the change is not told about it', async () => {
  const s = await shop('maker');
  await s.ok('owner', 'schema', 'certify', 'active_customers', '--reason', 'the owner checked it');
  s.file(VIEW, view(60, 60));
  await s.land('active is 60 days now');
  assert.deepEqual(await notices(s, 'owner'), []);
});

test('a table in a file that may not be read is in no context, no impact and no notice', async () => {
  const s = await shop('closed');
  await s.check('Finance agreed on 90 days');
  s.file(VIEW, view(60, 60));
  const change = await s.land('active is 60 days now');
  assert.deepEqual(await notices(s, 'finance'), [change]);
  await s.ok('owner', 'restricted', 'add', 'file', VIEW, '--reason', 'closed for everybody');
  for (const who of ['dev', 'finance']) {
    const c = await s.context(who);
    assert.doesNotMatch(c.text.replace("SELECT customer_id FROM active_customers", ''), /active_customers|An active customer/);
    assert.doesNotMatch(JSON.stringify((await s.ok(who, 'impact', change)).meanings), /active/);
    assert.deepEqual(await notices(s, who), []);
  }
});

test('nothing of the meanings is made for an outside model', () => {
  const session = { head: () => 'c_1', change: () => ({ id: 'c_1', parents: [], entries: [{ path: 'a.js', hash: 'h' }] }), files: () => [{ path: 'a.js', hash: 'h', mode: 'file' }], content: () => Buffer.from('SELECT customer_id FROM active_customers\n') };
  const made = contextFor({ name: 'far', kind: 'outside' }, { outbound: session, gate: { path: () => true }, files: ['a.js'] });
  assert.match(made.text, /active_customers/);
  assert.doesNotMatch(made.text, /what the data means/);
  assert.equal('meanings' in made, false);
});
