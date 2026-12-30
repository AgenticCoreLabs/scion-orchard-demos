// Runs the commands that the documents show, in the order they show them, and compares the
// output they show with the real one. So a page cannot promise what the program does not do.
//
// The pages carry small notes for this test in HTML comments, which a reader never sees:
//   check: after FILE              first run FILE, up to its line "other pages go on from here"
//   check: terminal NAME           the next blocks are typed in this terminal (default: you)
//   check: file PATH               the next block is saved as this file
//   check: edit PATH :: OLD :: NEW the change of a file that the text asks for
//   check: folder PATH from SAMPLE the reader's own project
//   check: run COMMAND             a step the text describes in words
//   check: skip WHY                the next block is not run
// A command that ends with "# refused" must be refused; every other command must go through.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../../../scion-orchard-js/', import.meta.url));
const BIN = path.join(ROOT, 'bin', 'orchard.mjs');
const SKILL = ['SKILL.md', 'references/one-person.md', 'references/one-business.md', 'references/company.md'].map((f) => `.agents/skills/scion-orchard-setup/${f}`);
const RUN = ['docs/GETTING-STARTED.md', 'docs/USE-WITH-AI.md', 'docs/PLAYBOOKS.md', 'docs/COMPANIES.md', ...SKILL];
const PAGES = ['README.md', 'AGENTS.md', ...RUN, 'docs/PLAYBOOK-FOR-AI.md', 'docs/SKILLS.md', 'docs/GUIDE.md', 'docs/LIMITS.md', 'CHANGELOG.md', 'SECURITY.md'];
const SPLIT = 'other pages go on from here';
const text = (file) => fs.readFileSync(path.join(ROOT, file), 'utf8').replaceAll('\r\n', '\n');

// The blocks and the notes of a page, in order. A block may be indented inside a list.
function parts(file) {
  const out = [];
  const re = /^[ \t]*<!-- check: (.*?) -->$|^([ \t]*)```(\w+)\n([^]*?)^\2```$/gm;
  for (const m of text(file).matchAll(re)) {
    if (m[1]) out.push({ note: m[1] });
    else out.push({ kind: m[3], body: m[4].split('\n').map((l) => (l.startsWith(m[2]) ? l.slice(m[2].length) : l)).join('\n') });
  }
  return out;
}

// The words of a shell line: quotes hold a word together, and an open "#" ends the line.
function words(line, home) {
  const out = [];
  for (const m of line.matchAll(/(?:^|\s)(#.*$)|((?:"[^"]*"|'[^']*'|[^\s"'])+)/g)) {
    if (m[1]) break;
    out.push(m[2].replace(/^~(?=\/|$)/, home).replace(/=~(?=\/)/, `=${home}`).replace(/"([^"]*)"|'([^']*)'/g, (_, a, b) => a ?? b));
  }
  return out;
}

// What changes from run to run: ids, times, days and the width of a column.
const plain = (s) => s
  .replace(/\b([a-z]_)[0-9a-f]{6,64}…?/g, '$1ID')
  .replace(/\d{4}-\d\d-\d\d( \d\d:\d\d(:\d\d)? UTC)?/g, 'DAY')
  .replace(/\s+/g, ' ')
  .trim();

function assertShown(shown, real, where) {
  const lines = real.split('\n').map(plain);
  for (const line of shown.split('\n').map(plain).filter((l) => l && l !== '…')) {
    const start = line.endsWith('…') ? line.slice(0, -1).trim() : null;
    assert.ok(lines.some((l) => (start === null ? l === line : l.startsWith(start))), `${where} shows a line that the program does not print:\n  ${line}\nIt printed:\n${real}`);
  }
}

// The pages name their samples from the folder of the program.
const sample = (from) => path.join(ROOT, from);

class Reader {
  constructor() {
    this.home = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-docs-'));
    this.ids = {};
    this.terminals = {};
    this.all = '';
    this.last = '';
    this.commands = 0;
  }

  at(p) {
    return p.startsWith('~/') ? path.join(this.home, p.slice(2)) : path.join(this.home, p);
  }

  async orchard(term, args, refused, where) {
    const argv = args.map((a) => a.replace(/^[A-Z]+(-[A-Z]+)*-(ID|HELPER|ME|SPARE)$|^ITEM-ID$/, (name) => {
      assert.ok(this.ids[name], `${where}: the page never says where ${name} comes from`);
      return this.ids[name];
    }));
    const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('ORCHARD')));
    const env = { ...clean, HOME: this.home, USERPROFILE: this.home, ...term.env };
    const { code, out } = await new Promise((done, fail) => {
      const p = spawn(process.execPath, ['--disallow-code-generation-from-strings', BIN, ...argv], { cwd: term.cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
      let out = '';
      p.stdout.setEncoding('utf8').on('data', (d) => { out += d; });
      p.stderr.setEncoding('utf8').on('data', (d) => { out += d; });
      p.on('error', fail).on('close', (code) => done({ code, out }));
    });
    this.commands += 1;
    if (refused) assert.match(out, /^Refused \(/m, `${where}: "orchard ${args.join(' ')}" should be refused, and it went through:\n${out}`);
    else assert.equal(code, 0, `${where}: "orchard ${args.join(' ')}" does not go through:\n${out}`);
    this.learn(argv, out);
    this.last += out;
    this.all += out;
  }

  // The ids that a reader copies from one answer into the next command.
  learn(argv, out) {
    const id = (kind) => new RegExp(`\\b${kind}_[0-9a-f]{64}`).exec(out)?.[0];
    const does = (...w) => w.every((x, i) => argv.slice(argv.indexOf(w[0]))[i] === x);
    if (does('key', 'make')) {
      const who = argv.at(-1).toUpperCase();
      this.ids[`KEY-ID-OF-${who}`] = id('y');
      this.ids[`PUBLIC-KEY-OF-${who}`] = /public key: ([0-9a-f]{64})/.exec(out)?.[1];
    }
    if (does('grant', 'give')) this.ids['GRANT-ID'] = id('r');
    if (does('item', 'add')) this.ids['ITEM-ID'] = id('r');
    if (does('run', 'open')) this.ids['RUN-ID'] = id('r');
    const landed = /Landed as change (c_[0-9a-f]{64})/.exec(out);
    if (landed) this.ids['CHANGE-ID'] = landed[1];
  }

  async line(term, raw, where) {
    const refused = /# refused$/.test(raw);
    const all = raw.replace(/ && /g, '\n').split('\n').map((l) => words(l, this.home)).filter((w) => w.length);
    for (const w of all) {
      const [name, ...rest] = w;
      const here = (p) => path.resolve(term.cwd, p);
      if (name === 'orchard') await this.orchard(term, rest, refused, where);
      else if (term.helpers[name]) await this.orchard(term, [...term.helpers[name], ...rest], refused, where);
      else if (/^\w+\(\)$/.test(name)) term.helpers[name.slice(0, -2)] = w.slice(w.indexOf('orchard') + 1, w.indexOf('$@;'));
      else if (name === 'export') for (const x of rest.filter((r) => r.includes('='))) term.env[x.slice(0, x.indexOf('='))] = x.slice(x.indexOf('=') + 1);
      else if (name === 'unset') for (const x of rest) delete term.env[x];
      else if (name === 'read' && rest[0] === '-rs') term.env[rest[1]] = 'a passphrase of the test';
      else if (name === 'alias') assert.equal(raw, `alias orchard="node --disallow-code-generation-from-strings '$PWD/bin/orchard.mjs'"`, where);
      else if (name === 'mkdir' && rest[0] === '-p') fs.mkdirSync(here(rest[1]), { recursive: true });
      else if (name === 'cp' && rest[0] === '-r') fs.cpSync(sample(rest[1]), here(rest[2]), { recursive: true });
      else if (name === 'cd') term.cwd = here(rest[0]);
      else if (name === 'echo' && rest[1] === '>>') fs.appendFileSync(here(rest[2]), `${rest[0]}\n`);
      else assert.fail(`${where}: this test does not know the command "${raw}"`);
    }
  }

  async page(file, { untilSplit = false } = {}) {
    let name = 'you';
    let next = null;
    for (const part of parts(file)) {
      const term = (this.terminals[name] ??= { cwd: this.home, env: {}, helpers: {} });
      if (part.note) {
        const [what, ...rest] = part.note.split(' ');
        const arg = rest.join(' ');
        if (part.note === SPLIT) { if (untilSplit) return; } else if (what === 'after') await this.page(`docs/${arg}`, { untilSplit: true });
        else if (what === 'terminal') name = arg;
        else if (what === 'run') { this.last = ''; await this.line(term, arg, file); } else if (what === 'folder') fs.cpSync(sample(rest[2]), this.at(rest[0]), { recursive: true });
        else if (what === 'edit') {
          const [where, old, now] = arg.split(' :: ');
          const was = fs.readFileSync(this.at(where), 'utf8');
          assert.ok(was.includes(old), `${file}: ${where} does not hold "${old}"`);
          fs.writeFileSync(this.at(where), was.replace(old, now));
        } else { assert.ok(['file', 'skip'].includes(what), `${file}: an unknown note "${part.note}"`); next = { what, arg }; }
        continue;
      }
      const note = next;
      next = null;
      if (note?.what === 'skip') continue;
      if (note?.what === 'file') {
        fs.mkdirSync(path.dirname(this.at(note.arg)), { recursive: true });
        fs.writeFileSync(this.at(note.arg), part.body);
      } else if (part.kind === 'sh') {
        this.last = '';
        for (const l of part.body.split('\n').filter((l) => l.trim())) await this.line(term, l, file);
      } else if (part.kind === 'text' && this.last) {
        assertShown(part.body, this.last, file);
        this.last = '';
      }
    }
  }

  end() {
    fs.rmSync(this.home, { recursive: true, force: true, maxRetries: 5 });
  }
}

test('the documents', { concurrency: true }, async (t) => {
  await Promise.all(RUN.map((file) => t.test(`the commands of ${file} do what the page says`, async () => {
    const reader = new Reader();
    try {
      await reader.page(file);
      assert.ok(reader.commands >= 5, `only ${reader.commands} commands were run`);
    } finally {
      reader.end();
    }
  })));
});

test('every command that a page names exists', () => {
  const known = new Set([...text('docs/COMMANDS.md').matchAll(/^### `([a-z][a-z -]*)`$/gm)].map((m) => m[1]));
  assert.ok(known.size > 300, `only ${known.size} commands were found in docs/COMMANDS.md`);
  for (const file of PAGES) {
    for (const [, cmd] of text(file).matchAll(/`orchard ([a-z][^`]*)`/g)) {
      if (cmd === 'help COMMAND') continue; // the reader puts in a command
      const w = cmd.replace(/^help /, '').split(' ').filter((x) => /^[a-z][a-z-]*$/.test(x));
      const found = [w.slice(0, 2).join(' '), w[0]].some((c) => known.has(c) || [...known].some((k) => k.startsWith(`${c} `)));
      assert.ok(found || cmd.startsWith('--'), `${file} names a command that does not exist: orchard ${cmd}`);
    }
  }
});

test('the tables of the README and of the page for AI agents name only commands that are there', () => {
  const known = new Set([...text('docs/COMMANDS.md').matchAll(/^### `([a-z][a-z -]*)`$/gm)].map((m) => m[1]));
  for (const [page, least] of [['README.md', 35], ['AGENTS.md', 60]]) {
    const named = text(page).split('\n').filter((l) => l.startsWith('| **')).flatMap((l) => [...l.split('|')[3].matchAll(/`([^`]+)`/g)].map((m) => m[1]));
    assert.ok(named.length > least, `${page}: only ${named.length} commands`);
    for (const cmd of named) assert.ok(known.has(cmd), `${page} names "${cmd}", and there is no such command`);
    for (const [, count] of text(page).matchAll(/\b(\d+) commands\b/g)) assert.equal(Number(count), known.size, `${page} counts the commands wrongly`);
  }
});

test('every link and picture of a page leads somewhere', () => {
  const anchor = (h) => h.toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replaceAll(' ', '-');
  for (const file of PAGES) {
    const body = text(file).replace(/^[ \t]*```[^]*?^[ \t]*```$/gm, '');
    const links = [...body.matchAll(/\]\(([^)]+)\)|(?:src|srcset|href)="([^"]+)"/g)].map((m) => m[1] ?? m[2]);
    for (const link of links.filter((l) => !/^https?:/.test(l))) {
      const [to, hash] = link.split('#');
      const target = to ? path.join(ROOT, path.dirname(file), to) : path.join(ROOT, file);
      assert.ok(fs.existsSync(target), `${file}: ${link} is not there`);
      if (hash) assert.ok([...fs.readFileSync(target, 'utf8').matchAll(/^#+ (.*?)\r?$/gm)].some((m) => anchor(m[1]) === hash), `${file}: ${link} has no such heading`);
    }
  }
});
