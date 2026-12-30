// THE `*` IMPORTS OF JAVA (graph/links.mjs: bindJava, javaStar). What is tested:
//   1. `import a.b.*;` links to every file of the package in another module of the project,
//      and the public types of the package are then known by name;
//   2. the module of the file wins over another module that holds the same package;
//   3. two other modules that hold the package: no link; a folder whose name only ends in
//      the same letters, or that holds no .java file, is not the package;
//   4. `import static a.b.C.*;` and `import a.b.Outer.*;` link to the file of the type, and
//      bring its static methods and its types, not its fields and not the methods of an object;
//   5. a graph brought up change by change has the same links as one built from nothing,
//      when the folder of a package appears, disappears, or a second one that fits appears.
//
// Run: node --test test/graph/java-star-imports.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { buildGraph, graphOf } from '../../../../scion-orchard-js/src/graph/build.mjs';
import { explainFile } from '../../../../scion-orchard-js/src/graph/links.mjs';
import { readText } from '../../../../scion-orchard-js/src/graph/reader/index.mjs';
import { generateKey } from '../../../../scion-orchard-js/src/truth/keys.mjs';
import { initStore } from '../../../../scion-orchard-js/src/truth/store.mjs';
import { readFolder } from '../../../../scion-orchard-js/src/work/read.mjs';

// The links out of one file of a project, as "kind from > file::piece".
function linksOf(files, from) {
  const readings = new Map(Object.entries(files).map(([p, text]) => [p, { ...readText(p, text), state: 'read' }]));
  const paths = [...readings.keys()].sort();
  const view = {
    idAt: (p, qual) => (readings.has(p) && (qual === '' || readings.get(p).pieces.some((x) => x.qual === qual)) ? `${p}::${qual}` : null),
    byName: (name) => paths.flatMap((p) => readings.get(p).pieces.filter((x) => x.name === name).map((x) => ({ ...x, path: p, language: readings.get(p).language }))),
    files: (under = '') => paths.filter((p) => !under || p === under || p.startsWith(`${under}/`)),
    reading: (p) => readings.get(p) || null,
  };
  return explainFile(view, from, readings.get(from)).links.map((l) => `${l.kind} ${l.from.split('::')[1]} > ${l.to}`).sort();
}

const LIST = 'package java.util; public class List { public static List of() { return null; } }\n';
const X = 'desktop/java/awt/X.java';
const USES = 'package java.awt; import java.util.*; class X extends List { void go() { new Map(); List.of(); new Hidden(); } }\n';

test('a package of another module', () => {
  const got = linksOf({
    [X]: USES,
    'base/java/util/List.java': LIST,
    'base/java/util/Map.java': 'package java.util; public class Map {}\n',
    'base/java/util/Hidden.java': 'package java.util; class Hidden {}\n', // not seen from another package
    'base/java/util/zip/Zip.java': 'package java.util.zip; public class Zip {}\n',
    'base/java/util/notes.md': '# notes\n',
  }, X);
  assert.deepEqual(got, [
    'calls X.go > base/java/util/List.java::List.of',
    'calls X.go > base/java/util/Map.java::Map',
    'extends X > base/java/util/List.java::List',
    'imports  > base/java/util/Hidden.java::',
    'imports  > base/java/util/List.java::',
    'imports  > base/java/util/Map.java::',
  ]);
});

test('the module of the file comes first', () => {
  const got = linksOf({ [X]: USES, 'desktop/java/util/List.java': LIST, 'base/java/util/List.java': LIST, 'other/java/util/List.java': LIST }, X);
  assert.deepEqual(got, [
    'calls X.go > desktop/java/util/List.java::List.of',
    'extends X > desktop/java/util/List.java::List',
    'imports  > desktop/java/util/List.java::',
  ]);
});

test('two modules that fit, and folders that only look alike', () => {
  assert.deepEqual(linksOf({ [X]: USES, 'base/java/util/List.java': LIST, 'other/java/util/Map.java': 'package java.util; public class Map {}\n' }, X), []);
  const alike = { [X]: USES, 'base/myjava/util/List.java': LIST, 'base/java/util/readme.md': '# util\n', 'base/util/List.java': LIST };
  assert.deepEqual(linksOf(alike, X), []);
  // The look-alikes do not stand in the way of the one that fits.
  assert.ok(linksOf({ ...alike, 'more/java/util/List.java': LIST }, X).includes('imports  > more/java/util/List.java::'));
});

test('a name that two `*` imports bring is not guessed', () => {
  const got = linksOf({
    [X]: 'package java.awt; import java.util.*; import java.sql.*; class X { void go() { new Date(); new Row(); } }\n',
    'base/java/util/Date.java': 'package java.util; public class Date {}\n',
    'sql/java/sql/Date.java': 'package java.sql; public class Date {}\n',
    'sql/java/sql/Row.java': 'package java.sql; public class Row {}\n',
  }, X);
  assert.deepEqual(got.filter((l) => l.startsWith('calls')), ['calls X.go > sql/java/sql/Row.java::Row']);
});

const TOOL = `package p.q; public class Tool {
  static int size;
  public Tool() {}
  public static int max(int a) { return a; }
  public int plain() { return 1; }
  public int twice() { return 1; }
  public static int twice(int a) { return a; }
  static int size(int a) { return a; }
  public static class Part { public static void run() {} public static class Deep { public static void dig() {} } }
}
`;

test('the members of a type: `import static a.b.C.*`', () => {
  const files = { 'one/p/q/Tool.java': TOOL };
  const from = 'two/r/Use.java';
  const use = (imports) => ({ ...files, [from]: `package r; ${imports} class Use { void go() { max(1); plain(); twice(2); size(3); new Part(); Part.run(); new Tool(); dig(); } }\n` });
  const members = [
    'calls Use.go > one/p/q/Tool.java::Tool.Part',
    'calls Use.go > one/p/q/Tool.java::Tool.Part.run',
    'calls Use.go > one/p/q/Tool.java::Tool.max',
    'calls Use.go > one/p/q/Tool.java::Tool.size#2',
    'calls Use.go > one/p/q/Tool.java::Tool.twice#2',
    'imports  > one/p/q/Tool.java::',
  ];
  assert.deepEqual(linksOf(use('import static p.q.Tool.*;'), from), members);
  // The members of a type inside a type.
  assert.deepEqual(linksOf(use('import static p.q.Tool.Part.Deep.*;'), from), ['calls Use.go > one/p/q/Tool.java::Tool.Part.Deep.dig', 'imports  > one/p/q/Tool.java::']);
  // Two files fit, or none does.
  assert.deepEqual(linksOf({ ...use('import static p.q.Tool.*;'), 'three/p/q/Tool.java': TOOL }, from), []);
  assert.deepEqual(linksOf(use('import static p.q.Gone.*;'), from), []);
});

// ── change by change is the same as from nothing ─────────────────────────────

const base = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-java-star-'));
let store = null;
after(() => {
  if (store) store.close();
  fs.rmSync(base, { recursive: true, force: true });
});

test('a graph brought up change by change has the links of one built from nothing', () => {
  const work = path.join(base, 'w');
  const { signer } = generateKey();
  let now = 1700000000000;
  store = initStore(path.join(base, 'store'), { name: 'stars', cls: 'code', owner: signer.publicKey, time: now });

  // Every link of the line, as text.
  const all = () => {
    const view = graphOf(store, 'work');
    const out = [];
    const at = (id) => `${view.node(id).path}::${view.node(id).qual}`;
    for (const file of view.files()) for (const n of view.inFile(file)) for (const l of view.out(n.id)) out.push(`${l.kind} ${at(l.from)} > ${at(l.to)} ${l.rule} ${l.evidence.map((e) => e.line)}`);
    return out.sort();
  };
  // Writes (a text) or removes (null) files, reads the folder, and gives the links of X.
  const change = (files) => {
    for (const [p, text] of Object.entries(files)) {
      const file = path.join(work, p);
      if (text === null) fs.rmSync(file);
      else {
        fs.mkdirSync(path.dirname(file), { recursive: true });
        fs.writeFileSync(file, text);
      }
    }
    now += 60000;
    readFolder(store, work, { signer, ref: 'work', reason: 'the star test changes its files', now, gitignore: false, stateFile: path.join(base, 'state') });
    const did = buildGraph(store, 'work');
    assert.equal(did.rebuilt, false, 'the build was a step, not a rebuild');
    const step = all();
    buildGraph(store, 'work', { rebuild: true });
    assert.deepEqual(step, all(), 'the same links as from nothing');
    return step.filter((l) => l.includes(` ${X}::`) && !l.startsWith('contains')).map((l) => l.split(' ').slice(0, 4).join(' '));
  };

  // The first build of a line is one from nothing: a file of its own goes before.
  fs.mkdirSync(work, { recursive: true });
  fs.writeFileSync(path.join(work, 'readme.md'), '# start\n');
  readFolder(store, work, { signer, ref: 'work', reason: 'the star test starts', now, gitignore: false, stateFile: path.join(base, 'state') });
  buildGraph(store, 'work');

  const x = 'package java.awt; import java.util.*; import static p.q.Tool.*; class X { void go() { new List(); max(1); } }\n';
  const toList = (dir) => [`calls ${X}::X.go > ${dir}/java/util/List.java::List`, `imports ${X}:: > ${dir}/java/util/List.java::`];
  assert.deepEqual(change({ [X]: x, 'base/java/lang/Object.java': 'package java.lang; public class Object {}\n' }), []);
  // The folder appears, a second one that fits appears, the first one goes, then the last.
  assert.deepEqual(change({ 'base/java/util/List.java': LIST }), toList('base'));
  assert.deepEqual(change({ 'other/java/util/Map.java': 'package java.util; public class Map {}\n' }), []);
  assert.deepEqual(change({ 'other/java/util/Map.java': null }), toList('base'));
  assert.deepEqual(change({ 'other/java/util/List.java': LIST, 'base/java/util/List.java': null }), toList('other'));
  // The own module gets the package: it wins.
  assert.deepEqual(change({ 'desktop/java/util/List.java': LIST }), toList('desktop'));
  assert.deepEqual(change({ 'desktop/java/util/List.java': null, 'other/java/util/List.java': null }), []);
  // The type of a static import appears; its method is static no more; it goes.
  const tool = (head) => `package p.q; public class Tool { public ${head}int max(int a) { return a; } }\n`;
  const file = `imports ${X}:: > one/p/q/Tool.java::`;
  assert.deepEqual(change({ 'one/p/q/Tool.java': tool('static ') }), [`calls ${X}::X.go > one/p/q/Tool.java::Tool.max`, file]);
  assert.deepEqual(change({ 'one/p/q/Tool.java': tool('') }), [file]);
  assert.deepEqual(change({ 'one/p/q/Tool.java': tool('static ') }), [`calls ${X}::X.go > one/p/q/Tool.java::Tool.max`, file]);
  assert.deepEqual(change({ 'one/p/q/Tool.java': null }), []);
  // A type of the package that is public no more.
  assert.deepEqual(change({ 'base/java/util/List.java': LIST }), toList('base'));
  assert.deepEqual(change({ 'base/java/util/List.java': LIST.replace('public class', 'class') }), [toList('base')[1]]);
});
