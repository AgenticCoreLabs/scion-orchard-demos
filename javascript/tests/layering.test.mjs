// THE LAYERING TEST. Several files of this program say "only these files may import me" or
// "nothing else starts a program". This test is what makes those sentences true: it reads
// the source and fails when a file that is not named here does it.
//
// A new name in a list below is a decision, not a repair: the file that gains the right is
// from then on part of what guards the truth, the network or the machine. The comment of the
// module it imports names the same files.
//
// What it does not see, said plainly: code that hides an import from a reader of the source.
// The program runs with code made out of text switched off (bin/orchard.mjs), and an import()
// with anything but a plain text is refused here.

import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { LEDGER_LOGS } from '../../../scion-orchard-js/src/truth/ledger.mjs';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '../../../scion-orchard-js');
const FILES = ['bin', 'src']
  .flatMap((dir) => fs.readdirSync(path.join(ROOT, dir), { recursive: true }).map((name) => `${dir}/${String(name).replaceAll('\\', '/')}`))
  .filter((name) => name.endsWith('.mjs'))
  .sort();

// The source without its comments: each is replaced by blanks, so the lines keep their numbers.
const codeOf = (file) =>
  fs.readFileSync(path.join(ROOT, file), 'utf8').replace(/\/\*[\s\S]*?\*\/|^\s*\/\/.*$/gm, (text) => text.replace(/[^\n]/g, ' '));
const CODE = new Map(FILES.map((file) => [file, codeOf(file)]));

const IMPORT = /^[ \t]*(?:import|export)\b(?:[^'";]*?\bfrom\s*)?\s*'([^']+)'|\bimport\(\s*([^)]*)\)/gm;
const imports = []; // { from, line, to, dynamic }: `to` is a file of the program, or "node:…"
const odd = []; // what no list can judge
for (const [from, code] of CODE) {
  for (const m of code.matchAll(IMPORT)) {
    const line = code.slice(0, m.index + m[0].search(/\S/)).split('\n').length;
    const said = m[1] ?? /^'([^']+)'$/.exec(m[2].trim())?.[1];
    if (said === undefined || !/^(\.|node:)/.test(said)) odd.push(`${from}:${line} ${m[0].trim()}`);
    else imports.push({ from, line, to: said.startsWith('.') ? path.posix.join(path.posix.dirname(from), said) : said, dynamic: m[1] === undefined });
  }
}

// Exactly these files import the target. A file that lost its need is taken off the list too.
function onlyFrom(targets, allowed) {
  const users = [...new Set(imports.filter((i) => targets.includes(i.to)).map((i) => i.from))].sort();
  assert.deepEqual(users, [...allowed].sort());
}

test('the reader of this test sees the imports', () => {
  assert.ok(FILES.length > 150, `${FILES.length} files`);
  assert.ok(imports.length > 1000, `${imports.length} imports`);
  assert.ok(imports.some((i) => i.dynamic), 'an import() is seen too');
});

test('every import is a file of the program that is there, or a part of Node: no dependency', () => {
  assert.deepEqual(odd, []);
  assert.deepEqual(imports.filter((i) => !i.to.startsWith('node:') && !CODE.has(i.to)).map((i) => `${i.from}:${i.line} ${i.to}`), []);
});

test('no file imports itself around a circle', () => {
  const next = new Map(FILES.map((file) => [file, []]));
  for (const i of imports) if (!i.dynamic && next.has(i.to)) next.get(i.from).push(i.to);
  const state = new Map(); // file -> 'open' while the files it imports are looked at, then 'done'
  const circles = [];
  const visit = (file, way) => {
    if (state.get(file) === 'done') return;
    if (state.get(file) === 'open') {
      circles.push([...way.slice(way.indexOf(file)), file].join(' -> '));
      return;
    }
    state.set(file, 'open');
    for (const to of next.get(file)) visit(to, [...way, file]);
    state.set(file, 'done');
  };
  for (const file of FILES) visit(file, []);
  assert.deepEqual(circles, []);
});

test('the truth is written through the door', () => {
  onlyFrom(['src/truth/landing.mjs'], ['src/door/door.mjs', 'src/door/lines.mjs']);
  onlyFrom(['src/truth/landing-pass.mjs'], ['src/truth/landing.mjs', 'src/truth/replica.mjs', 'src/truth/store.mjs']);
  const inDoor = (file) => file.startsWith('src/door/');
  const users = [...new Set(imports.filter((i) => i.to === 'src/truth/record-writer.mjs').map((i) => i.from))];
  assert.deepEqual(users.filter((file) => !inDoor(file)).sort(), [
    'src/graph/build.mjs', // worked-out data only: see the next check
    'src/truth/gray.mjs',
    'src/truth/landing.mjs',
    'src/truth/marks.mjs',
    'src/truth/outbound-log.mjs',
    'src/truth/replica.mjs',
    'src/truth/store.mjs',
  ]);
  assert.match(CODE.get('src/graph/build.mjs'), /import \{ derivedWriterOf \} from '\.\.\/truth\/record-writer\.mjs'/);
});

test('only door/acts.mjs appends to a ledger log', () => {
  const known = new Set(Object.keys(LEDGER_LOGS));
  assert.ok(known.size > 10);
  const found = [];
  for (const [file, code] of CODE) {
    if (file === 'src/door/acts.mjs') continue;
    for (const m of code.matchAll(/\.append\(\s*(?:'([^']+)'|LEDGER_LOGS)/g)) if (m[1] === undefined || known.has(m[1])) found.push(`${file}: ${m[0]}`);
  }
  assert.deepEqual(found, []);
});

test('bytes leave through the outbound check', () => {
  onlyFrom(['src/boundary/wire.mjs'], ['src/boundary/outbound.mjs']);
  onlyFrom(['src/truth/outbound-log.mjs'], ['src/boundary/outbound.mjs']);
});

test('the network, other threads, other programs, the database and vm', () => {
  const network = ['http', 'https', 'http2', 'net', 'tls', 'dgram', 'dns', 'dns/promises'].map((name) => `node:${name}`);
  onlyFrom(network, ['src/front/git-gateway.mjs', 'src/server/client-worker.mjs', 'src/server/listen.mjs']);
  onlyFrom(['node:worker_threads'], ['src/graph/read-pool.mjs', 'src/server/client-worker.mjs', 'src/server/client.mjs']);
  onlyFrom(['node:child_process', 'node:cluster'], ['src/front/key-acl.mjs', 'src/truth/anchors.mjs', 'src/truth/keys.mjs']);
  onlyFrom(['node:sqlite'], ['src/storage/sqlite-util.mjs']);
  onlyFrom(['node:vm', 'node:inspector', 'node:module', 'node:repl', 'node:wasi'], ['bin/orchard.mjs']);
  // The parts of Node that need no import. (truth/store.mjs hands its own `fetch` around, the
  // fetcher of a clone: a name of that file, set by server/clone.mjs.)
  const free = /(?<![\w.$'"`/])(?:fetch|eval|require|Function|WebSocket|EventSource)\s*\(|process\.(?:binding|getBuiltinModule|dlopen)\b|new Function\b/g;
  const found = [];
  for (const [file, code] of CODE) for (const m of code.matchAll(free)) if (file !== 'src/truth/store.mjs' || !/^fetch/.test(m[0])) found.push(`${file}:${code.slice(0, m.index).split('\n').length} ${m[0]}`);
  assert.deepEqual(found, []);
});
