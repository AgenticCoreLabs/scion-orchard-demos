// IN JAVA A CLASS HAS THE METHODS OF EVERY CLASS ABOVE IT, IN WHATEVER FILE EACH STANDS
// (graph/links.mjs: Scope.javaLine). What is tested:
//   1. a method two and more steps up, in other packages; the nearest class wins; a class
//      before an interface; two interfaces at one distance: not guessed;
//   2. a private method is passed by; a class outside the project at the top: what the classes
//      below it have is linked, what they have not is not looked for around the call;
//   3. classes that extend each other through files end;
//   4. a build of the changed files only gives the links of a build from nothing when a class
//      in the middle changes, though the file with the call names only the lowest one.
//
// Run: node --test test/graph/java-base-line.test.mjs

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

test('a method two and three steps up, through other packages', () => {
  assert.deepEqual(linksOf({
    'a/Outer.java': 'package a; import b.Mid; class Outer extends Mid { void run() { far(); middle(); top(); } class In { void go() { far(); } } }',
    'b/Mid.java': 'package b; import c.High; public class Mid extends High { public void middle() {} }',
    'c/High.java': 'package c; public class High extends Top { public void far() {} }',
    'c/Top.java': 'package c; public class Top { public void top() {} public void far() {} public void middle() {} }',
    'a/High.java': 'package a; class High { void far() {} void top() {} }',
  }), ['Outer.In.go > c/High.java:High.far', 'Outer.run > b/Mid.java:Mid.middle', 'Outer.run > c/High.java:High.far', 'Outer.run > c/Top.java:Top.top']);
});

test('a class wins over an interface; two interfaces at one distance are not guessed', () => {
  assert.deepEqual(linksOf({
    'a/Outer.java': 'package a; class Outer extends Mid implements I { void run() { both(); one(); two(); deep(); } }',
    'a/Mid.java': 'package a; class Mid extends Top implements J {}',
    'a/Top.java': 'package a; class Top { void both() {} }',
    'a/I.java': 'package a; interface I extends K { void both(); void one(); void two(); }',
    'a/J.java': 'package a; interface J { void two(); }',
    'a/K.java': 'package a; interface K { void deep(); }',
  }), ['Outer.run > a/I.java:I.one', 'Outer.run > a/K.java:K.deep', 'Outer.run > a/Top.java:Top.both']);
});

test('a private method is passed by, near and far', () => {
  assert.deepEqual(linksOf({
    'a/Outer.java': 'package a; class Outer extends Mid { void run() { far(); hid(); } }',
    'a/Mid.java': 'package a; class Mid extends Top { private void far() {} }',
    'a/Top.java': 'package a; class Top { void far() {} private void hid() {} }',
  }), ['Outer.run > a/Top.java:Top.far']);
});

test('a class outside the project at the top of the line', () => {
  assert.deepEqual(linksOf({
    'a/Outer.java': 'package a; class Outer { void own() {} void near() {} class In extends Mid { void run() { own(); near(); } } }',
    'a/Mid.java': 'package a; import org.lib.Far; class Mid extends Far { void near() {} }',
  }), ['Outer.In.run > a/Mid.java:Mid.near']);
});

test('classes that extend each other through files end', () => {
  assert.deepEqual(linksOf({
    'a/Outer.java': 'package a; class Outer extends Mid { void run() { gone(); here(); } }',
    'a/Mid.java': 'package a; class Mid extends Top implements I {}',
    'a/Top.java': 'package a; class Top extends Outer implements I { void here() {} }',
    'a/I.java': 'package a; interface I extends J {}',
    'a/J.java': 'package a; interface J extends I {}',
  }), ['Outer.run > a/Top.java:Top.here']);
});

const root = path.resolve(fileURLToPath(new URL('../../../../scion-orchard-js/', import.meta.url)));
const base = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-java-inner-'));
after(() => fs.rmSync(base, { recursive: true, force: true }));

test('when a class in the middle changes, the build gives the links of a rebuild', () => {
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
  fs.mkdirSync(path.join(work, 'b'), { recursive: true });
  fs.mkdirSync(env.ORCHARD_KEYS);
  // The file with the call names Low only; nothing in it changes from here on.
  write('Outer.java', 'package a;\nclass Outer {\n  void reset() {}\n  class In extends Low { void run() { reset(); } }\n}\n');
  write('Low.java', 'package a; class Low extends Mid {}');
  write('Mid.java', 'package a; class Mid {}');
  write('Top.java', 'package a; public class Top { public void reset() {} }');
  orchard('key', 'make', 'owner');
  orchard('init', '--name', 'line', '--class', 'code');
  const from = 'Outer:Outer.In.run > ';
  const [outer, mid, top, far] = ['Outer:Outer.reset', 'Mid:Mid.reset', 'Top:Top.reset', 'b/Top:Top.reset'].map((to) => from + to);
  const steps = [
    ['nothing above has it', null, [outer]],
    ['the middle extends a class that has it', () => write('Mid.java', 'package a; class Mid extends Top {}'), [top]],
    ['an import names another class of that name', () => {
      write('../b/Top.java', 'package b; public class Top { public void reset() {} }');
      write('Mid.java', 'package a; import b.Top; class Mid extends Top {}');
    }, [far]],
    ['that file is gone: the class is outside the project', () => fs.rmSync(path.join(work, 'b', 'Top.java')), []],
    ['the import is gone too', () => write('Mid.java', 'package a; class Mid extends Top {}'), [top]],
    ['the method is private', () => write('Top.java', 'package a; public class Top { private void reset() {} }'), [outer]],
    ['the middle has it', () => write('Mid.java', 'package a; class Mid extends Top { void reset() {} }'), [mid]],
    ['the middle is gone', () => fs.rmSync(path.join(work, 'a', 'Mid.java')), []],
    ['the middle is an interface now', () => write('Mid.java', 'package a; interface Mid { void reset(); }'), 'any'],
    ['the middle extends nothing', () => write('Mid.java', 'package a; class Mid {}'), [outer]],
  ];
  for (const [what, change, want] of steps) {
    if (change) change();
    orchard('read', '--line', 'work', '--reason', what);
    if (!change) links(true);
    const built = links(false);
    if (want !== 'any') assert.deepEqual(calls(built), want, what);
    assert.deepEqual(links(true), built, `${what}: a rebuild gives the same links`);
  }
});
