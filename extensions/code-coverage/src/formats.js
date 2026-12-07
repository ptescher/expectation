// Reading coverage data: LCOV (`.info`, `.lcov`) and Istanbul's JSON (`coverage-final.json`).
// Both become a Map from the key of one thing in the source (a line, a branch, a function) to
// how many times it ran, so two snapshots can be compared.

/**
 * @typedef {{ kind: 'L' | 'B' | 'F', file: string, line?: number, block?: string, arm?: string,
 *             name?: string }} Item
 *   What a key stands for, so a report can name it without taking the key apart.
 * @typedef {{ counts: Map<string, number>, items: Map<string, Item> }} Snapshot
 *   keys: `L|file|line`, `B|file|line|block|branch`, `F|file|name` (Istanbul: `F|file|id:name`)
 */

const add = (m, key, n) => m.set(key, (m.get(key) ?? 0) + n);

/** The key of an item: what two snapshots of the same source agree on. */
export function keyOf(item) {
  if (item.kind === 'L') return `L|${item.file}|${item.line}`;
  if (item.kind === 'B') return `B|${item.file}|${item.line}|${item.block}|${item.arm}`;
  return `F|${item.file}|${item.id !== undefined ? `${item.id}:` : ''}${item.name}`;
}

/** Count `n` for `item`, remembering what it is. */
const count = (s, item, n) => {
  const k = keyOf(item);
  add(s.counts, k, n);
  const known = s.items.get(k);
  // A function's line can come from its FN line, after its FNDA.
  if (!known || (known.line === undefined && item.line !== undefined)) s.items.set(k, item);
};

/**
 * A problem with a capture, in words that are safe to print in the manual. The manual shows
 * these, so they never quote the file: a parser's own message can repeat its first characters.
 */
export class CoverageError extends Error {}

/** An LCOV tracefile's text. Throws if it holds nothing of the kind. */
export function parseLcov(text) {
  const s = { counts: new Map(), items: new Map() };
  let file = null;
  for (const raw of text.split(/\r?\n/)) {
    const l = raw.trim();
    if (l.startsWith('SF:')) file = l.slice(3);
    else if (l === 'end_of_record') file = null;
    else if (file === null) continue;
    else if (l.startsWith('DA:')) {
      const [line, hits] = l.slice(3).split(',');
      if (/^\d+$/.test(line) && /^\d+$/.test(hits)) count(s, { kind: 'L', file, line: Number(line) }, Number(hits));
    } else if (l.startsWith('BRDA:')) {
      const [line, block, branch, taken] = l.slice(5).split(',');
      if (line !== undefined && taken !== undefined) {
        const item = { kind: 'B', file, line: Number(line) || 0, block, arm: branch };
        count(s, item, /^\d+$/.test(taken) ? Number(taken) : 0);
      }
    } else if (l.startsWith('FN:')) {
      const [line, ...rest] = l.slice(3).split(',');
      const name = rest.join(',');
      if (name) count(s, { kind: 'F', file, name, ...(/^\d+$/.test(line) ? { line: Number(line) } : {}) }, 0);
    } else if (l.startsWith('FNDA:')) {
      const [hits, ...name] = l.slice(5).split(',');
      if (/^\d+$/.test(hits) && name.length) count(s, { kind: 'F', file, name: name.join(',') }, Number(hits));
    }
  }
  if (!s.counts.size) throw new CoverageError('not LCOV data, or nothing was instrumented');
  return s;
}

/** Istanbul's coverage map (`coverage-final.json`) as parsed JSON. */
export function parseIstanbul(json) {
  const s = { counts: new Map(), items: new Map() };
  if (!json || typeof json !== 'object' || Array.isArray(json)) throw new CoverageError('not an Istanbul coverage map');
  for (const [key, f] of Object.entries(json)) {
    if (!f || typeof f !== 'object' || !f.statementMap) continue;
    const file = f.path ?? key;
    // A line ran as often as its most-run statement that starts there, as Istanbul reports it.
    const lines = new Map();
    for (const [id, loc] of Object.entries(f.statementMap)) {
      const line = loc?.start?.line;
      if (!Number.isInteger(line)) continue;
      lines.set(line, Math.max(lines.get(line) ?? 0, Number(f.s?.[id] ?? 0)));
    }
    for (const [line, n] of lines) count(s, { kind: 'L', file, line }, n);
    for (const [id, taken] of Object.entries(f.b ?? {})) {
      const line = f.branchMap?.[id]?.line ?? f.branchMap?.[id]?.loc?.start?.line ?? 0;
      (Array.isArray(taken) ? taken : []).forEach((n, i) =>
        count(s, { kind: 'B', file, line, block: id, arm: String(i) }, Number(n) || 0),
      );
    }
    for (const [id, n] of Object.entries(f.f ?? {})) {
      // By id: two functions can share a name.
      const fn = f.fnMap?.[id];
      const line = fn?.decl?.start?.line ?? fn?.loc?.start?.line ?? fn?.line;
      const item = { kind: 'F', file, id, name: fn?.name ?? '', ...(Number.isInteger(line) ? { line } : {}) };
      count(s, item, Number(n) || 0);
    }
  }
  if (!s.counts.size) throw new CoverageError('no statements in the Istanbul coverage map');
  return s;
}

/**
 * Is this attachment coverage data, going by its name and media type? `sure` is whether the name
 * or type says so for certain: `.info` and `coverage.json` are also what other tools write, so
 * a file like that which isn't coverage is just something else, not a broken capture.
 * @returns {{ kind: 'lcov' | 'istanbul', sure: boolean } | null}
 */
export function coverageKind(path, mediaType = '') {
  const name = path.toLowerCase();
  if (name.endsWith('.lcov') || /lcov/.test(mediaType)) return { kind: 'lcov', sure: true };
  if (name.endsWith('.info')) return { kind: 'lcov', sure: false };
  if (/istanbul/.test(mediaType) || name.endsWith('.istanbul.json')) return { kind: 'istanbul', sure: true };
  if (/(^|[/-])coverage(-final)?\.json$/.test(name)) return { kind: 'istanbul', sure: false };
  return null;
}

/**
 * A file that lists the source (a zero-hit baseline, as `nyc` or `c8 --all` writes one), whichever
 * format it is in: by its name if that says, else JSON is Istanbul and anything else LCOV.
 */
export function parseInventory(name, text) {
  const k = coverageKind(name);
  if (k) return parseCoverage(k.kind, text);
  return parseCoverage(/^\s*\{/.test(text) ? 'istanbul' : 'lcov', text);
}

/** The snapshot in `text`, whichever format `kind` says it is. */
export function parseCoverage(kind, text) {
  if (kind === 'lcov') return parseLcov(text);
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    throw new CoverageError('not valid JSON');
  }
  return parseIstanbul(json);
}

/**
 * Join two files captured at the same step. Counts are cumulative, so the same thing in two files
 * is one thing seen twice (a duplicate), not two: the larger count stands.
 */
export function merge(a, b) {
  const counts = new Map(a.counts);
  for (const [k, n] of b.counts) counts.set(k, Math.max(counts.get(k) ?? 0, n));
  const items = new Map(a.items ?? []);
  for (const [k, item] of b.items ?? []) if (!items.has(k) || items.get(k).line === undefined) items.set(k, item);
  return { counts, items };
}

/** Hit and found for lines, branches and functions. */
export function totals(snapshot) {
  const t = { L: { hit: 0, found: 0 }, B: { hit: 0, found: 0 }, F: { hit: 0, found: 0 } };
  for (const [k, n] of snapshot.counts) {
    const c = t[k[0]];
    c.found += 1;
    if (n > 0) c.hit += 1;
  }
  return t;
}
