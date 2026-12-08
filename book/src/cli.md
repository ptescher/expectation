# The expectation command

`expectation` checks a suite, shows its graph and plans, and writes its docs, without running
anything. Running needs the system under test, so that happens through `expectation_harness`
in your own tests or program, which saves the results for the docs.

```bash
cargo install --git https://github.com/ptescher/expectation expectation_cli
```

Or, from a checkout: `cargo run -p expectation_cli -- <command>`.

`expectation --help` prints the commands and `expectation --version` the version.

## Pinning a version

A suite, the command, the runner and the client in your app should all come from one release of
Expectation. `cargo install --git` without a tag takes whatever `main` is that day, so pin one:

```bash
cargo install --git https://github.com/ptescher/expectation --tag v0.1.0 expectation_cli
cargo install --git https://github.com/ptescher/expectation --tag v0.1.0 expectation_remote
```

Write it down where the project keeps its setup (a script, the README, the CI workflow). A Rust
project pins the crates the same way (`tag = "v0.1.0"` beside `git = …`), and its `Cargo.lock`
keeps them there. The releases are listed in the
[changelog](https://github.com/ptescher/expectation/blob/main/CHANGELOG.md), and
[each one on GitHub](https://github.com/ptescher/expectation/releases) has `expectation` and
`expectation-run` built for Linux and macOS, for a project without a Rust toolchain.

To use something on `main` that isn't in a release yet, pin its commit with `--rev <commit>`
instead. This prints the commit `main` is at now:

```bash
git ls-remote https://github.com/ptescher/expectation HEAD
```

## init

```bash
expectation init              # writes expectations/turnstile.expect
expectation init <dir>
```

Writes a starter suite: a coin-operated turnstile with three expectations and a story,
commented line by line, that checks with no errors or warnings. Edit it into your own. It
never writes over a suite: a directory that already has `.expect` files, at any depth, is an
error (exit 2).

## check

```bash
expectation check <dir>
expectation check <dir> --allow untested,short-story --strict
expectation check <dir> --format json      # or github
```

Loads the suite, checks the vocabulary, conflicts, overrides and stories, and prints every
diagnostic with where it is and what to do. A suite with platforms is checked as each platform
reads it, and a problem that comes up on several is printed once; one that comes up on only
some has a note saying which (`on iOS only`). Ends with a one-line summary for each platform:

```text
Kettle: 11 expectations in 3 features, 3 stories (3 tests); 2 exceptions; flow DAG 12 edges, 3 levels deep
```

Exits 1 if there are errors, so it can run in CI.

- `--allow <codes>` lets warnings with these codes go, everywhere, for this run. The suite's own
  `Allow:` lines do the same where they apply (see
  [Warnings a team lives with](language.md#warnings-a-team-lives-with)).
- `--strict` exits 1 on warnings too, once those are let go.
- `--format json` prints one JSON object on stdout: `errors`, `warnings`, `elsewhere`, `complete` (false if a
  platform's reading had errors, so later checks didn't run), `platforms`, `diagnostics` (each
  with `severity`, `code`, `message`, `file`, `line`, `labels`, `notes` and `help`) and
  `suites`, a summary of each platform's reading.
- `--format github` prints each diagnostic as a GitHub Actions annotation, so it shows on the
  pull request's lines. The summaries go to stderr.
- `--owner <owner>`, which you can give more than once, reports only what those owners own
  (see [Who owns what](language.md#who-owns-what)) and counts the rest (`elsewhere` in JSON).
  The exit status is about what it reports. Each diagnostic in JSON has the `owner` of where it
  is, when the suite says.

## graph

```bash
expectation graph <dir>          # Mermaid
expectation graph <dir> --dot    # Graphviz DOT
```

Prints the flow DAG: each feature as a group, each expectation as a node (invariants as
hexagons), arrows from the start and between expectations, dotted arrows for overrides, and
red ones for conflicts nobody has settled.

## states

```bash
expectation states <dir>                               # Mermaid state diagram
expectation states <dir> --dot                         # Graphviz DOT
expectation states <dir> --by "the screen,the dialog"  # tell states apart by these
```

Prints the state map: every state the app can get into from each section's setup, and every
action that moves it from one to another (`[*]` marks the starts). Where `graph` is about
expectations, this is about the app: its screens and modes and how to get around them. A section
whose setup another expectation `Hands over to:` is not a start: it is reached from there.

States are told apart by the vocabulary's enumerated states unless `--by` names others, so a
number like a dial's reading doesn't make a state per value. Name the state that is your app's
screen to get one node per screen; actions that change only what `--by` leaves out show as
staying put.

The docs have the same map as `site/states.html`: drag to pan, scroll to zoom, and pick a state
to see its screenshot (from a test step that was in it), what can be done there, the
expectations behind each move, and the ways in. It works without JavaScript too.

## plan

```bash
expectation plan <dir>
expectation plan <dir> --coverage
expectation plan <dir> --coverage --state-pictures
expectation plan <dir> --coverage --list --tag smoke --section Checkout
```

Prints the acceptance test each story compiles to: what's arranged, each step, which
expectations fire and what's checked. `--coverage` adds the generated tests for expectations
no story reaches. `--state-pictures` adds the ones that visit a state only so the state map has
a picture of it (see [Stories](stories.md)).

`--list` prints each test's id (if it has one), title, tags and owner, one a line.
`--section`, `--tag`, `--skip-tag`, `--grep` and `--owner` choose tests as a run does (see
[Running some of the tests](language.md#running-some-of-the-tests)), so you can see what a run
would run before starting one.

## status

```bash
expectation status <dir> <out-dir> [--results <dir>]
```

Prints as JSON where every feature and story stands, from the suite and the results the runs
saved in `<out-dir>/results`: for a board or a CI gate. Three facts are kept apart:

- `approval`: `approved`, `proposed`, `unmarked`, or for a feature `partial` when only some of
  its expectations are approved (`Approval:` is about the specification being agreed).
- `pending`: how many expectations are marked `Status: pending`, written ahead of the behaviour.
- `verdict`: the worst of what the tests said about its expectations (`failed`, `unsupported`,
  `untested`, `not_run`, `verified`), leaving out the pending ones, or `pending` if nothing else
  is there. Results saved for an older version of a test count as `not_run`.

Each feature lists its expectations with the same three, and its section, file and line. Each
story has its approval and a `status` from its scenarios' results. Features, expectations and
stories have an `owner`: the names on the nearest `Owner:` line, or `null`; and an `id`: their
`Id:`, or `null`. Nothing is run: a suite that
hasn't been run reads `not_run`. [A Linear board](linear.md) can be kept in step from it.

## docs

```bash
expectation docs <dir> <out-dir>
```

Writes the manual (Markdown and the HTML site) to `<out-dir>`, using the results that runs
have saved in `<out-dir>/results/`. Without results, every test shows as "not run". Coverage
files that extensions wrote there (`*.coverage.tsv`) each get a contract coverage page (see
[Evidence and contract coverage](evidence.md)). A file that can't be read is a warning, not an
error.

- `--approved-only` writes just what the suite marks `Approval: approved` (see
  [Approved-only manuals](manual.md#approved-only-manuals)); `--results <dir>` reads the saved
  results from there instead of `<out-dir>/results`.
- `--reader` writes the edition for people who read the manual, not test it: no "How this is
  tested" blocks and no screenshot placeholders (see
  [The reader edition](manual.md#the-reader-edition)).
- `--stylesheet <css>` restyles the HTML site with your CSS file (see
  [Your own theme](manual.md#your-own-theme)). A missing, empty or malformed file stops the
  command before anything is written.
- `--state-shot-ratio <w:h>` sets the shape of the screenshots on the state map's cards, as
  width over height: `9:19.5` for a phone, `16:9`, or a number like `0.46`. Between 1:5 and 5:1.
- `--section <name|slug|dir>`, which you can give more than once, writes a preview of just those
  sections and what is under them. `--base-url <url>` is the full manual's address, for the
  preview's links to pages it doesn't have; without it they read as plain text. See
  [Previews of some sections](manual.md#previews-of-some-sections).
- `--screenshots <dir|url>` says where the screenshots are, for a run that kept them in a store
  (see [Screenshots in large projects](manual.md#screenshots-in-large-projects)). Give a
  directory and the ones the pages show are copied in. Give a URL prefix and the pages link
  there.
- `--expect-app-revision <rev>`, `--expect-data-mode <mode>` and `--expect-fixture <name>` say
  what the manual is for. Each test's page then says whether its result was run against the
  same, something else, or didn't say (see
  [What a run was against](evidence.md#what-a-run-was-against)). No verdict changes.

## screenshots prune

```bash
expectation screenshots prune <store> <results-dir>... [--dry-run]
```

Removes the screenshots in a content-addressed store, and their thumbnails, that no results file
in the given directories names. Only files named by a hash are touched. With no results files it
removes nothing and exits 2.

## screenshots push, pull and lfs

```bash
expectation screenshots push <store> <bucket> [--dry-run]
expectation screenshots pull <bucket> <store> [--dry-run]
expectation screenshots lfs <store>
```

- **`push` and `pull`** copy a store to or from a bucket, adding what the other side lacks and
  deleting nothing. They run the provider's tool:
  - `aws s3 sync` for `s3://…`;
  - `gcloud storage rsync` (or `gsutil rsync`) for `gs://…`;
  - `rclone copy` for an rclone remote (`name:path`).

  A missing tool is an error that says where to get it.
- **`lfs`** writes `<store>/.gitattributes` so the store's PNG, JPEG and WebP files are kept in
  Git LFS. It keeps any lines already there, and running it again changes nothing.

See [Screenshots in large projects](manual.md#screenshots-in-large-projects).

## In your own project

The CLI is also a library: `expectation_cli::main()` runs the command with the process's
arguments. A workspace can ship the command as its own package, so `cargo run -p <yours> --
check expectations` builds it at the version the workspace locks:

```rust
// tools/expectation/src/main.rs
fn main() {
    expectation_cli::main();
}
```

## Exit codes

| Code | Means |
| --- | --- |
| 0 | Done, with no errors (there may be warnings). Also `--help` and `--version`. |
| 1 | The suite has errors. |
| 2 | A usage error (the usage is printed to stderr), or a directory that can't be read. |
