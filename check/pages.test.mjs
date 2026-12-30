// Runs the commands of the demo pages in the order the pages show them, and compares the output
// they show with the real one. It also checks that every link and picture leads somewhere.
//
//   node --test check/pages.test.mjs                 both editions
//   EDITION=javascript node --test check/...         only one of them
//
// The two projects stand beside this folder, as scion-orchard-js and scion-orchard-rs. Other
// places go into SCION_JS and SCION_RS. The Rust program must be built (cargo build --release).
//
// The notes in the pages (HTML comments that start with "check:") are the same as in the
// projects: after FILE, terminal NAME, file PATH, edit PATH :: OLD :: NEW, folder PATH from
// SAMPLE, run COMMAND, output of FILE and skip WHY. A command that ends with "# refused" must be
// refused, and every other command must go through.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const HERE = fileURLToPath(new URL('../', import.meta.url));
const beside = (name) => path.join(HERE, '..', name);
const EDITIONS = {
  javascript: { project: process.env.SCION_JS ?? beside('scion-orchard-js'), program: (p) => [process.execPath, '--disallow-code-generation-from-strings', path.join(p, 'bin', 'orchard.mjs')] },
  rust: { project: process.env.SCION_RS ?? beside('scion-orchard-rs'), program: (p) => [path.join(p, 'target', 'release', process.platform === 'win32' ? 'orchard.exe' : 'orchard')] },
};
const WANTED = process.env.EDITION ? [process.env.EDITION] : Object.keys(EDITIONS);
const RUN = ['DEMO.md', 'GO-TO-MARKET.md', 'COMPANY.md', 'LOOK-INSIDE-AN-APP.md'];
const SPLIT = 'other pages go on from here';
const text = (file) => fs.readFileSync(file, 'utf8').replaceAll('\r\n', '\n');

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

class Reader {
  constructor(edition) {
    this.edition = edition;
    this.project = EDITIONS[edition].project;
    this.home = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-docs-'));
    this.ids = {};
    this.terminals = {};
    this.all = '';
    this.last = '';
    this.commands = 0;
  }

  // A sample of this repository, or a file of the project the reader stands in.
  sample(p) {
    return p.startsWith('../scion-orchard-demos/') ? path.join(HERE, p.slice('../scion-orchard-demos/'.length)) : path.join(this.project, p);
  }

  at(p) {
    return p.startsWith('~/') ? path.join(this.home, p.slice(2)) : path.join(this.home, p);
  }

  async orchard(term, args, refused, where) {
    const argv = args.map((a) => a.replace(/^[A-Z]+(-[A-Z]+)*-(ID|HELPER|ME)$/, (name) => {
      assert.ok(this.ids[name], `${where}: the page never says where ${name} comes from`);
      return this.ids[name];
    }));
    const clean = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('ORCHARD')));
    const env = { ...clean, HOME: this.home, USERPROFILE: this.home, ...term.env };
    const { code, out } = await new Promise((done, fail) => {
      const [program, ...first] = EDITIONS[this.edition].program(this.project);
      const p = spawn(program, [...first, ...argv], { cwd: term.cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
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
    if (does('key', 'make') || does('key', 'show')) {
      const who = argv.at(-1).toUpperCase();
      this.ids[`KEY-ID-OF-${who}`] = id('y');
      this.ids[`PUBLIC-KEY-OF-${who}`] = /public key: ([0-9a-f]{64})/i.exec(out)?.[1] ?? this.ids[`PUBLIC-KEY-OF-${who}`];
    }
    if (does('grant', 'give')) this.ids['GRANT-ID'] = id('r');
    if (does('item', 'add')) this.ids['ITEM-ID'] = id('r');
    if (does('run', 'open')) this.ids['RUN-ID'] = id('r');
    if (does('piece', 'open') && id('r')) this.ids['PIECE-ID'] = id('r');
    const landed = /Landed as change (c_[0-9a-f]{64})/.exec(out);
    if (landed) this.ids['CHANGE-ID'] = landed[1];
  }

  async line(term, raw, where) {
    if (raw.startsWith('cargo ') || raw === 'export PATH="$PWD/target/release:$PATH"') return; // the program is built already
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
      else if (name === 'cp' && rest[0] === '-r') fs.cpSync(this.sample(rest[1]), here(rest[2]), { recursive: true });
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
        if (part.note === SPLIT) { if (untilSplit) return; } else if (what === 'after') await this.page(path.join(this.project, 'docs', arg), { untilSplit: true });
        else if (what === 'terminal') name = arg;
        else if (what === 'run') { this.last = ''; await this.line(term, arg, file); } else if (what === 'folder') fs.cpSync(this.sample(rest[2]), this.at(rest[0]), { recursive: true });
        else if (what === 'edit') {
          const [where, old, now] = arg.split(' :: ');
          const was = fs.readFileSync(this.at(where), 'utf8');
          assert.ok(was.includes(old), `${file}: ${where} does not hold "${old}"`);
          fs.writeFileSync(this.at(where), was.replace(old, now));
        } else { assert.ok(['file', 'output', 'skip'].includes(what), `${file}: an unknown note "${part.note}"`); next = { what, arg }; }
        continue;
      }
      const note = next;
      next = null;
      if (note?.what === 'skip' || note?.what === 'output') continue;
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

for (const edition of WANTED) {
  test(`the ${edition} demos do what the pages say`, { concurrency: true }, async (t) => {
    const outputs = {};
    await Promise.all(RUN.map((file) => t.test(file, async () => {
      const reader = new Reader(edition);
      try {
        await reader.page(path.join(HERE, edition, file));
        assert.ok(reader.commands >= 5, `only ${reader.commands} commands were run`);
        outputs[file] = reader.all;
      } finally {
        reader.end();
      }
    })));
    await t.test('output that a page borrows from another page is real', () => {
      let borrowed = 0;
      for (const file of RUN) {
        const all = parts(path.join(HERE, edition, file));
        for (const [i, p] of all.entries()) {
          if (!p.note?.startsWith('output of ')) continue;
          const from = p.note.slice('output of '.length);
          assert.ok(outputs[from], `${from} did not run to its end`);
          assertShown(all[i + 1].body, outputs[from], file);
          borrowed += 1;
        }
      }
      assert.equal(borrowed, 2);
    });
  });
}

const PAGES = fs.readdirSync(HERE, { recursive: true }).map(String).filter((f) => f.endsWith('.md') && !f.startsWith('.git')).map((f) => path.join(HERE, f));

test('every link and picture leads somewhere, also into the two projects', () => {
  const anchor = (h) => h.toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replaceAll(' ', '-');
  const known = [[/^https:\/\/github\.com\/AgenticCoreLabs\/scion-orchard-js\/blob\/main\//, EDITIONS.javascript.project], [/^https:\/\/github\.com\/AgenticCoreLabs\/scion-orchard-rs\/blob\/main\//, EDITIONS.rust.project]];
  let count = 0;
  for (const file of PAGES) {
    const body = text(file).replace(/^[ \t]*```[^]*?^[ \t]*```$/gm, '');
    for (const m of body.matchAll(/\]\(([^)]+)\)|(?:src|srcset|href)="([^"]+)"/g)) {
      const link = m[1] ?? m[2];
      const project = known.find(([start]) => start.test(link));
      if (/^https?:/.test(link) && !project) continue;
      const [to, hash] = link.replace(project?.[0] ?? '', '').split('#');
      const target = project ? path.join(project[1], to) : to ? path.join(path.dirname(file), to) : file;
      assert.ok(fs.existsSync(target), `${file}: ${link} is not there`);
      if (hash) assert.ok([...text(target).matchAll(/^#+ (.*)$/gm)].some((h) => anchor(h[1]) === hash), `${file}: ${link} has no such heading`);
      count += 1;
    }
  }
  assert.ok(count > 40, `only ${count} links`);
});
