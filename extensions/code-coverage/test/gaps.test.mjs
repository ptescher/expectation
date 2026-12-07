import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { main, parseArgs } from '../src/cli.js';
import { parseIstanbul, parseLcov } from '../src/formats.js';
import { relativePath } from '../src/gaps.js';

const quiet = () => {};

// A source of two files: a.js has three lines, a two-arm branch on line 2 and a function; b.js
// has two lines and a function. The baseline lists all of it, none of it run.
const SRC = '/work/app';
const record = (file, lines, arms, fn) =>
  `SF:${file}\n` +
  `FN:1,${fn[0]}\nFNDA:${fn[1]},${fn[0]}\n` +
  lines.map((n, i) => `DA:${i + 1},${n}`).join('\n') +
  '\n' +
  arms.map((n, i) => `BRDA:2,0,${i},${n}`).join('\n') +
  (arms.length ? '\n' : '') +
  'end_of_record\n';
const BASELINE = record(`${SRC}/src/a.js`, [0, 0, 0], [0, 0], ['start', 0]) + record(`${SRC}/src/b.js`, [0, 0], [], ['later', 0]);
// The app loads only a.js, and takes one arm of its branch.
const CAPTURE = record(`${SRC}/src/a.js`, [1, 1, 0], [1, 0], ['start', 1]);

/** A results file and an attachments directory, as a run with these captures would leave them. */
function run({ steps = 1, captured = [0, 1], revision = 'abc123', capture = CAPTURE } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'expectation-gaps-'));
  const keep = path.join(dir, 'captures');
  let results = `expectation-results 1\nrun\tr1\t1000\nprovenance\tapp-revision\t${revision}\nplan\tgo\tpassed\tfp\n`;
  for (let s = 0; s <= steps; s++) results += `step\t${s}\tpassed\t1\t-\t-\n`;
  for (const s of captured) {
    const rel = `r1/go/${String(s).padStart(2, '0')}/lcov.info`;
    fs.mkdirSync(path.join(keep, path.dirname(rel)), { recursive: true });
    fs.writeFileSync(path.join(keep, rel), capture);
    results += `attachment\t${s}\ttext/x-lcov\t${rel}\n`;
  }
  fs.mkdirSync(path.join(dir, 'docs/results'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'docs/results/app.tsv'), results);
  fs.writeFileSync(path.join(dir, 'baseline.lcov'), BASELINE);
  return dir;
}

function gapsOf(dir, extra = []) {
  const out = path.join(dir, 'gaps.json');
  main(
    ['--results', path.join(dir, 'docs/results/app.tsv'), '--attachments', path.join(dir, 'captures'), '--revision', 'abc123',
      '--scope', 'src/**', '--gaps', out, '--inventory', path.join(dir, 'baseline.lcov'), '--source-root', SRC, ...extra],
    quiet,
  );
  return JSON.parse(fs.readFileSync(out, 'utf8'));
}

test('the untaken arm is named, a file that never loaded is uncovered, and both count', () => {
  const g = gapsOf(run());
  assert.equal(g.format, 'expectation-code-coverage-gaps');
  assert.equal(g.version, 1);
  assert.equal(g.evidence.complete, true);
  const [a, b] = g.files;
  assert.equal(a.path, 'src/a.js');
  assert.equal(a.status, 'gaps');
  assert.deepEqual(a.branches, { hit: 1, found: 2, uncovered: [{ line: 2, block: '0', arm: '1' }] });
  assert.deepEqual(a.lines, { hit: 2, found: 3, uncovered: [3] });
  assert.deepEqual(a.functions, { hit: 1, found: 1, uncovered: [] });
  assert.equal(b.path, 'src/b.js');
  assert.equal(b.loaded, false);
  assert.equal(b.status, 'not-loaded');
  assert.deepEqual(b.lines.uncovered, [1, 2]);
  assert.deepEqual(b.functions.uncovered, [{ name: 'later', line: 1 }]);
  // Both files are in the denominator.
  assert.deepEqual(g.totals.files, { found: 2, loaded: 1, complete: 2 });
  assert.deepEqual(g.totals.lines, { hit: 2, found: 5 });
  assert.deepEqual(g.totals.branches, { hit: 1, found: 2 });
  assert.deepEqual(g.totals.functions, { hit: 1, found: 2 });
  // Provenance, so a consumer can tell which reports compare.
  assert.deepEqual(g.source, { name: 'app', runner: 'app', platform: null, revision: 'abc123', scope: 'src/**', counters: 'cumulative' });
  assert.deepEqual(g.runs, [{ id: 'r1', started: 1000, appRevision: 'abc123', dataMode: null, fixture: null }]);
});

test('a missing capture is reported as missing, and what did not run is unobserved, not uncovered', () => {
  const g = gapsOf(run({ steps: 2, captured: [0, 1] }));
  assert.equal(g.evidence.complete, false);
  assert.deepEqual(g.evidence.missing, [{ run: 'r1', test: 'go', step: 2, state: 'missing', note: 'no capture at this step' }]);
  const [a, b] = g.files;
  assert.equal(a.evidence, 'partial');
  assert.equal(a.status, 'undetermined');
  assert.equal(a.branches.uncovered, undefined);
  assert.deepEqual(a.branches.unobserved, [{ line: 2, block: '0', arm: '1' }]);
  // A file no capture has is not claimed as never loaded either.
  assert.equal(b.status, 'undetermined');
  assert.deepEqual(b.lines.unobserved, [1, 2]);
  // The totals still count everything in the inventory.
  assert.deepEqual(g.totals.lines, { hit: 2, found: 5 });
});

test('a run against another revision is not complete evidence', () => {
  const g = gapsOf(run({ revision: 'def456' }));
  assert.equal(g.evidence.complete, false);
  assert.deepEqual(g.evidence.problems, ['run r1 was against revision def456, not abc123']);
  assert.equal(g.files[0].status, 'undetermined');
});

test('a capture that names what the inventory lacks is another version of the file', () => {
  const g = gapsOf(run({ capture: CAPTURE.replace('DA:3,0', 'DA:3,0\nDA:9,1') + record('/elsewhere/x.js', [1], [], ['x', 1]) }));
  const [a] = g.files;
  assert.equal(a.evidence, 'incompatible');
  assert.equal(a.unknownItems, 1);
  assert.equal(a.status, 'undetermined');
  assert.equal(g.evidence.complete, false);
  // A file outside the source root is counted, never named.
  assert.equal(g.evidence.outsideRoot, 1);
  assert.ok(!JSON.stringify(g).includes('elsewhere'));
});

test('no source text and no raw capture is in the report', () => {
  const text = JSON.stringify(gapsOf(run()));
  assert.ok(!text.includes('/work/app'));
  assert.ok(!text.includes('DA:'));
  assert.ok(!text.includes('lcov.info'));
});

test('--gaps needs an inventory, and an inventory needs --gaps', () => {
  const base = ['--results', 'r.tsv', '--attachments', 'a'];
  assert.throws(() => parseArgs([...base, '--gaps', 'g.json']), /needs --inventory/);
  assert.throws(() => parseArgs([...base, '--inventory', 'b.lcov']), /are for --gaps/);
  assert.deepEqual(parseArgs([...base, '--gaps', 'g.json', '--inventory', 'a', '--inventory', 'b']).inventory, ['a', 'b']);
});

test('an inventory file outside the source root is a usage error', () => {
  const dir = run();
  assert.throws(() => gapsOf(dir, ['--source-root', '/somewhere/else']), /outside the source root/);
});

test('Istanbul: branch arms by branch id, functions by id with their line', () => {
  const s = parseIstanbul({
    '/w/src/c.js': {
      path: '/w/src/c.js',
      statementMap: { 0: { start: { line: 1 } } },
      s: { 0: 1 },
      branchMap: { 3: { line: 4 } },
      b: { 3: [0, 2] },
      fnMap: { 0: { name: 'go', decl: { start: { line: 1 } } } },
      f: { 0: 0 },
    },
  });
  const items = [...s.items.values()];
  assert.deepEqual(items.find((i) => i.kind === 'B' && i.arm === '0'), { kind: 'B', file: '/w/src/c.js', line: 4, block: '3', arm: '0' });
  assert.deepEqual(items.find((i) => i.kind === 'F'), { kind: 'F', file: '/w/src/c.js', id: '0', name: 'go', line: 1 });
  // The keys are the ones the step analysis has always used.
  assert.ok(s.counts.has('F|/w/src/c.js|0:go'));
  assert.ok(parseLcov('SF:a.js\nFN:3,f\nFNDA:1,f\nend_of_record\n').counts.has('F|a.js|f'));
});

test('paths are made relative to the root, and paths that leave it are not named', () => {
  assert.equal(relativePath('/w/app/src/a.js', '/w/app'), 'src/a.js');
  assert.equal(relativePath('/w/app/src/a.js', '/w/app/'), 'src/a.js');
  assert.equal(relativePath('./src/a.js', '/w/app'), 'src/a.js');
  assert.equal(relativePath('C:\\W\\App\\src\\a.js', 'c:/w/app'), 'src/a.js');
  assert.equal(relativePath('/w/other/a.js', '/w/app'), null);
  assert.equal(relativePath('/w/appendix/a.js', '/w/app'), null);
  assert.equal(relativePath('../a.js', '/w/app'), null);
});
