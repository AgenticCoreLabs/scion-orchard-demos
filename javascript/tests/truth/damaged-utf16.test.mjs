// A DAMAGED UTF-16 TEXT IS STORED, NOT SKIPPED. A file that looks like UTF-16 but holds half
// of a pair (a cut text, or a font whose bytes only look like letters) is scanned with the
// replacement sign in place of the damage. Without a finding it is stored byte for byte, and
// a secret beside the damage is masked all the same.
//
// Run: node --test test/truth/damaged-utf16.test.mjs

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test, { after } from 'node:test';
import { run } from '../../../../scion-orchard-js/src/front/cli.mjs';
import { idOf } from '../../../../scion-orchard-js/src/base/hash.mjs';
import { inspectSecrets, streamScanner, textForm } from '../../../../scion-orchard-js/src/truth/secrets.mjs';
import { openStore } from '../../../../scion-orchard-js/src/truth/store.mjs';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-damaged-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

const MADE_UP = ['Zx9k', 'Q2vL', 'm7Tr'].join('');
const SECRET = `pass${'word'} = "${MADE_UP}"\r\n`;
const LE = Buffer.from([0xff, 0xfe]);
const BE = Buffer.from([0xfe, 0xff]);
const le = (text) => Buffer.concat([LE, Buffer.from(text, 'utf16le')]);
const be = (text) => Buffer.concat([BE, Buffer.from(text, 'utf16le').swap16()]);

// Like the head of a font: numbers of two bytes, mostly small, and one that is half of a pair.
const FONT = Buffer.from([...Array.from({ length: 64 }, (_, i) => [0, i + 1]).flat(), 0xd8, 0x05, 0x00, 0x41, 0x7f]);

const DAMAGED = {
  'first-half-alone.txt': le('one \ud83d two\r\n'),
  'second-half-alone.txt': le('one \ude00 two\r\n'),
  'halves-turned-round.txt': be('one \ude00\ud83d two\r\n'),
  'cut-in-a-pair.txt': le('one two \ud83d'),
  'cut-in-a-letter.txt': Buffer.concat([be('one \ud800 two'), Buffer.from([0])]),
  'no-mark.txt': Buffer.from('a longer text without a mark \udc00 here\r\n', 'utf16le'),
  'font.ttf': FONT,
};

test('a damaged UTF-16 content without a secret stays as it is, byte for byte', () => {
  for (const [name, bytes] of Object.entries(DAMAGED)) {
    assert.match(textForm(bytes), /^utf16/, name);
    const before = Buffer.from(bytes);
    const look = inspectSecrets(bytes);
    assert.deepEqual(look.findings, [], name);
    assert.ok(look.mask().bytes.equals(bytes), name);
    assert.deepEqual(streamScanner().push(bytes), [], name);
    assert.ok(bytes.equals(before), name);
  }
});

test('damage does not hide a secret beside it', () => {
  for (const write of [le, be]) {
    const bytes = write(`one \ud83d two\r\n${SECRET}three\r\n`);
    const look = inspectSecrets(bytes);
    assert.deepEqual(look.findings.map((f) => f.line), [2]);
    const masked = look.mask();
    assert.deepEqual(masked.values.map(String), [MADE_UP]);
    assert.ok(masked.bytes.equals(write(`one \ufffd two\r\n${SECRET.replace(MADE_UP, '**MASKED**')}three\r\n`)));
    assert.equal(streamScanner().push(bytes).length, 1);
  }
});

test('a sound letter that is cut between two parts of a large file is no error', () => {
  const bytes = le(`ab\u{1f600}\r\n${SECRET}`);
  const scanner = streamScanner();
  assert.deepEqual(scanner.push(bytes.subarray(0, 8)), []); // the cut is inside the pair
  assert.equal(scanner.push(bytes.subarray(8)).length, 1);
});

test('read takes damaged files into the store, small and large, and skips none', async () => {
  const folder = path.join(tmp, 'work');
  const store = path.join(tmp, 'store');
  fs.mkdirSync(folder);
  // Over 4 MB a file is read in parts. This one has a letter of two halves on the cut.
  const large = le(`${'line\r\n'.repeat(349525)}\u{1f600}${'more\r\n'.repeat(1000)}`);
  assert.equal(large.readUInt16LE(4 * 1024 * 1024 - 2), 0xd83d);
  const files = { ...DAMAGED, 'large.txt': large };
  for (const [name, bytes] of Object.entries(files)) fs.writeFileSync(path.join(folder, name), bytes);
  const cli = async (...argv) => {
    const res = await run(['--json', '--store', store, '--keys', path.join(tmp, 'keys'), '--key', 'me', '--folder', folder, ...argv], { cwd: tmp, vars: { ORCHARD_KEY_PASSPHRASE: 'test-passphrase-123' } });
    assert.equal(res.exit, 0, res.out);
    return JSON.parse(res.out).result;
  };
  await cli('key', 'make', 'me');
  await cli('init', '--name', 'Damaged', '--class', 'code');
  const read = await cli('read', '--reason', 'the first version');
  assert.ok(!JSON.stringify(read).includes('U_INVALID_CHAR_FOUND'), JSON.stringify(read));
  const s = openStore(store);
  try {
    for (const [name, bytes] of Object.entries(files)) assert.ok(Buffer.from(s.content.get(idOf('content', bytes))).equals(bytes), name);
  } finally {
    s.close();
  }
});
