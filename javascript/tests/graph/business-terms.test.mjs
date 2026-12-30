// BUSINESS WORDS AND THE PLAYBOOK THAT WAITS: a word of the company ("active customer") has a
// page with one owner, its tables and its code; only the owner checks it; the check ends by
// itself when the page, a table or the code changes. A playbook phase that names the word waits
// while it is not checked, and goes on when the owner checks it again. Off by default.
//
// The Rust version has the same tests: crates/orchard-cli/tests/business_terms.rs.
//
// Run: node --test test/graph/business-terms.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { readTermPage } from '../../../../scion-orchard-js/src/truth/terms.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-terms-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

const PAGE = 'terms/active-customer.md';
const VIEW = 'db/active_customers.sql';
const CODE = 'reports/discount.js';
const page = (days, more = '') => `---\nterm: active customer\nowner: finance\ntables: [active_customers]\ncode:\n  - ${CODE}::discountReport\n${more}---\n\n# Active customer\n\nA customer who bought something\nin the last ${days} days.\n\n## Notes\n\nSales asked for this word.\n`;
const view = (days) => `-- @business-def Customers with an order in the last ${days} days.\nCREATE VIEW active_customers AS\n  SELECT customer_id FROM orders o\n  WHERE o.ordered_at > CURRENT_DATE - INTERVAL '${days} days';\n`;
const report = (body) => `export function discountReport(db) {\n  ${body}\n}\n\nexport function sendDiscounts(db) {\n  return discountReport(db);\n}\n`;
const QUERY = "return db.query('SELECT customer_id FROM active_customers');";
const MARK = '536897f04e053a6cea29be9c50a8426721f360db2c5f1630929e079f2936c79d';

const vars = { ORCHARD_STORE: '', ORCHARD_KEYS: '', ORCHARD_KEY: '', ORCHARD_FOLDER: '', ORCHARD_KEY_PASSPHRASE: '' };

// A shop: owner (writes, trusted), finance (owns the word), dev.
async function shop(name) {
  const dir = path.join(tmp, name);
  const work = path.join(dir, 'work');
  const store = path.join(dir, 'store');
  fs.mkdirSync(dir, { recursive: true });
  const call = (at, folder, key, json, argv) => run([...(json ? ['--json'] : []), '--store', at, '--keys', path.join(dir, 'keys'), '--folder', folder, '--key', key, ...argv], { cwd: dir, vars });
  const good = async (at, folder, key, json, argv) => {
    const r = await call(at, folder, key, json, argv);
    assert.ok(r.exit === 0 || r.exit === 2, `${argv.join(' ')}: ${r.out}${r.err}`);
    return r.out;
  };
  const ok = async (key, ...argv) => JSON.parse(await good(store, work, key, true, argv)).result;
  const text = (key, ...argv) => good(store, work, key, false, argv);
  // A command that must be refused: { code, message }.
  const no = async (key, ...argv) => {
    const r = await call(store, work, key, true, argv);
    assert.ok(r.exit !== 0 && r.exit !== 2, `${argv.join(' ')} went through: ${r.out}`);
    return JSON.parse(r.out || r.err).error;
  };
  const file = (rel, body) => {
    fs.mkdirSync(path.dirname(path.join(work, rel)), { recursive: true });
    fs.writeFileSync(path.join(work, rel), body);
  };
  const land = async (why, key = 'owner') => {
    await ok(key, 'read', '--reason', why);
    return /c_[0-9a-f]{64}/.exec(await good(store, work, 'owner', true, ['history']))[0];
  };
  file('db/orders.sql', 'CREATE TABLE orders (\n  id INTEGER PRIMARY KEY,\n  customer_id INTEGER NOT NULL,\n  ordered_at DATE NOT NULL\n);\n');
  file(VIEW, view(90));
  file(CODE, report(QUERY));
  file(PAGE, page(90));
  const pubs = { owner: await ok('owner', 'key', 'make', 'owner') };
  await ok('owner', 'init', '--name', name, '--class', 'code');
  await ok('owner', 'rules', 'set', 'trusted=owner');
  for (const who of ['finance', 'dev']) {
    pubs[who] = await ok(who, 'key', 'make', who);
    await ok('owner', 'key', 'add', '--public', pubs[who].public, '--name', who, '--person', who);
  }
  await land('the first files of the shop');
  const certify = (why) => ok('finance', 'term', 'certify', 'active customer', '--reason', why);
  const show = (who = 'dev', term = 'active customer') => ok(who, 'term', 'show', term);
  return { dir, work, store, pubs, good, call, ok, no, text, file, land, certify, show };
}

const notices = async (s, who) => [...(await s.text(who, 'todo', 'list')).matchAll(/checked-meaning-changed {2}(\S+)@(c_[0-9a-f]{64})/g)].map((m) => m[2]);

test('the page of a word: keys at the top, the meaning up to the next heading, notes left out', () => {
  assert.deepEqual(readTermPage(page(90)), { term: 'active customer', owner: 'finance', tables: ['active_customers'], code: [`${CODE}::discountReport`], meaning: 'A customer who bought something in the last 90 days.' });
  assert.equal(readTermPage('# Just a note\n'), null);
  assert.equal(readTermPage('---\nowner: finance\n---\ntext\n'), null, 'no key "term": no page of a word');
  assert.deepEqual(readTermPage('---\nterm: Churn\n---\n'), { term: 'Churn', owner: null, tables: [], code: [], meaning: null });
});

test('a word is shown with its owner, tables and code, and only its owner checks it', async () => {
  const s = await shop('owner');
  let d = await s.show();
  assert.deepEqual([d.term, d.owner, d.path, d.meaning, d.certified.state, d.problems], ['active customer', 'finance', PAGE, 'A customer who bought something in the last 90 days.', 'no', []]);
  assert.deepEqual(d.links.map((l) => [l.kind, l.name, l.there, l.path, l.line]), [['table', 'active_customers', true, VIEW, 2], ['code', `${CODE}::discountReport`, true, CODE, 1]]);
  assert.equal(d.mark, MARK, 'the fingerprint is the one of the Rust version');
  for (const who of ['owner', 'dev']) {
    const e = await s.no(who, 'term', 'certify', 'active customer', '--reason', 'I think it is right');
    assert.equal(e.code, 'NOT_ALLOWED');
    assert.match(e.message, /checked by its owner, finance/);
  }
  assert.equal((await s.show()).certified.state, 'no');
  await s.certify('Finance agreed on 90 days');
  d = await s.show('dev', '  Active   CUSTOMER ');
  assert.deepEqual([d.certified.state, d.certified.by], ['yes', 'finance']);
  assert.match(await s.text('dev', 'term', 'list'), /active customer +finance +yes +terms\/active-customer\.md/);
  await s.ok('finance', 'term', 'uncertify', 'active customer', '--reason', 'I look at it again');
  assert.equal((await s.show()).certified.state, 'no');
  assert.equal((await s.no('finance', 'term', 'uncertify', 'active customer', '--reason', 'once more')).code, 'UNKNOWN');
  assert.equal((await s.no('dev', 'term', 'show', 'churned customer')).code, 'UNKNOWN');
});

test('the check ends when the page, a table or the code changes, and not for a note or for spacing', async () => {
  const s = await shop('ends');
  const state = async () => (await s.show()).certified.state;
  await s.certify('Finance agreed on 90 days');
  s.file(PAGE, page(90).replace('Sales asked', 'Marketing asked'));
  s.file(CODE, report(`  ${QUERY}`).replace('sendDiscounts(db) {', 'sendDiscounts(db, more) {'));
  await s.land('a note, spacing, and code that the page does not name');
  assert.equal(await state(), 'yes');
  s.file(CODE, report(`${QUERY.slice(0, -1)}.slice(1);`));
  await s.land('the code leaves one customer out');
  assert.equal(await state(), 'out of date', 'the code it names');
  await s.certify('Finance agreed on the new code');
  s.file(VIEW, view(60));
  await s.land('the view counts 60 days');
  assert.equal(await state(), 'out of date', 'the table it names');
  await s.certify('Finance agreed on the view');
  s.file(PAGE, page(60));
  await s.land('the page says 60 days');
  assert.equal(await state(), 'out of date', 'its own words');
  await s.certify('Finance agreed on 60 days');
  assert.equal(await state(), 'yes');
  s.file(PAGE, page(60).replace('owner: finance', 'owner: dev'));
  await s.land('another owner');
  assert.equal(await state(), 'out of date', 'its owner');
  assert.equal((await s.no('finance', 'term', 'certify', 'active customer', '--reason', 'I was the owner')).code, 'NOT_ALLOWED');
});

test('a check covers the whole piece of code: its body to the last line, and its decorators', async () => {
  const s = await shop('whole');
  // [what, file, name, code, from, to]
  const ends = [
    ["an arrow function with brackets in its parameters", "src/a.js", "arrow", "export const arrow = (a, o = {}) => {\n  const n = `${a ? '}' : '{'}`;\n  return 90;\n};\n", "return 90", "return 60"],
    ["a call with types over several lines", "src/b.tsx", "Button", "export const Button = forwardRef<\n  HTMLButtonElement,\n  Props\n>((props, ref) => {\n  return days(90);\n});\n", "days(90)", "days(60)"],
    ["a Python function with a long text", "src/c.py", "active", "@cached\ndef active(db):\n    q = \"\"\"\nSELECT 1\n\"\"\"\n    return db.run(q, 90)\n", "q, 90", "q, 60"],
    ["a decorator of a Python function", "src/d.py", "daily", "@every(\n    days=90,\n)\ndef daily(db):\n    return db\n", "days=90", "days=60"],
    ["a Rust function with a lifetime", "src/e.rs", "pick", "#[inline]\npub fn pick<'a>(s: &'a str) -> &'a str {\n    s.trim_start_matches('{')\n}\n\npub fn other() -> u8 {\n    1\n}\n", "'{'", "'}'"],
    ["a style", "src/f.css", ".btn", ".btn {\n  color: red;\n  margin: 90px;\n}\n", "90px", "60px"],
  ];
  // A change below a piece does not touch it.
  const holds = ['the code after a piece', "src/g.js", "quoted", "const quoted = (t) => `\"${t.replace(/\"/g, '')}\"`;\n\nexport function next() {\n  return 90;\n}\n", "return 90", "return 60"];
  const all = [...ends, holds];
  all.forEach(([, file, name, code], i) => {
    s.file(file, code);
    s.file(`terms/w${i}.md`, `---\nterm: word ${i}\nowner: finance\ncode: ${file}::${name}\n---\nA word.\n`);
  });
  await s.land('one word for each piece');
  for (let i = 0; i < all.length; i++) await s.ok('finance', 'term', 'certify', `word ${i}`, '--reason', 'read and right');
  for (const [, file, , code, from, to] of all) s.file(file, code.replace(from, to));
  await s.land('90 becomes 60 everywhere');
  for (let i = 0; i < all.length; i++) assert.equal((await s.show('dev', `word ${i}`)).certified.state, all[i] === holds ? 'yes' : 'out of date', all[i][0]);
});

test('a page with a problem cannot be checked, and says why', async () => {
  const s = await shop('problem');
  await s.certify('Finance agreed on 90 days');
  s.file('terms/sales/active-customer.md', page(30));
  await s.land('Sales writes its own page');
  let d = await s.show();
  assert.deepEqual([d.certified.state, d.mark], ['out of date', null]);
  assert.match(d.problems.join(' '), /more than one page/);
  assert.match((await s.no('finance', 'term', 'certify', 'active customer', '--reason', 'which one is it')).message, /cannot be checked: more than one page/);
  fs.rmSync(path.join(s.work, 'terms/sales'), { recursive: true });
  await s.land('one page again');
  assert.equal((await s.show()).certified.state, 'yes');
  s.file('terms/loyal.md', '---\nterm: loyal customer\ntables: loyal_customers\ncode: [reports/loyal.js]\n---\n');
  await s.land('a page with no owner, no meaning and links to nothing');
  d = await s.show('dev', 'loyal customer');
  assert.equal(d.problems.length, 4);
  assert.match(d.problems.join('\n'), /names no owner[^]*says no meaning[^]*table "loyal_customers" is not there[^]*code "reports\/loyal\.js" is not there/);
});

test('the context of the code and of the table says what the word means, checked or not', async () => {
  const s = await shop('context');
  const context = (piece, ...more) => s.ok('dev', 'context', piece, ...more);
  await s.certify('Finance agreed on 90 days');
  for (const piece of [`${CODE}::discountReport`, 'active_customers']) {
    const c = await context(piece);
    assert.match(c.text, /== what the business words mean ==\nactive customer \(terms\/active-customer\.md, owner: finance\): A customer who bought something in the last 90 days\.\n {4}CHECKED by finance on \d{4}-\d\d-\d\d\.\n {4}held in: active_customers; worked out by: reports\/discount\.js::discountReport\n/);
    assert.deepEqual(c.terms.map((t) => [t.term, t.owner, t.checked, t.by, t.tables, t.code]), [['active customer', 'finance', 'yes', 'finance', ['active_customers'], [`${CODE}::discountReport`]]]);
  }
  s.file(VIEW, view(60));
  await s.land('the view counts 60 days');
  assert.match((await context('active_customers')).text, /last 90 days\.\n {4}OUT OF DATE: checked by finance on [^\n]*Ask a person before you rely on it\.\n/);
  for (const budget of [50, 80, 130, 200, 400, 1000]) {
    const c = await context('active_customers', '--budget', String(budget));
    assert.ok(Buffer.byteLength(c.text) <= budget * 4, `${Buffer.byteLength(c.text)} bytes for ${budget} tokens`);
    assert.equal(c.text.includes('A customer who bought'), c.terms.length === 1);
    if (c.terms.length) assert.match(c.text, /last 90 days\.\n {4}OUT OF DATE/, 'no meaning without its check');
  }
});

test('a change says which word it ended and by what, and tells the owner of the word only', async () => {
  const s = await shop('impact');
  await s.certify('Finance agreed on 90 days');
  s.file(VIEW, view(60));
  const change = await s.land('the view counts 60 days');
  const [t] = (await s.ok('dev', 'impact', change)).terms;
  assert.deepEqual([t.term, t.made, t.checked, t.by, t.owner, t.gone, t.because], ['active customer', true, 'out of date', 'finance', 'finance', false, ['the table active_customers']]);
  assert.match(await s.text('dev', 'impact', change), /active customer {2}\(terms\/active-customer\.md, owner: finance\) {2}NOW OUT OF DATE: finance had checked it[^\n]*\n +because of: the table active_customers/);
  assert.deepEqual([await notices(s, 'finance'), await notices(s, 'dev'), await notices(s, 'owner')], [[change], [], []]);
  assert.doesNotMatch((await s.text('finance', 'todo', 'list')).match(/checked-meaning-changed[^\n]*\n[^\n]*/)[0], /active|terms\/|db\//, 'a notice names no word and no path');
  s.file(PAGE, page(60));
  const second = await s.land('the page says 60 days');
  const [u] = (await s.ok('dev', 'impact', second)).terms;
  assert.deepEqual([u.made, u.because], [false, ['its meaning']], 'the check had ended before');
  assert.match(`${u.before} ${u.after}`, /90 days\. .*60 days\./);
  await s.certify('Finance agreed on 60 days');
  assert.deepEqual(await notices(s, 'finance'), []);
  assert.equal((await s.ok('dev', 'impact', change)).terms[0].checked, 'yes');
  s.file('readme.md', '# The shop\n');
  assert.deepEqual((await s.ok('dev', 'impact', await s.land('something else'))).terms, []);
  assert.equal((await s.ok('owner', 'verify')).ok, true);
});

// Calls the tools as an AI does: the server on its standard input, with the key of the actor.
// Each server is one session, and the grant ends with it: so each time a new one.
async function asAi(s, calls) {
  await s.ok('owner', 'grant', 'give', s.pubs.helper.key, '--minutes', '30');
  const bin = fileURLToPath(new URL('../../../../scion-orchard-js/bin/orchard.mjs', import.meta.url));
  const argv = ['--disallow-code-generation-from-strings', bin, 'tools', 'serve', '--inside', '--actor', 'helper', '--store', s.store, '--keys', path.join(s.dir, 'keys')];
  const send = (id, method, params) => `${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`;
  const input = send(0, 'initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '0' } }) + calls.map(([name, args], i) => send(i + 1, 'tools/call', { name, arguments: args })).join('');
  const r = spawnSync(process.execPath, argv, { cwd: s.dir, input, encoding: 'utf8', env: { ...process.env, ...vars }, timeout: 60000 });
  const answers = r.stdout.split('\n').filter(Boolean).map((l) => JSON.parse(l));
  return calls.map((c, i) => {
    const got = answers.find((a) => a.id === i + 1);
    assert.ok(got && got.result && !got.result.isError, `${c[0]}: ${JSON.stringify(got)} ${r.stderr}`);
    return got.result.content.map((x) => x.text).join('\n');
  });
}

test('an AI asks for the words, one word and a table with its tool, and cannot check a word', async () => {
  const s = await shop('ai');
  for (const who of ['ana', 'ben', 'helper']) s.pubs[who] = await s.ok(who, 'key', 'make', who);
  for (const who of ['ana', 'ben']) {
    await s.ok('owner', 'key', 'add', '--public', s.pubs[who].public, '--name', who, '--person', who);
    await s.ok('owner', 'register', 'reviewer-give', s.pubs[who].key);
  }
  await s.ok('owner', 'key', 'add', '--public', s.pubs.helper.public, '--name', 'helper', '--kind', 'actor', '--person', 'owner');
  await s.ok('owner', 'actor', 'define', 'helper', '--reason', 'helps with code');
  await s.ok('owner', 'actor', 'add', s.pubs.helper.key, '--as', 'helper', '--reason', 'my AI helper');
  fs.mkdirSync(path.join(s.dir, 'orchard'));
  fs.writeFileSync(path.join(s.dir, 'orchard/CONNECTOR.md'), '---\nname: orchard\nversion: 1.0.0\ntools:\n  - orchard_schema: reads\n---\n');
  const entry = /r_[0-9a-f]{64}/.exec(await s.text('owner', 'register', 'add', path.join(s.dir, 'orchard')))[0];
  for (const who of ['ana', 'ben']) await s.ok(who, 'register', 'review', entry);
  await s.ok('owner', 'register', 'allow', entry);

  const asks = [['orchard_schema', {}], ['orchard_schema', { term: 'active customer' }], ['orchard_schema', { table: 'active_customers' }]];
  await s.certify('Finance agreed on 90 days');
  const [list, word, table] = await asAi(s, asks);
  assert.match(list, /active customer/);
  assert.match(list, /active_customers/);
  assert.match(word, /in the last 90 days/);
  assert.match(word, /"state": ?"yes"/);
  assert.match(table, /Customers with an order in the last 90 days/);

  s.file(PAGE, page(60));
  await s.land('Finance wants 60 days now');
  const [, later] = await asAi(s, asks);
  assert.match(later, /in the last 60 days/);
  assert.match(later, /"state": ?"out of date"/);
  await s.ok('owner', 'grant', 'give', s.pubs.helper.key, '--minutes', '30');
  const e = await s.no('helper', 'term', 'certify', 'active customer', '--reason', 'I am sure of it');
  assert.equal(e.code, 'NOT_ALLOWED');
  assert.equal((await s.show()).certified.state, 'out of date');
});

test('a page that may not be read is not there, and a link that may not be read is not named', async () => {
  const s = await shop('closed');
  await s.certify('Finance agreed on 90 days');
  s.file(VIEW, view(60));
  const change = await s.land('the view counts 60 days');
  await s.ok('owner', 'restricted', 'add', 'file', VIEW, '--reason', 'closed for everybody');
  let d = await s.show();
  assert.deepEqual(d.links.map((l) => [l.there, l.path]), [[false, null], [true, CODE]]);
  assert.equal(d.mark, null);
  assert.deepEqual((await s.ok('dev', 'impact', change)).terms[0].because, ['something you may not read']);
  assert.match((await s.no('finance', 'term', 'certify', 'active customer', '--reason', 'I cannot see it all')).message, /not there, or not yours to read/);
  await s.ok('owner', 'restricted', 'add', 'file', PAGE, '--reason', 'closed for everybody');
  assert.equal((await s.no('dev', 'term', 'show', 'active customer')).code, 'UNKNOWN');
  assert.deepEqual((await s.ok('dev', 'term', 'list')).terms, []);
  assert.deepEqual((await s.ok('dev', 'impact', change)).terms, []);
  const c = await s.ok('dev', 'context', `${CODE}::discountReport`);
  assert.doesNotMatch(c.text, /business words|bought something/);
  assert.deepEqual(await notices(s, 'finance'), []);
});

// ── the playbook that waits ──────────────────────────────────────────────────

const PB = 'discounts';
const FILES = {
  'PLAYBOOK.md': `---\nname: ${PB}\ntitle: The discount report\ngoal: The right customers get a discount\nbuilder: lead\nphases:\n  - build\n---\n\n# Discounts\n\n[[build]] [[lead]]\n`,
  'team.md': `---\nplaybook: ${PB}\n---\n\n# Team\n\n## lead\n- kind: builder\n- persona: developer\n- does: writes the report\n`,
  'phases/build.md': '---\nphase: build\naccountable: lead\nneeds-checked: [active customer]\noutput: the report\ndone-when: the report is right\n---\n\n# Build\n\n## report\n- builder: [[lead]]\n- done when: the report is right\n\n## letter\n- builder: [[lead]]\n- done when: the letter is right\n',
};

// The company has its Playbook store beside the code store; dev is the builder of the run.
async function withPlaybook(s) {
  const pb = path.join(s.dir, 'playbooks');
  const desk = path.join(s.dir, 'desk');
  const inPb = async (key, ...argv) => JSON.parse(await s.good(pb, desk, key, true, argv)).result;
  await inPb('owner', 'init', '--name', 'playbooks', '--class', 'internal');
  await inPb('owner', 'key', 'add', '--public', s.pubs.dev.public, '--name', 'dev', '--person', 'dev');
  await s.ok('owner', '--with', pb, 'store', 'add', pb, '--store-kind', 'playbooks', '--name', 'playbooks', '--reason', 'the Playbooks of the shop');
  await inPb('owner', 'team', 'add', 'engineering', '--reason', 'the developers');
  await inPb('owner', 'builder', 'add', s.pubs.dev.key, '--function', 'developer', '--team', 'engineering', '--name', 'Dev', '--reason', 'the builder');
  await inPb('owner', 'rules', 'set', 'trusted=dev');
  for (const [file, text] of Object.entries(FILES)) {
    fs.mkdirSync(path.dirname(path.join(desk, PB, file)), { recursive: true });
    fs.writeFileSync(path.join(desk, PB, file), text);
  }
  await inPb('dev', 'read', '--reason', 'the Playbook of the discounts');
  await inPb('dev', 'playbook', 'publish', PB, '--reason', 'the first version');
  await inPb('dev', 'teamplace', 'fill', PB, 'lead', 'dev', '--reason', 'dev writes the report');
  const item = (await inPb('dev', 'item', 'add', 'The discount report\nWho gets a discount.')).id;
  const id = (await inPb('dev', 'run', 'open', PB, item, '--reason', 'the report of this month')).run;
  const dev = (...argv) => s.ok('dev', '--with', pb, ...argv);
  return {
    id,
    rule: (on) => inPb('owner', 'rules', 'set', `playbooks.needs_checked=${on}`),
    dev,
    no: (...argv) => s.no('dev', '--with', pb, ...argv),
    text: (...argv) => s.text('dev', '--with', pb, ...argv),
    alone: (...argv) => s.call(pb, desk, 'dev', true, argv),
    state: async (piece) => (await dev('piece', 'show', id, piece)).state,
  };
}

test('Finance goes from 90 to 60 days: the playbook WAITS at every step, and goes on when Finance checks again', async () => {
  const s = await shop('waits');
  const p = await withPlaybook(s);

  // Off until the company turns it on: the phase says what it asks for, and nothing waits.
  assert.match(await p.text('run', 'show', p.id), /not enforced[^\n]*: active customer: NOT CHECKED/);
  assert.match(await p.text('run', 'show', p.id), /\n0 of 2 pieces are done\./);
  assert.deepEqual((await p.dev('run', 'show', p.id)).next, ['build/report', 'build/letter']);

  // On: the first piece does not open while nobody has checked the word.
  await p.rule(true);
  let e = await p.no('piece', 'open', p.id, 'build/report');
  assert.equal(e.code, 'WAITS');
  assert.match(e.message, /"active customer" is NOT CHECKED; its owner finance checks it: orchard term certify "active customer"/);
  assert.equal(await p.state('build/report'), 'not-open');
  let r = await p.dev('run', 'show', p.id);
  assert.deepEqual([r.next, r.waits], [[], ['build/report', 'build/letter']]);

  // Checked at 90 days: the work goes on.
  await s.certify('Finance agreed on 90 days');
  await p.dev('piece', 'open', p.id, 'build/report');
  assert.equal(await p.state('build/report'), 'open');

  // Finance changes 90 to 60 days: the open piece cannot be handed in, the next one not opened.
  s.file(VIEW, view(60));
  s.file(PAGE, page(60));
  await s.land('active is 60 days now');
  e = await p.no('piece', 'check', p.id, 'build/report', '--met');
  assert.equal(e.code, 'WAITS');
  assert.match(e.message, /handing in the piece "build\/report" waits[^]*"active customer" is OUT OF DATE \(checked by finance on \d{4}-\d\d-\d\d, and changed since\)/);
  assert.equal((await p.no('piece', 'open', p.id, 'build/letter')).code, 'WAITS');
  assert.deepEqual([await p.state('build/report'), await p.state('build/letter')], ['open', 'not-open'], 'nothing moved');
  assert.match(await p.text('run', 'show', p.id), /Waiting for a checked meaning: build\/letter[^]*WAITS for these meanings: active customer: OUT OF DATE \(its owner: finance\)/);
  await p.dev('piece', 'check', p.id, 'build/report', '--not-met');

  // Finance checks it again: the same step goes through.
  await s.certify('Finance agreed on 60 days');
  await p.dev('piece', 'check', p.id, 'build/report', '--met');
  assert.equal(await p.state('build/report'), 'handed');

  // It changes once more before the judgment: no "yes", but a "no" is always possible.
  s.file(VIEW, view(30));
  await s.land('active is 30 days now');
  e = await p.no('judge', p.id, 'build/report', '--yes', '--reason', 'the report is right');
  assert.equal(e.code, 'WAITS');
  assert.equal(await p.state('build/report'), 'handed');
  await s.certify('Finance agreed on 30 days');
  await p.dev('judge', p.id, 'build/report', '--yes', '--reason', 'the report is right');
  assert.equal(await p.state('build/report'), 'done');
  assert.match(await p.text('run', 'show', p.id), /\n1 of 2 pieces are done; the last one finished: build\/report\./);
});

test('a meaning that is not found or not at hand counts as not checked, and turning the rule off lets the work go on', async () => {
  const s = await shop('missing');
  const p = await withPlaybook(s);
  await p.rule(true);
  await s.certify('Finance agreed on 90 days');
  // The code store is not open beside the Playbook store: the word is not found there.
  const alone = await p.alone('piece', 'open', p.id, 'build/report');
  assert.equal(JSON.parse(alone.out || alone.err).error.code, 'WAITS');
  assert.match(alone.out + alone.err, /not found; open the store it is in with --with FOLDER/);
  await p.dev('piece', 'open', p.id, 'build/report');
  await p.rule(false);
  assert.equal((await p.alone('piece', 'open', p.id, 'build/letter')).exit, 0);
});
