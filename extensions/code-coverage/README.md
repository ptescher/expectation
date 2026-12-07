# expectation-code-coverage

An [Expectation](https://github.com/ptescher/expectation) extension. It associates the code
coverage an instrumented app handed over (LCOV, or Istanbul's `coverage-final.json`, as step
attachments) with the run, test and step that produced it, and writes the file `expectation docs`
turns into a "Code coverage" section on each test's page.

It reports observed execution. It doesn't pass or fail a test, and a covered line is not an
assertion.

## Use

```bash
expectation-run expectations --docs docs --attachments captures
npx expectation-code-coverage --results docs/results/app.tsv --attachments captures \
  --revision "$(git rev-parse HEAD)" --scope "src/**, without tests" \
  --report-url "https://coverage.example.com/{run}/{slug}/"
expectation docs expectations docs
```

The app hands over a snapshot after the test starts and after each step (`onAttachments` in
the JavaScript client). Every attachment that looks like coverage (`*.lcov`, `*.info`,
`coverage-final.json`, or an LCOV or Istanbul media type) counts; several at one step are added up.
The file is `docs/results/<runner>[@platform].code.tsv` (`--id` changes its name).

## What it will and won't say

- Counters are taken to be cumulative, from when the app started. A step's part is what ran in
  its snapshot and not the one before. Use `--counters per-step` if the app empties its counters
  when it hands them over.
- A counter that goes down means a restart: that step gets no attribution, and later steps are
  compared with the restarted program.
- A step with no capture is `missing`, and an unreadable one is `incomplete`. Neither is
  reported as zero coverage. The next difference after a gap is labelled with the step it is since.
- Background activity can't be told from the step's own, so numbers are "new since", not "caused
  by".
- Raw files stay in the attachments directory. Nothing in the coverage file holds file paths or
  source.

## Gaps, for automation

The manual's totals only count the files the captures name, so a module that never loaded can't
show up in them. To find what never ran, give the extension a list of all the source: a zero-hit
baseline of the same revision and instrumentation (`c8 --all`, or nyc with `all: true`, writes
one) as `--inventory`, and ask for `--gaps`:

```bash
npx expectation-code-coverage --results docs/results/app.tsv --attachments captures \
  --revision "$(git rev-parse HEAD)" --scope "src/**, without tests" \
  --inventory coverage/baseline.lcov --source-root "$PWD" --gaps gaps.json
```

`gaps.json` has, for each file in the inventory, the lines, branch arms (`line`, `block`, `arm`)
and functions (`name`, and `id` and `line` where the format has them) that never ran, with hit
and found counts. Every file in the inventory counts, whether or not a capture has it, and
`totals` add them all up.

```json
{
  "format": "expectation-code-coverage-gaps", "version": 1,
  "source": { "name": "app", "runner": "app", "platform": null, "revision": "abc123", "scope": "src/**", "counters": "cumulative" },
  "runs": [{ "id": "…", "started": 1764000000000, "appRevision": "abc123", "dataMode": null, "fixture": null }],
  "evidence": { "complete": true, "tests": 12, "missing": [], "problems": [], "outsideInventory": { "files": 0, "items": 0 }, "outsideRoot": 0 },
  "totals": { "files": { "found": 2, "loaded": 1, "complete": 2 }, "lines": { "hit": 2, "found": 5 }, "branches": { "hit": 1, "found": 2 }, "functions": { "hit": 1, "found": 2 } },
  "files": [
    { "path": "src/a.js", "loaded": true, "evidence": "complete", "status": "gaps",
      "lines": { "hit": 2, "found": 3, "uncovered": [3] },
      "branches": { "hit": 1, "found": 2, "uncovered": [{ "line": 2, "block": "0", "arm": "1" }] },
      "functions": { "hit": 1, "found": 1, "uncovered": [] } },
    { "path": "src/b.js", "loaded": false, "evidence": "complete", "status": "not-loaded", "…": "…" }
  ]
}
```

What it claims is limited the same way:

- **Uncovered only on complete evidence.** A file's lists are called `uncovered` only when every
  step of every test that ran was captured and readable, every run was against `--revision`
  (as `expectation-run --app-revision` recorded it), and the file's captures name nothing its
  inventory lacks. Otherwise they are called `unobserved`, the file's status is `undetermined`,
  and `evidence` says why: the captures that were `missing` or unusable, by run, test and step,
  and any `problems`. A file whose captures don't match its inventory is `incompatible`: it is
  another version of the file.
- **Statuses:** `covered` (everything ran), `gaps` (some didn't), `not-loaded` (no capture has
  the file, on complete evidence) and `undetermined`.
- **Comparable reports** have the same `source.revision`, `source.scope` and `source.platform`.
- **Paths are relative** to `--source-root` (the current directory by default). A captured file
  outside it is only counted (`outsideRoot`), and an inventory file outside it is an error.
  Captured files that are not in the inventory are counted in `outsideInventory`. No source text
  and nothing from the raw captures is in the report.
- **It is observational.** It changes no result and no verdict, and the command doesn't fail on a
  gap: a threshold, or a rule that only passing tests count, is the consumer's to impose.

`npm test` runs the unit tests and an end-to-end test (build `expectation` and
`expectation-run` first).
