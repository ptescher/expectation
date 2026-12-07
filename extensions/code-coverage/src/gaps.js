// The gap report: what of the source never ran, held against a list of all of it.
//
// The captures only name the files the app loaded, so their totals can't see a module that never
// loaded. An inventory (a zero-hit baseline of the same revision and instrumentation, as `nyc` or
// `c8 --all` writes one) is the denominator instead: every file in it counts, whether or not a
// capture has it.
//
// What the report claims is limited the same way the manual's section is:
//   - It is observed execution. It changes no result and no verdict.
//   - Something is `uncovered` only where the evidence is complete: every step of every test that
//     ran was captured and readable, every run was against the inventory's revision, and the
//     captures of a file name nothing its inventory lacks. Anywhere else what didn't run is
//     `unobserved`: not seen, which is not the same as not run.
//   - Paths are relative to the source root. Source text and the raw captures never appear.

import { keyOf } from './formats.js';

export const FORMAT = 'expectation-code-coverage-gaps';
export const VERSION = 1;

const KINDS = [
  ['L', 'lines'],
  ['B', 'branches'],
  ['F', 'functions'],
];

/** Is this path absolute, on any system a capture came from? */
const isAbsolute = (p) => p.startsWith('/') || /^[A-Za-z]:\//.test(p);

/**
 * A path as the report names it: relative to `root`, with forward slashes. `null` for an
 * absolute path outside the root, which the report doesn't name.
 */
export function relativePath(path, root) {
  let p = path.replace(/\\/g, '/');
  const r = root.replace(/\\/g, '/').replace(/\/+$/, '') + '/';
  if (isAbsolute(p)) {
    const fold = /^[A-Za-z]:\//.test(p); // Windows paths don't care about case
    const [a, b] = fold ? [p.toLowerCase(), r.toLowerCase()] : [p, r];
    if (!a.startsWith(b)) return null;
    p = p.slice(r.length);
  }
  p = p.replace(/^(\.\/)+/, '');
  return p === '' || p.split('/').includes('..') ? null : p;
}

/**
 * A snapshot with its files named relative to `root`. Items outside the root are dropped and
 * counted by file (`outside`).
 */
export function relocate(snapshot, root) {
  const counts = new Map();
  const items = new Map();
  const outside = new Set();
  for (const [k, n] of snapshot.counts) {
    const item = snapshot.items?.get(k);
    if (!item) continue;
    const file = relativePath(item.file, root);
    if (file === null) {
      outside.add(item.file);
      continue;
    }
    const moved = { ...item, file };
    const key = keyOf(moved);
    counts.set(key, Math.max(counts.get(key) ?? 0, n));
    items.set(key, moved);
  }
  return { counts, items, outside };
}

const byNumber = (a, b) => {
  const [x, y] = [Number(a), Number(b)];
  return Number.isFinite(x) && Number.isFinite(y) ? x - y : String(a).localeCompare(String(b));
};

/** How an item is named in the report: never by its key, which a consumer would have to parse. */
const describe = (item) => {
  if (item.kind === 'L') return item.line;
  if (item.kind === 'B') return { line: item.line, block: item.block, arm: item.arm };
  return { name: item.name, ...(item.id !== undefined ? { id: item.id } : {}), ...(item.line !== undefined ? { line: item.line } : {}) };
};

const order = (kind) => (a, b) => {
  if (kind === 'L') return a.line - b.line;
  if (kind === 'B') return a.line - b.line || byNumber(a.block, b.block) || byNumber(a.arm, b.arm);
  return (a.line ?? Infinity) - (b.line ?? Infinity) || byNumber(a.id ?? '', b.id ?? '') || a.name.localeCompare(b.name);
};

/**
 * The gap report, as an object ready for JSON.
 *
 * @param {object} input
 * @param {{ counts: Map<string, number>, items: Map<string, object> }} input.inventory
 *   every line, branch arm and function in scope, relocated; its counts are ignored
 * @param {{ plan: object, rows: object[], snapshots: Map<number, object> }[]} input.tests
 *   each test that ran: its rows (from `rowsFor`) and its snapshots, relocated
 * @param {object} input.source  name, runner, platform, revision, scope, counters
 * @param {{ id: string, started: number, provenance: Record<string, string> }[]} input.runs
 * @param {number} [input.outsideRoot] how many captured files were outside the source root
 */
export function gapReport({ inventory, tests, source, runs, outsideRoot = 0 }) {
  // What was seen: the largest count of each item in any capture. Counters only grow within a
  // run of the program and a restart starts again, so "ever above zero" needs no subtraction.
  const seen = new Map();
  const seenItems = new Map();
  for (const t of tests) {
    for (const s of t.snapshots.values()) {
      if ('error' in s) continue;
      for (const [k, n] of s.counts) {
        seen.set(k, Math.max(seen.get(k) ?? 0, n));
        if (!seenItems.has(k)) seenItems.set(k, s.items.get(k));
      }
    }
  }

  // Why the evidence might not be complete.
  const missing = [];
  for (const t of tests) {
    for (const r of t.rows) {
      if (r.state === 'captured') continue;
      missing.push({ run: t.plan.run, test: t.plan.slug, step: r.step, state: r.state, note: r.note ?? '' });
    }
  }
  const problems = [];
  if (!tests.length) problems.push('no test ran, so nothing was observed');
  for (const run of runs) {
    const was = run.provenance['app-revision'];
    if (source.revision && was && was !== source.revision) {
      problems.push(`run ${run.id} was against revision ${was}, not ${source.revision}`);
    }
  }

  // The inventory's files, and the captured items of each that it doesn't list.
  const files = new Map();
  const fileOf = (path) => {
    if (!files.has(path)) files.set(path, { path, items: [], loaded: false, foreign: 0 });
    return files.get(path);
  };
  for (const [k, item] of inventory.items) fileOf(item.file).items.push([k, item]);
  const outsideInventory = new Set();
  let outsideItems = 0;
  for (const [k, item] of seenItems) {
    const f = files.get(item.file);
    if (!f) {
      outsideInventory.add(item.file);
      outsideItems += 1;
      continue;
    }
    f.loaded = true;
    if (!inventory.items.has(k)) f.foreign += 1;
  }

  const everywhere = missing.length === 0 && problems.length === 0;
  const totals = Object.fromEntries(KINDS.map(([, name]) => [name, { hit: 0, found: 0 }]));
  const report = [];
  const counted = { found: files.size, loaded: 0, complete: 0 };
  for (const f of [...files.values()].sort((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0))) {
    // A file whose captures name things its inventory doesn't is another version of it.
    const evidence = f.foreign ? 'incompatible' : everywhere ? 'complete' : 'partial';
    const out = { path: f.path, loaded: f.loaded, evidence };
    if (f.foreign) out.unknownItems = f.foreign;
    let missed = 0;
    for (const [kind, name] of KINDS) {
      const mine = f.items.filter(([, item]) => item.kind === kind);
      const notHit = mine.filter(([k]) => !((seen.get(k) ?? 0) > 0)).map(([, item]) => describe(item));
      notHit.sort(kind === 'L' ? (a, b) => a - b : order(kind));
      const hit = mine.length - notHit.length;
      totals[name].hit += hit;
      totals[name].found += mine.length;
      missed += notHit.length;
      out[name] = { hit, found: mine.length, [evidence === 'complete' ? 'uncovered' : 'unobserved']: notHit };
    }
    out.status =
      missed === 0 ? 'covered' : evidence !== 'complete' ? 'undetermined' : f.loaded ? 'gaps' : 'not-loaded';
    if (f.loaded) counted.loaded += 1;
    if (evidence === 'complete') counted.complete += 1;
    report.push(out);
  }

  return {
    format: FORMAT,
    version: VERSION,
    source: {
      name: source.name ?? null,
      runner: source.runner,
      platform: source.platform ?? null,
      revision: source.revision ?? null,
      scope: source.scope ?? null,
      counters: source.counters,
    },
    runs: runs.map((r) => ({
      id: r.id,
      started: r.started ?? null,
      appRevision: r.provenance['app-revision'] ?? null,
      dataMode: r.provenance['data-mode'] ?? null,
      fixture: r.provenance.fixture ?? null,
    })),
    evidence: {
      complete: everywhere && counted.complete === counted.found,
      tests: tests.length,
      missing,
      problems,
      outsideInventory: { files: outsideInventory.size, items: outsideItems },
      outsideRoot,
    },
    totals: { files: counted, ...totals },
    files: report,
  };
}
