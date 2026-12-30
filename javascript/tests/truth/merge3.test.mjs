// The merge of two changes of one file keeps every line that either side added.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { merge3 } from '../../../../scion-orchard-js/src/truth/merge3.mjs';

const merged = (base, ours, theirs) => {
  const m = merge3(Buffer.from(base), Buffer.from(ours), Buffer.from(theirs));
  assert.equal(m.clean, true, JSON.stringify([base, ours, theirs]));
  return m.bytes.toString();
};

test('a line added after a last line without a line ending is kept', () => {
  assert.equal(merged('a\nb\nc', 'a\nb\nc\nd', 'x\na\nb\nc'), 'x\na\nb\nc\nd');
  assert.equal(merged('a\nb\nc', 'a\nb\nc\nd\n', 'x\na\nb\nc'), 'x\na\nb\nc\nd\n');
  assert.equal(merged('a\nb\nc', 'x\na\nb\nc', 'a\nb\nc\nd\ne'), 'x\na\nb\nc\nd\ne');
});

test('a last line that one side ends or takes away stays so', () => {
  assert.equal(merged('a\nb\nc', 'a\nb\nc\n', 'x\na\nb\nc'), 'x\na\nb\nc\n');
  assert.equal(merged('a\nb\nc\nd', 'a\nb\nc', 'x\na\nb\nc\nd'), 'x\na\nb\nc');
});

test('two different ends of one file are a conflict, never a silent choice', () => {
  const m = merge3(Buffer.from('a\nb\nc'), Buffer.from('a\nb\nc\nd'), Buffer.from('a\nb\nc\ne'));
  assert.equal(m.clean, false);
  assert.equal(m.kind, 'lines');
});
