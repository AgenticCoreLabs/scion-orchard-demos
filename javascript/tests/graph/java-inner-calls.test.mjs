// A BARE CALL IN JAVA MEANS A METHOD OF THE CLASS IT STANDS IN, OF A CLASS THAT ONE EXTENDS,
// OR OF A CLASS AROUND IT, THE NEAREST FIRST (graph/links.mjs: Scope.nearby). What is tested:
//   1. the outer method, two levels, an inherited method, the own method before the outer one;
//   2. `new Name()`: the class and not its maker, the nearest class of that name;
//   3. what is not linked: a method of Object, of an enum or of a record, a method that a
//      static class cannot reach, a private method of a base, a method that a base outside
//      the project may have too; a call never means a field;
//   4. classes that extend themselves or each other, and very deep nests, end soon;
//   5. a build of the changed files only gives the links of a build from nothing, when a base
//      class in another file gains or loses the method.
//
// Run: node --test test/graph/java-inner-calls.test.mjs

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { fileURLToPath } from 'node:url';
import { buildGraph, graphOf } from '../../../../scion-orchard-js/src/graph/build.mjs';
import { explainFile, scopeOf } from '../../../../scion-orchard-js/src/graph/links.mjs';
import { readText } from '../../../../scion-orchard-js/src/graph/reader/index.mjs';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';

// A view made of texts: what links.mjs asks of the view of a line, and no more.
function viewFor(texts) {
  const readings = new Map(Object.entries(texts).map(([p, text]) => [p, { ...readText(p, text), state: 'read' }]));
  const nodes = [...readings].flatMap(([p, r]) => r.pieces.map((x) => ({ ...x, path: p, language: r.language })));
  const ids = new Set([...readings.keys()].map((p) => `${p}:`).concat(nodes.map((n) => `${n.path}:${n.qual}`)));
  return {
    reading: (p) => readings.get(p) || null,
    idAt: (p, qual) => (ids.has(`${p}:${qual}`) ? `${p}:${qual}` : null),
    byName: (name) => nodes.filter((n) => n.name === name),
    files: (under = '') => [...readings.keys()].filter((p) => under === '' || p.startsWith(`${under}/`)).sort(),
  };
}

// The links of one kind out of a file: "Outer.Handler.run > Outer.reset"; the path stands
// before a piece of another file.
function linksOf(texts, file = 'a/Outer.java', kind = 'calls') {
  const view = viewFor(typeof texts === 'string' ? { [file]: texts } : texts);
  const short = (id) => (id.startsWith(`${file}:`) ? id.slice(file.length + 1) : id);
  return explainFile(view, file, view.reading(file)).links.filter((l) => l.kind === kind).map((l) => `${short(l.from)} > ${short(l.to)}`).sort();
}

test('a call in an inner class reaches the method of the class around it', () => {
  assert.deepEqual(linksOf('class Outer { void reset() {} class Handler { void run() { reset(); } } }'), ['Outer.Handler.run > Outer.reset']);
});

test('two levels, from an interface, an enum and a static class', () => {
  assert.deepEqual(linksOf(`class Outer {
  static void reset() {}
  class A { class B { void run() { reset(); } } }
  interface I { default void run() { reset(); } }
  enum E { ONE; void run() { reset(); } }
  static class S { int left = first(); void run() { reset(); } }
  static int first() { return 1; }
}`), ['Outer.A.B.run > Outer.reset', 'Outer.E.run > Outer.reset', 'Outer.I.run > Outer.reset', 'Outer.S.left > Outer.first', 'Outer.S.run > Outer.reset']);
});

test('the nearest class that has the method wins, itself or by what it extends', () => {
  const files = {
    'a/Base.java': 'package a; public class Base { protected void close() {} void open() {} }',
    'a/Outer.java': `package a;
class Outer extends Base {
  void close() {}
  void reset() {}
  class Own { void reset() {} void run() { reset(); } }
  class Kid extends Base { void run() { close(); reset(); } }
  class Plain { void run() { close(); open(); } }
  void go() { open(); }
}`,
  };
  assert.deepEqual(linksOf(files), [
    'Outer.Kid.run > Outer.reset', 'Outer.Kid.run > a/Base.java:Base.close',
    'Outer.Own.run > Outer.Own.reset',
    'Outer.Plain.run > Outer.close', 'Outer.Plain.run > a/Base.java:Base.open',
    'Outer.go > a/Base.java:Base.open',
  ]);
});

test('a default method of an interface is inherited too', () => {
  assert.deepEqual(linksOf(`class Outer { void show() {}
  interface Seen { default void show() {} }
  class Part implements Seen { void run() { show(); } }
}`), ['Outer.Part.run > Outer.Seen.show']);
});

test('a class that extends the class around it finds its methods, not its maker', () => {
  // As java/awt/geom/Path2D.java: Float extends Path2D and stands in it.
  const text = `class Outer {
  Outer() {}
  final void rule(int r) {}
  static class Float extends Outer { Float() { rule(1); } Outer copy() { return new Outer(); } }
}`;
  assert.deepEqual(linksOf(text, 'a/Outer.java', 'extends'), ['Outer.Float > Outer']);
  assert.deepEqual(linksOf(text), ['Outer.Float.Float > Outer.rule', 'Outer.Float.copy > Outer']);
});

test('new Name() means the nearest class of that name', () => {
  const files = {
    'a/Node.java': 'package a; class Node {}',
    'a/Base.java': 'package a; public class Base { public static class Leaf {} static class Root {} }',
    'a/Root.java': 'package a; class Root {}',
    'a/Outer.java': `package a;
class Outer {
  static class Node { Node() {} }
  class Maker { Object run() { return new Node(); } Object more() { return new Maker(); } }
  class Kid extends Base { Object leaf() { return new Leaf(); } Object base() { return new Base(); } Object root() { return new Root(); } }
  class List { class Node {} Object run() { return new Node(); } }
  class Chain extends Node {}
}`,
  };
  // Base.Root may be private in its file: the class of the package comes first.
  assert.deepEqual(linksOf(files), [
    'Outer.Kid.base > a/Base.java:Base', 'Outer.Kid.leaf > a/Base.java:Base.Leaf', 'Outer.Kid.root > a/Root.java:Root',
    'Outer.List.run > Outer.List.Node', 'Outer.Maker.more > Outer.Maker', 'Outer.Maker.run > Outer.Node',
  ]);
  assert.deepEqual(linksOf(files, 'a/Outer.java', 'extends'), ['Outer.Chain > Outer.Node', 'Outer.Kid > a/Base.java:Base']);
});

test('what an inner class has by itself is not looked for around it', () => {
  assert.deepEqual(linksOf(`class Outer {
  public String toString() { return ""; }
  static Object[] values() { return null; }
  int size() { return 0; }
  class In { String run() { return toString(); } }
  enum E { ONE; Object run() { return values(); } }
  record R(int size) { int run() { return size(); } }
}`), []);
});

test('a method that a static class cannot call is not linked', () => {
  // The code can only mean a close() that Far has from further up.
  assert.deepEqual(linksOf(`class Outer {
  void close() {}
  void open() {} static void open(int x) {}
  static class Far {}
  static class In extends Far { void run() { close(); open(1); } }
}`), ['Outer.In.run > Outer.open']);
});

test('past a class whose base is not in the project no method is linked: it may be a method of that base', () => {
  assert.deepEqual(linksOf(`class Outer {
  void open() {}
  class Child extends Frame { void start() { open(); own(); new Job(); } void own() {} class Deep { void go() { open(); own(); } } }
  class Job implements Runnable { public void run() { open(); } }
  class Plain { void run() { open(); } }
}`), ['Outer.Child.Deep.go > Outer.Child.own', 'Outer.Child.start > Outer.Child.own', 'Outer.Child.start > Outer.Job', 'Outer.Job.run > Outer.open', 'Outer.Plain.run > Outer.open']);
});

test('a method that a class around only inherits is not linked past a class with a base of its own', () => {
  assert.deepEqual(linksOf({
    'a/Base.java': 'package a; public class Base { public void paint() {} }',
    'a/Outer.java': 'package a; class Outer extends Base { class Pane extends Far { void run() { paint(); } } class Job implements Runnable { public void run() { paint(); } } }',
  }), ['Outer.Job.run > a/Base.java:Base.paint']);
});

test('a private method of a base is not inherited, and a call never means a field', () => {
  assert.deepEqual(linksOf(`class Outer {
  int size;
  int size() { return size; }
  int count;
  void init() {}
  static class Base { private void init() {} }
  class In extends Base { void run() { init(); size(); count(); } }
  int go() { return size() + this.size(); }
}`), ['Outer.In.run > Outer.init', 'Outer.In.run > Outer.size#2', 'Outer.go > Outer.size#2']);
  const view = viewFor({ 'a/Outer.java': 'class Outer { Object handler; void run() {} }' });
  const scope = scopeOf(view, 'a/Outer.java', view.reading('a/Outer.java'));
  assert.equal(scope.resolve('handler', 'Outer.run').qual, 'Outer.handler', 'a name that is no call may be a field');
});

test('a name of the file and of the package is found as before', () => {
  assert.deepEqual(linksOf({
    'a/Mate.java': 'package a; class Mate { static void help() {} }',
    'b/Tool.java': 'package b; public class Tool { public static int max() { return 1; } }',
    'a/Outer.java': `package a;
import static b.Tool.max;
class Outer { class In { void run() { new Mate(); new Beside(); max(); gone(); } } }
class Beside {}`,
  }), ['Outer.In.run > Beside', 'Outer.In.run > a/Mate.java:Mate', 'Outer.In.run > b/Tool.java:Tool.max']);
});

// (C and D name no other class: their base counts as one that is not in the project.)
test('classes that extend themselves or each other end', () => {
  assert.deepEqual(linksOf(`class Outer extends Outer {
  void reset() {}
  class A extends B { void run() { reset(); gone(); one(); } void two() {} }
  class B extends A { void one() { two(); gone(); } }
  class C extends C { void run() { reset(); } class C extends C { void run() { reset(); } } }
  class D extends Outer.D { void run() { reset(); } }
}
class Up extends Down { void run() { gone(); } }
class Down extends Up { void run() { gone(); } }`), [
    'Outer.A.run > Outer.B.one', 'Outer.A.run > Outer.reset', 'Outer.B.one > Outer.A.two',
  ]);
});

test('very deep nests and very many calls are linked soon', () => {
  const nest = (deep) => `${Array.from({ length: deep }, (_, k) => `class C${k} extends C${Math.max(k - 1, 0)} { void m${k}() { m${k - 1}(); gone(); }`).join('\n')}${' }'.repeat(deep)}`;
  const many = `class Outer { void reset() {}\n${Array.from({ length: 1500 }, (_, k) => `class K${k} extends K${(k + 1) % 1500} { void run() { reset(); gone(); } }`).join('\n')} }`;
  const t = Date.now();
  assert.equal(linksOf(nest(90)).length, 89);
  linksOf(nest(150)); // the reader cuts the long quals of such a nest: it only has to end
  assert.equal(linksOf(many).length, 1500);
  assert.ok(Date.now() - t < 10000, `it took ${Date.now() - t} ms`);
});

// ── a build of the changed files only, and a build from nothing ──────────────

const root = path.resolve(fileURLToPath(new URL('../../../../scion-orchard-js/', import.meta.url)));
const base = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-java-inner-'));
after(() => fs.rmSync(base, { recursive: true, force: true }));

test('when a base in another file changes, the build gives the links of a rebuild', () => {
  const work = path.join(base, 'w');
  const storeDir = path.join(base, 'store');
  const env = { ...process.env, ORCHARD_KEYS: path.join(base, 'keys'), ORCHARD_STORE: storeDir, ORCHARD_FOLDER: work, ORCHARD_KEY: 'owner' };
  const orchard = (...args) => execFileSync(process.execPath, ['--disallow-code-generation-from-strings', path.join(root, 'bin', 'orchard.mjs'), ...args], { cwd: work, env, encoding: 'utf8' });
  const write = (name, text) => fs.writeFileSync(path.join(work, 'a', name), text);
  const links = (rebuild) => {
    const store = openStore(storeDir, { readOnly: false });
    try {
      assert.equal(Boolean(buildGraph(store, 'work', { rebuild }).rebuilt), rebuild);
      const view = graphOf(store, 'work');
      const at = (id) => `${view.node(id).path}:${view.node(id).qual}`;
      return view.files().flatMap((p) => view.inFile(p)).flatMap((n) => view.out(n.id)).map((l) => `${l.kind} ${at(l.from)} > ${at(l.to)} ${l.rule} ${l.evidence.map((e) => e.line)}`).sort();
    } finally {
      store.close();
    }
  };
  const calls = (list) => list.filter((l) => l.startsWith('calls ')).map((l) => l.split(' ').slice(1, 4).join(' ').replaceAll('a/', '').replaceAll('.java', ''));

  fs.mkdirSync(path.join(work, 'a'), { recursive: true });
  fs.mkdirSync(env.ORCHARD_KEYS);
  write('Base.java', 'package a; public class Base { }');
  write('Outer.java', 'package a;\nclass Outer {\n  void reset() {}\n  class In extends Base { void run() { reset(); new Leaf(); } }\n}\n');
  write('Leaf.java', 'package a; class Leaf {}');
  write('Other.java', 'package a; class Other { void reset() {} }');
  orchard('key', 'make', 'owner');
  orchard('init', '--name', 'inner', '--class', 'code');

  const outer = 'Outer:Outer.In.run > Outer:Outer.reset';
  const inherited = 'Outer:Outer.In.run > Base:Base.reset';
  const leaf = 'Outer:Outer.In.run > Leaf:Leaf';
  const steps = [
    ['the base has no such method', null, [leaf, outer]],
    ['the base gains the method', () => write('Base.java', 'package a; public class Base { void reset() {} }'), [inherited, leaf]],
    ['the base has a field of that name only', () => write('Base.java', 'package a; public class Base { int reset; }'), [leaf, outer]],
    ['the field and the method', () => write('Base.java', 'package a; public class Base { int reset; void reset() {} }'), [`${inherited}#2`, leaf]],
    ['the base loses the method', () => write('Base.java', 'package a; public class Base { }'), [leaf, outer]],
    ['the base gains a class that may be private', () => write('Base.java', 'package a; public class Base { static class Leaf {} }'), [leaf, outer]],
    ['that class is public', () => write('Base.java', 'package a; public class Base { public static class Leaf {} }'), ['Outer:Outer.In.run > Base:Base.Leaf', outer]],
    ['the base is gone', () => write('Base.java', 'package a; public class Bose { void reset() {} }'), [leaf]],
    ['the base is back', () => write('Base.java', 'package a; public class Base { public void reset() {} }'), [inherited, leaf]],
  ];
  for (const [what, change, want] of steps) {
    if (change) change();
    orchard('read', '--line', 'work', '--reason', what);
    if (!change) links(true);
    const built = links(false);
    assert.deepEqual(calls(built), want.sort(), what);
    assert.deepEqual(links(true), built, `${what}: a rebuild gives the same links`);
  }
});
