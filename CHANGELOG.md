# Changelog

What changed for people who use Expectation, one release at a time (see
[Pinning a version](https://expectation.sim001.net/guide/cli.html#pinning-a-version)).
Pushing a tag `v<version>` builds the `expectation` and `expectation-run` binaries for Linux
and macOS and attaches them to a GitHub release
([`release.yml`](.github/workflows/release.yml)).

## Unreleased

### Fixed

- An expectation whose shortest route doesn't make a clean test (a step on it leaves open what
  applies) gets a generated test that arranges its Given directly, as one with no route does. It
  was left without a test, and nothing said so.

## 0.1.0 (2026-12-07)

The first release.

### Added

- `Allow: <codes>` under a Suite, Section, Feature, Expectation or Story lets warnings a team has
  decided to live with go there; an `Allow:` that lets nothing go is an `unneeded-allow`
  warning.
- `expectation check --allow <codes>`, `--strict` (warnings fail it too) and
  `--format json|github`. A problem that comes up on several platforms is reported once, with a
  note when it is on only some.
- `Tags:` under a Suite, Section, Feature, Expectation or Story, and choosing tests to run:
  `expectation-run --section/--tag/--skip-tag/--grep`, `expectation plan --list` with the same,
  and `Acceptance::select`. A partial run keeps the results the runner saved for the other
  tests.
- `Examples:` at the end of an Expectation or Story: one copy for each row of the table, with
  each `<column>` filled in.
- `Owner:` under a Suite, Section, Feature, Expectation or Story says who looks after it.
  `expectation check --owner`, `expectation-run --owner` and `expectation plan --owner` keep to
  what an owner owns; `check --format json` and `expectation status` say who owns each thing.
- `Id:` under a Feature, Expectation or Story: a name that stays when its title or section
  changes. Tests are known by it, so their saved results, pages and screenshots survive a
  rename or a move. `expectation status` gives each its `id`, `--grep` matches it, and the
  Linear sync keys a feature's issue on it.
- The manual shows an expectation's `Examples:` as one table, a row for each example, and
  `big-feature` counts the table as one behaviour.
- Above 300 expectations the state map is split like the map: `site/states.html` lists a page
  for each section's setup. The Markdown report then links to the site's maps instead of
  drawing them (a 2,500-expectation suite's report was 39 MB of Mermaid).
- `Platform group: mobile = iOS | android` names several platforms, for `On:` and `Say[mobile]:`
  and the other platform tags.
- States can have up to 256 values.
- `search-limit`: a top-level section whose search stopped before reaching some of its
  expectations says so, instead of `unreachable` quietly being skipped for the whole suite.

- Checkpoints: a driver that can save the system (`Driver::checkpoint` and `restore`;
  `Bindings::checkpointed()` for a world that is `Clone`, or `on_checkpoint` for anything else)
  has a start that several tests share arranged once and put back for the others. Such a
  test's result says `began restored`. See
  [Drivers](https://expectation.sim001.net/guide/drivers.html#saved-starts).
- `expectation init [dir]` writes a starter suite that checks clean.
- `expectation status <dir> <out-dir>` prints, as JSON, where every feature and story stands:
  approval, pending or built, and what the saved results said. `integrations/linear` keeps a
  Linear board in step with it. See
  [A Linear board](https://expectation.sim001.net/guide/linear.html).
- `expectation --help` and `--version`; `expectation-run --version`. Help that was asked for
  goes to stdout and exits 0.
- A `#` after `Approval:`, `Status:` or `Docs:` is named as the cause of the error: the
  language has no trailing comments. A `#` after a declaration, a step or an instruction gets a
  `trailing-comment` warning.
- A state's value can start with `not` ("the job is not started | running"), and
  `the job is not started` names it. Declaring both `started` and `not started` is an error.
- A state's subject can hold a verb of its own: `State: the page that has focus is home |
  settings`.
- [`examples/cart-node`](examples/cart-node): a whole run without Rust, with a JavaScript
  driver and `expectation-run`.
- READMEs for the [JavaScript](clients/js) and [Swift](clients/swift) clients.
- [`editors/vscode`](editors/vscode): syntax highlighting for `.expect` files.
- Guide chapters: Getting started without Rust, Spec first, Modelling an app with data, In CI.
- The agent skills cover building a feature from its specification and writing a driver.

### Changed

- Each top-level section's flow search has limits of its own, and two top-level sections that
  start in the same state are both searched from it. `unreachable` was skipped for the whole
  suite once any search ran out, which a counter alone makes happen.
- A `State:` line that is an error is one error, not one more for every step that uses it.
- `expectation check` prints its diagnostics once for all platforms, then a summary for each.
- A one-letter unit has no plural: with a unit of `ms`, `5 m` is an error instead of 5 ms.
- In a story with `Scenario:`s, everything before the first is its introduction, even a
  sentence that starts with "When".
- A number's `Shows:` reads a comparison in any form a step accepts (`over 50 %:`), and finds
  it whichever form the docs use.
- The guide's language chapter lists every keyword, the comparison words and the rules for
  values, subjects, units and descriptions.
- The guide's diagnostics chapter lists every code the tools emit.
