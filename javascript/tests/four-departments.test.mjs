// DEEP FULL-ORG + PLAYBOOK -> IC FINAL FILE -> TAG -> KNOWLEDGE BASE -> OFFBOARDING E2E SUITE
//
// Verifies across CEO, CTO (Engineering + AI Actor), HR, and Finance:
//   1. Multi-department access boundaries (`access set`, `restricted add`, `access check`, `search`, `checkout`).
//   2. Full unbroken Playbook -> Run -> Piece Give (with duplicate EXISTS guard) -> AI Actor MCP session
//      (`actors.own_tools` default-deny + allowlist) -> IC Final File Creation -> Guarded `main` Proposal & Votes ->
//      `tag add` -> Scoped IC `graph build` refusal -> CEO `graph build` -> `tag find` / `search` / `brain search` ->
//      `artifact save` -> `piece check --met --artifact` -> `judge --yes`.
//   3. Cross-department org-tree authority (CTO cannot assign directly to sibling Finance Head; CEO cannot hijack CTO's run).
//   4. Finance IC parallel Playbook -> Final File -> Tag -> KB Isolation (visible to Finance & CEO; 0 rows/counts for Eng & HR).
//   5. Mid-run IC offboarding (`builder off`) immediately revokes store access (`status` / `search` -> NOT_ALLOWED).

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

// The program is the folder scion-orchard-js beside this repository, or the one that SCION_JS names.
const BIN = path.join(process.env.SCION_JS ?? fileURLToPath(new URL('../../../scion-orchard-js', import.meta.url)), 'bin', 'orchard.mjs');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'orchard-org-kb-e2e-'));
after(() => fs.rmSync(tmp, { recursive: true, force: true }));

test('deep E2E: CEO/CTO/HR/Finance isolation, Playbook -> IC final file -> KB tag -> approval, and mid-run offboarding', async () => {
  const store = path.join(tmp, 'store');
  const keys = path.join(tmp, 'keys');
  const desk = path.join(tmp, 'desk');
  fs.mkdirSync(desk, { recursive: true });
  const env = { ...process.env, ORCHARD_KEY_PASSPHRASE: 'org-kb-e2e-pass' };

  const call = (args, key = null, folder = null) => {
    const full = ['--disallow-code-generation-from-strings', BIN, '--json', '--keys', keys];
    if (key) full.push('--key', key);
    if (key && !(args[0] === 'key' && args[1] === 'make')) full.push('--store', store);
    if (folder) full.push('--folder', folder);
    full.push(...args);
    try {
      const out = execFileSync(process.execPath, full, { env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
      return { code: 0, json: JSON.parse(out) };
    } catch (e) {
      const raw = (e.stdout || e.stderr || '').toString().trim();
      let parsed = null;
      try { parsed = JSON.parse(raw); } catch { parsed = { raw }; }
      return { code: e.status ?? 1, json: parsed };
    }
  };
  const must = (args, key = null, folder = null) => {
    const r = call(args, key, folder);
    assert.equal(r.code, 0, `${args.join(' ')} (as ${key}) failed: ${JSON.stringify(r.json)}`);
    return r.json.result;
  };

  // 1. Org Hierarchy: CEO -> CTO / HR Head / Finance Head -> ICs + AI Actor
  const kCeo = must(['key', 'make', 'ceo']);
  const kCto = must(['key', 'make', 'cto']);
  const kEngIc = must(['key', 'make', 'eng-ic']);
  const kAiEng = must(['key', 'make', 'ai-eng']);
  const kHrHead = must(['key', 'make', 'hr-head']);
  const kHrIc = must(['key', 'make', 'hr-ic']);
  const kFinHead = must(['key', 'make', 'fin-head']);
  const kFinIc = must(['key', 'make', 'fin-ic']);

  must(['init', '--name', 'acme-corp', '--class', 'internal'], 'ceo');
  must(['store', 'add', store, '--store-kind', 'playbooks', '--name', 'playbooks', '--reason', 'unified org playbook store'], 'ceo');

  const addPerson = (k, name) => {
    must(['key', 'add', '--public', k.public, '--name', name, '--kind', 'person', '--right', 'code'], 'ceo');
    return `p-${k.key.slice(2, 12)}`;
  };
  const pCto = addPerson(kCto, 'cto');
  const pEngIc = addPerson(kEngIc, 'eng-ic');
  const pHrHead = addPerson(kHrHead, 'hr-head');
  const pHrIc = addPerson(kHrIc, 'hr-ic');
  const pFinHead = addPerson(kFinHead, 'fin-head');
  const pFinIc = addPerson(kFinIc, 'fin-ic');

  for (const t of ['executive', 'engineering', 'hr', 'finance']) {
    must(['team', 'add', t, '--reason', `create ${t} team`], 'ceo');
  }
  const bCeo = must(['builder', 'add', kCeo.key, '--function', 'ceo', '--team', 'executive', '--name', 'CEO', '--reason', 'ceo'], 'ceo');
  const ceoPerson = bCeo.person || 'owner';
  must(['builder', 'add', kCto.key, '--function', 'cto', '--team', 'engineering', '--manager', ceoPerson, '--name', 'CTO', '--reason', 'cto'], 'ceo');
  must(['builder', 'add', kEngIc.key, '--function', 'developer', '--team', 'engineering', '--manager', pCto, '--name', 'Eng IC', '--reason', 'eng-ic'], 'ceo');
  must(['builder', 'add', kHrHead.key, '--function', 'hr-head', '--team', 'hr', '--manager', ceoPerson, '--name', 'HR Head', '--reason', 'hr-head'], 'ceo');
  must(['builder', 'add', kHrIc.key, '--function', 'hr-specialist', '--team', 'hr', '--manager', pHrHead, '--name', 'HR IC', '--reason', 'hr-ic'], 'ceo');
  must(['builder', 'add', kFinHead.key, '--function', 'finance-head', '--team', 'finance', '--manager', ceoPerson, '--name', 'Finance Head', '--reason', 'fin-head'], 'ceo');
  must(['builder', 'add', kFinIc.key, '--function', 'analyst', '--team', 'finance', '--manager', pFinHead, '--name', 'Finance IC', '--reason', 'fin-ic'], 'ceo');
  must(['rules', 'set', `trusted=${ceoPerson},${pCto},${pHrHead},${pFinHead}`], 'ceo');

  // 2. Seed Department Folders + Access & Restricted Isolation
  for (const d of ['exec', 'eng', 'hr', 'finance']) fs.mkdirSync(path.join(desk, d), { recursive: true });
  fs.writeFileSync(path.join(desk, 'exec/strategy.md'), '# ACME 2026 Strategy\nQ4 launch roadmap.\n');
  fs.writeFileSync(path.join(desk, 'eng/architecture.md'), '# Core Architecture\nEvent-driven pipeline.\n');
  fs.writeFileSync(path.join(desk, 'hr/salaries-2026.csv'), 'employee,salary_usd\nCEO,450000\nHR_PAYROLL_MARKER_ALPHA\n');
  fs.writeFileSync(path.join(desk, 'finance/q4-board-model.csv'), 'quarter,arr_usd\nQ4,18500000\nFIN_BOARD_MARKER_OMEGA\n');
  must(['read', '--line', 'main', '--reason', 'seed department folders'], 'ceo', desk);

  must(['access', 'set', 'write', '--person', ceoPerson, '--reason', 'CEO full store access'], 'ceo');
  must(['access', 'set', 'write', '--team', 'engineering', '--path', 'eng', '--reason', 'Eng on eng/'], 'ceo');
  must(['access', 'set', 'write', '--team', 'engineering', '--path', 'q4-launch', '--reason', 'Eng on playbook'], 'ceo');
  must(['access', 'set', 'write', '--team', 'hr', '--path', 'hr', '--reason', 'HR on hr/'], 'ceo');
  must(['access', 'set', 'write', '--team', 'finance', '--path', 'finance', '--reason', 'Finance on finance/'], 'ceo');
  must(['access', 'set', 'read', '--team', 'finance', '--path', 'q4-launch', '--reason', 'Finance read playbook'], 'ceo');
  must(['restricted', 'add', 'file', 'hr/salaries-2026.csv', '--reason', 'confidential payroll'], 'ceo');
  must(['restricted', 'add', 'file', 'finance/q4-board-model.csv', '--reason', 'confidential financials'], 'ceo');
  must(['graph', 'build'], 'ceo');

  assert.equal(must(['access', 'check', pEngIc, '--path', 'hr/salaries-2026.csv'], 'ceo').read.ok, false);
  assert.equal(must(['access', 'check', pEngIc, '--path', 'finance/q4-board-model.csv'], 'ceo').read.ok, false);
  assert.equal(must(['access', 'check', pHrIc, '--path', 'finance/q4-board-model.csv'], 'ceo').read.ok, false);
  assert.equal(must(['access', 'check', pFinIc, '--path', 'hr/salaries-2026.csv'], 'ceo').read.ok, false);
  assert.equal(JSON.stringify(call(['search', 'HR_PAYROLL_MARKER_ALPHA'], 'eng-ic')).includes('salaries-2026'), false);
  assert.equal(JSON.stringify(call(['search', 'FIN_BOARD_MARKER_OMEGA'], 'hr-ic')).includes('q4-board-model'), false);

  // 3. Playbook Publish -> Run Open -> Piece Give + Duplicate Guard
  const pbDir = path.join(desk, 'q4-launch');
  fs.mkdirSync(path.join(pbDir, 'phases'), { recursive: true });
  fs.writeFileSync(path.join(pbDir, 'PLAYBOOK.md'), `---\nname: q4-launch\ntitle: Q4 Launch\ndescription: Launch playbook.\ngoal: Spec shipped and tagged\nbuilder: cto-lead\nphases:\n  - build\n  - finance-signoff\n---\n\n# Q4 Launch\n\n[[build]] [[finance-signoff]] [[cto-lead]] [[eng-builder]] [[fin-approver]]\n`);
  fs.writeFileSync(path.join(pbDir, 'team.md'), `---\nplaybook: q4-launch\n---\n\n# Team\n\n## cto-lead\n- kind: builder\n- persona: cto\n- does: owns playbook\n\n## eng-builder\n- kind: builder\n- persona: developer\n- does: writes final spec\n\n## fin-approver\n- kind: builder\n- persona: finance-head\n- does: budget signoff\n`);
  fs.writeFileSync(path.join(pbDir, 'phases/build.md'), `---\nphase: build\naccountable: cto-lead\noutput: eng/q4-release-spec.md\ndone-when: Spec committed and tagged\n---\n\n# Build\n\n## release-spec\n- builder: [[eng-builder]]\n- does: Finalize eng/q4-release-spec.md\n- done when: Spec tagged in KB\n`);
  fs.writeFileSync(path.join(pbDir, 'phases/finance-signoff.md'), `---\nphase: finance-signoff\naccountable: fin-approver\noutput: finance/q4-launch-budget.md\ndone-when: Budget tagged\n---\n\n# Finance Sign-Off\n\n## budget-check\n- builder: [[fin-approver]]\n- does: Finalize budget\n- done when: Budget tagged\n`);
  must(['read', '--line', 'main', '--reason', 'add q4-launch playbook'], 'cto', desk);
  must(['playbook', 'publish', 'q4-launch', '--reason', 'publish q4 launch'], 'cto');
  must(['teamplace', 'fill', 'q4-launch', 'cto-lead', pCto, '--reason', 'fill CTO'], 'cto');
  must(['teamplace', 'fill', 'q4-launch', 'eng-builder', pEngIc, '--reason', 'fill Eng IC'], 'cto');
  must(['teamplace', 'fill', 'q4-launch', 'fin-approver', pFinHead, '--reason', 'fill Finance Head'], 'cto');
  const launchItem = must(['item', 'add', 'Q4 Launch\nDeliver release spec.'], 'cto').id;
  const runId = must(['run', 'open', 'q4-launch', launchItem, '--reason', 'open run'], 'cto').run;
  must(['piece', 'give', runId, 'build/release-spec'], 'cto');
  const dup = call(['piece', 'give', runId, 'build/release-spec'], 'cto');
  assert.equal(dup.json.error?.code, 'EXISTS');

  // 4. AI Actor MCP Session + actors.own_tools default-deny & allowlist
  must(['key', 'add', '--public', kAiEng.public, '--name', 'ai-eng', '--kind', 'actor', '--person', pEngIc], 'ceo');
  must(['actor', 'define', 'spec-assistant', '--reason', 'AI drafting assistant'], 'ceo');
  must(['actor', 'add', kAiEng.key, '--as', 'spec-assistant', '--reason', 'pair with Eng IC'], 'eng-ic');
  must(['grant', 'give', kAiEng.key, '--minutes', '60'], 'eng-ic');
  const mcpServer = spawn(process.execPath, ['--disallow-code-generation-from-strings', BIN, 'tools', 'serve', '--inside', '--store', store, '--keys', keys, '--actor', 'ai-eng'], { env, stdio: ['pipe', 'pipe', 'pipe'] });
  try {
    await new Promise((resolve, reject) => {
      let buf = '';
      const t = setTimeout(() => reject(new Error('MCP init timeout')), 15000);
      mcpServer.stdout.on('data', (c) => {
        buf += c.toString();
        const nl = buf.indexOf('\n');
        if (nl >= 0) { clearTimeout(t); resolve(JSON.parse(buf.slice(0, nl))); }
      });
      mcpServer.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'e2e', version: '0' } } }) + '\n');
    });
    const denyOwn = call(['session', 'event', 'pre-tool', '--own', 'spec-lint', '--mark', 'reads'], 'ai-eng');
    assert.equal(denyOwn.json.error?.code, 'NOT_ALLOWED');
    assert.match(denyOwn.json.error?.message || '', /own-not-allowed/);
    const ownFile = path.join(tmp, 'own-tools.json');
    fs.writeFileSync(ownFile, JSON.stringify({ 'actors.own_tools': ['spec-lint'] }));
    must(['rules', 'set', '--file', ownFile], 'ceo');
    must(['session', 'event', 'pre-tool', '--own', 'spec-lint', '--mark', 'reads'], 'ai-eng');
  } finally {
    mcpServer.kill('SIGKILL');
  }

  // 5. IC Final File Creation -> Guarded Main Votes -> Tag -> KB -> Artifact -> Judge
  fs.writeFileSync(path.join(desk, 'eng/q4-release-spec.md'), '# Q4 Release Spec\n\nBuilds on [[architecture]]. Marker: PHOENIX_Q4_SPEC_FINAL.\n');
  const icRead = must(['read', '--line', 'main', '--reason', 'IC Eng commits final spec'], 'eng-ic', desk);
  assert.equal(icRead.state, 'held');
  const propId = icRead.changes[0].proposal;
  must(['vote', propId, 'yes', '--note', 'CTO approves'], 'cto');
  must(['vote', propId, 'yes', '--note', 'CEO approves'], 'ceo');

  const tagRes = must(['tag', 'add', 'eng/q4-release-spec.md', 'area/launch', 'release/q4', '--about', 'Final Q4 launch release specification', '--line', 'main', '--reason', 'tag final spec'], 'eng-ic', desk);
  if (tagRes.state === 'held' && tagRes.changes?.[0]?.proposal) {
    const tp = tagRes.changes[0].proposal;
    must(['vote', tp, 'yes', '--note', 'CTO approves tag'], 'cto');
    must(['vote', tp, 'yes', '--note', 'CEO approves tag'], 'ceo');
  }
  assert.equal(call(['graph', 'build'], 'eng-ic').json.error?.code, 'NOT_ALLOWED');
  must(['graph', 'build'], 'ceo');

  assert.equal(JSON.stringify(must(['tag', 'find', 'area/launch', '--line', 'main'], 'cto')).includes('eng/q4-release-spec.md'), true);
  assert.equal(JSON.stringify(must(['search', 'PHOENIX_Q4_SPEC_FINAL'], 'ceo')).includes('eng/q4-release-spec.md'), true);
  assert.equal(JSON.stringify(must(['brain', 'search', 'Q4 launch release specification'], 'cto')).includes('eng/q4-release-spec.md'), true);

  const engArt = must(['artifact', 'save', runId, 'build/release-spec', path.join(desk, 'eng/q4-release-spec.md'), '--in', 'playbooks', '--as', 'eng/q4-release-spec.md', '--reason', 'save spec artifact'], 'eng-ic');
  must(['piece', 'check', runId, 'build/release-spec', '--met', '--artifact', engArt.artifact || engArt.id], 'eng-ic');
  must(['judge', runId, 'build/release-spec', '--yes', '--reason', 'Verified in KB'], 'eng-ic');

  // 6. Cross-Department Org Boundary & Finance Isolated Checkout + KB
  assert.equal(call(['piece', 'give', runId, 'finance-signoff/budget-check'], 'cto').json.error?.code, 'NOT_ALLOWED');
  assert.equal(call(['piece', 'give', runId, 'finance-signoff/budget-check'], 'ceo').json.error?.code, 'NOT_ALLOWED');

  const finDesk = path.join(tmp, 'fin-desk');
  fs.mkdirSync(finDesk, { recursive: true });
  must(['checkout', '--at', 'main', '--folder', finDesk], 'fin-head');
  assert.equal(fs.existsSync(path.join(finDesk, 'hr/salaries-2026.csv')), false);
  assert.equal(fs.existsSync(path.join(finDesk, 'eng/q4-release-spec.md')), false);

  fs.mkdirSync(path.join(finDesk, 'finance'), { recursive: true });
  fs.writeFileSync(path.join(finDesk, 'finance/q4-launch-budget.md'), '# Q4 Budget\nApproved $420k. Marker: FIN_Q4_BUDGET_APPROVED.\n');
  const finRead = must(['read', '--line', 'main', '--reason', 'Finance IC commits budget'], 'fin-ic', finDesk);
  assert.equal(finRead.state, 'held');
  must(['vote', finRead.changes[0].proposal, 'yes', '--note', 'Finance Head approves'], 'fin-head');
  must(['vote', finRead.changes[0].proposal, 'yes', '--note', 'CEO approves'], 'ceo');
  must(['graph', 'build'], 'ceo');
  assert.equal(JSON.stringify(must(['search', 'FIN_Q4_BUDGET_APPROVED'], 'fin-ic')).includes('q4-launch-budget.md'), true);
  assert.equal(JSON.stringify(must(['search', 'FIN_Q4_BUDGET_APPROVED'], 'ceo')).includes('q4-launch-budget.md'), true);
  assert.equal(JSON.stringify(call(['search', 'FIN_Q4_BUDGET_APPROVED'], 'eng-ic')).includes('q4-launch-budget.md'), false);
  assert.equal(JSON.stringify(call(['search', 'FIN_Q4_BUDGET_APPROVED'], 'hr-ic')).includes('q4-launch-budget.md'), false);

  // 7. Mid-Run Offboarding (`builder off` on Eng IC -> immediate refusal on status & search)
  must(['builder', 'off', pEngIc, '--reason', 'Eng IC departed'], 'ceo');
  assert.equal(call(['status'], 'eng-ic', desk).json.error?.code, 'NOT_ALLOWED');
  assert.equal(call(['search', 'PHOENIX_Q4_SPEC_FINAL'], 'eng-ic').json.error?.code, 'NOT_ALLOWED');
});
