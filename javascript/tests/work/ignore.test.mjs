// WHAT THE IGNORE FILES LEAVE OUT. A walk of a folder leaves out what Git leaves out, and an
// odd pattern never switches off the other patterns of its file.
//
// Run: node --test test/work/ignore.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { isIgnored } from '../../../../scion-orchard-js/src/work/ignore.mjs';
import { walk } from '../../../../scion-orchard-js/src/work/walk.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-ignore-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

let made = 0;
function folder(files) {
  const root = path.join(tmp, String((made += 1)));
  for (const [rel, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    fs.writeFileSync(path.join(root, rel), text);
  }
  return root;
}
const taken = (root) => walk(root, true).items.map((i) => i.rel);

test('an odd pattern does not switch off the others of its file', () => {
  const files = { '.env': 'K=v\n', 'node_modules/a.js': 'x\n', 'a.js': 'x\n' };
  for (const odd of ['[z-a]', '[', '[]', '[[:nothing:]]', '[a-[:digit:]]', '[\\', '[^', '**[b-a]**']) {
    const root = folder({ ...files, '.gitignore': `${odd}\nnode_modules/\n.env\n` });
    assert.deepEqual(taken(root), ['.gitignore', 'a.js'], `the pattern ${odd}`);
  }
});

test('a set in brackets means what it means in Git', () => {
  for (const [pattern, name, want] of [
    ['[a-c]', 'b', true],
    ['[z-a]', 'z', true],
    ['[z-a]', 'm', false],
    ['[!a-c]', 'b', false],
    ['[^a-c]', 'd', true],
    ['[]a]', ']', true],
    ['[a-]', '-', true],
    ['[-a]', '-', true],
    ['[a\\-c]', 'b', false],
    ['[a\\-c]', '-', true],
    ['[[:digit:]_]', '7', true],
    ['[[:digit:]_]', '_', true],
    ['[.]', 'x', false],
    ['[^]]', ']', false],
  ]) {
    const root = folder({ '.gitignore': `${pattern}\n` });
    assert.equal(isIgnored(root, name, { isDir: false }), want, `${pattern} on ${name}`);
  }
});

test('the ignore files of every folder count, and .orchardignore wins', () => {
  const root = folder({
    '.gitignore': 'node_modules/\n*.log\n',
    '.orchardignore': '.env\n!keep.log\n',
    'src/.gitignore': 'gen/*\n!gen/keep.js\n',
    '.git/info/exclude': 'private.txt\n',
    ...Object.fromEntries(['node_modules/x/a.js', 'a.log', 'keep.log', '.env', 'private.txt', 'src/a.js', 'src/gen/g.js', 'src/gen/keep.js', 'gen/other.js'].map((f) => [f, 'x\n'])),
  });
  assert.deepEqual(taken(root), ['.gitignore', '.orchardignore', 'gen/other.js', 'keep.log', 'src/.gitignore', 'src/a.js', 'src/gen/keep.js']);
});
