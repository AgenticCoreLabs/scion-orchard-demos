// THE READER FOR JAVA (graph/reader/java.mjs). What is tested:
//   1. a class or an interface marked `non-sealed` is a piece, with its methods and what it extends;
//   2. a method that a class with no name, a constant of an enum or a local class declares
//      is not counted as a call, and the calls inside it still are.
//
// Run: node --test test/graph/java-reader.test.mjs

import assert from 'node:assert/strict';
import test from 'node:test';
import { readText } from '../../../../scion-orchard-js/src/graph/reader/index.mjs';

const calls = (r) => r.refs.filter((x) => x.kind === 'call').map((x) => `${x.from} > ${x.name}`).sort();

test('a non-sealed class is a piece', () => {
  const r = readText('a/Shape.java', `package a;
public sealed interface Shape permits Circle, Square, Free {}
public non-sealed class Square implements Shape { int side() { return width(); } int width() { return 2; } }
abstract non-sealed class Circle extends Round implements Shape {
  public static non-sealed class Small extends Circle { void draw() {} }
}
non-sealed interface Free extends Shape { void run(); }
`);
  assert.deepEqual(r.pieces.filter((p) => p.kind !== 'file').map((p) => `${p.kind} ${p.qual} ${p.exported}`).sort(), [
    'class Circle false', 'class Circle.Small true', 'class Square true',
    'method Circle.Small.draw false', 'method Free.run true', 'method Square.side false', 'method Square.width false',
    'type Free false', 'type Shape true',
  ]);
  assert.deepEqual(r.refs.filter((x) => x.kind === 'extends').map((x) => `${x.from} > ${x.name}`).sort(), [
    'Circle > Round', 'Circle > Shape', 'Circle.Small > Circle', 'Free > Shape', 'Square > Shape',
  ]);
  assert.deepEqual(calls(r), ['Square.side > width']);
  assert.deepEqual(r.problems, []);
});

test('a method declared in a class with no name is not a call', () => {
  const r = readText('a/Job.java', `package a;
class Job {
  Runner make(int non, int sealed) {
    int left = non-sealed;
    return new Runner() {
      @Override public void run() { work(); }
      boolean ready() throws IOException { return check(left); }
      List<String> names() { return all(); }
      int[] sizes() { return measure(); }
      <T> T pick(T x) { return choose(x); }
    };
  }
  void local() {
    class Part { Part() { begin(); } void close() { end(); } }
    interface Door { int open(); }
    new Part().close();
  }
  int guard(Object o) {
    return switch (o) {
      case String s when valid(s) -> size(s);
      case Integer i when i > least() -> { yield count(i); }
      default -> throw fail(o);
    };
  }
  enum Mode { FAST { int speed() { return top(); } }; abstract int speed(); }
}
`);
  assert.deepEqual(calls(r), [
    'Job.Mode > top',
    'Job.guard > count', 'Job.guard > fail', 'Job.guard > least', 'Job.guard > size', 'Job.guard > valid',
    'Job.local > Part', 'Job.local > begin', 'Job.local > close', 'Job.local > end',
    'Job.make > Runner', 'Job.make > all', 'Job.make > check', 'Job.make > choose', 'Job.make > measure', 'Job.make > work',
  ]);
});

test('an annotation may stand between the other words of a method, a field or a class', () => {
  const r = readText('a/Vec.java', `package a;
public final @Deprecated class Vec {
  final @Override @ForceInline
  long bits(long x) { return broadcast(x); }
  public @Inline(value = "a", n = 2) static final int WIDTH = 8;
  static @SuppressWarnings({"a", "b"}) <T> T pick(T x) { return x; }
  protected @interface Note { int n(); }
  final public @interface Mark {}
}
`);
  assert.deepEqual(r.pieces.map((p) => `${p.kind} ${p.qual}`), [
    'file ', 'class Vec', 'method Vec.bits', 'variable Vec.WIDTH', 'method Vec.pick', 'type Vec.Note', 'method Vec.Note.n', 'type Vec.Mark',
  ]);
  assert.deepEqual(calls(r), ['Vec.bits > broadcast']);
  assert.deepEqual(r.problems, []);
});
