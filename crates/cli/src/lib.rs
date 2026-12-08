//! `expectation`: check a suite, look at its graph and plans, and write docs, without
//! running anything. Running needs the system under test, so that happens through
//! `expectation_harness` in its own process, which saves its results for the docs.

use expectation_graph::Analysis;
use expectation_language::Loaded;
use expectation_model::diagnostic::{has_errors, json_string, render_all};
use expectation_model::{Diagnostic, Severity, Span, Suite};
use expectation_story::{Because, Plan};
use std::path::Path;
use std::process::exit;

const USAGE: &str = "\
usage: expectation <command> <suite-dir> [options]
       expectation --help | --version

commands:
  init  [dir]               write a starter suite to <dir> (default: expectations) that checks
                            clean, to edit into your own; refuses a directory that has a suite
  check <dir> [--allow <codes>]... [--strict] [--format text|json|github] [--owner <owner>]...
                            check the vocabulary, conflicts, overrides and stories, as every
                            platform reads the suite (each problem once); --allow lets warnings
                            with these codes go, --strict fails on warnings too, --format json
                            or github prints them for tools or as pull-request annotations,
                            --owner reports only what those owners own (`Owner:`)
  graph <dir> [--dot]       print the flow DAG as Mermaid, or Graphviz DOT
  states <dir> [--by <states>] [--dot]
                            print the map of the app's states and the moves between them, as
                            a Mermaid state diagram or Graphviz DOT; --by names the states that
                            tell them apart, comma separated (default: every enumerated one)
  plan  <dir> [--coverage] [--state-pictures] [--list]
        [--section <name|dir>]... [--tag <tag>]... [--skip-tag <tag>]... [--grep <text>]...
        [--owner <owner>]...
                            print the acceptance tests the stories compile to
                            (--coverage adds generated tests for untested expectations,
                            --state-pictures the ones that visit a state for the state map's
                            picture of it); --list prints just their ids, titles, tags and
                            owners; the others choose tests as expectation-run does (--grep
                            matches a title, or an id exactly)
  status <dir> <out-dir> [--results <dir>]
                            print as JSON where every feature and story stands: approved or
                            not, pending or built, and what the tests the runs saved in
                            <out-dir>/results said (for a board or a CI gate)
  docs  <dir> <out-dir> [--approved-only] [--reader] [--results <dir>] [--stylesheet <css>] [--state-shot-ratio <w:h>]
        [--screenshots <dir|url>] [--section <name|dir>]... [--base-url <url>]
        [--expect-app-revision <rev>] [--expect-data-mode <mode>] [--expect-fixture <name>]
                            write the docs (Markdown and an HTML site), with the results runs
                            have saved in <out-dir>/results; --stylesheet restyles the site
                            with a CSS file, --state-shot-ratio shapes the state map's pictures;
                            --reader leaves out the test blocks and screenshot
                            placeholders for people who read the manual, not test it;
                            --approved-only writes just what is marked `Approval: approved`
                            (--results <dir> reads results from there, not <out-dir>/results);
                            --screenshots says where the screenshots are: a store directory
                            (the ones shown are copied in) or a URL prefix the pages link to;
                            --section <name|dir> (repeatable) writes just those sections, for a
                            preview, with links elsewhere going to --base-url <full manual's URL>
                            or, without one, as plain text;
                            --expect-app-revision, --expect-data-mode and --expect-fixture say
                            what the manual is for: each test's page says whether its result
                            was run against the same, something else, or didn't say
  screenshots prune <store> <results-dir>... [--dry-run]
                            remove the screenshots in a content-addressed store that no
                            results file in the given directories names, and their thumbnails
  screenshots push <store> <bucket> [--dry-run]
  screenshots pull <bucket> <store> [--dry-run]
                            copy a store to or from a bucket, adding what the other side lacks
                            and deleting nothing: s3://… (aws), gs://… (gcloud or gsutil), or
                            an rclone remote (name:path)
  screenshots lfs <store>   keep the store's images in Git LFS: writes <store>/.gitattributes
";

struct Checked {
    suite: Suite,
    analysis: Analysis,
    plans: Vec<Plan>,
    diagnostics: Vec<Diagnostic>,
}

fn load(dir: &str) -> Checked {
    load_platform(dir, None)
}

fn load_for(dir: &str, platform: &str) -> Checked {
    load_platform(dir, Some(platform))
}

fn load_platform(dir: &str, platform: Option<&str>) -> Checked {
    load_platform_with(dir, platform, false)
}

/// As `load_platform`; `approved_only` keeps just what the suite marks `Approval: approved`.
fn load_platform_with(dir: &str, platform: Option<&str>, approved_only: bool) -> Checked {
    match try_load(dir, platform, approved_only) {
        Ok(c) => c,
        Err(unread) => {
            let (suite, diagnostics) = *unread;
            eprint!("{}", render_all(&diagnostics, &suite.sources));
            if approved_only {
                eprintln!(
                    "note: --approved-only leaves out what isn't marked `Approval: approved`"
                );
            }
            exit(1);
        }
    }
}

/// A suite whose language has errors: as far as it was read, and its diagnostics.
type Unread = Box<(Suite, Vec<Diagnostic>)>;

/// How many warnings each code of each `Allow:` let go (see `Suite::allowed`).
type AllowCounts = Vec<Vec<usize>>;

/// The suite read for `platform`, analysed and planned, with every diagnostic but the warnings
/// its `Allow:` lines let go; or, if the language has errors, the suite as far as it was read
/// and those diagnostics.
fn try_load(dir: &str, platform: Option<&str>, approved_only: bool) -> Result<Checked, Unread> {
    try_load_counting(dir, platform, approved_only).map(|(c, _)| c)
}

/// As `try_load`, with how many warnings each of the suite's `Allow:` lines let go.
fn try_load_counting(
    dir: &str,
    platform: Option<&str>,
    approved_only: bool,
) -> Result<(Checked, AllowCounts), Unread> {
    let Loaded {
        suite,
        mut diagnostics,
    } = expectation_language::load_dir_with(Path::new(dir), platform, approved_only)
        .unwrap_or_else(|e| {
            eprintln!("error: couldn't read {dir}: {e}");
            exit(2)
        });
    if has_errors(&diagnostics) {
        let (kept, _) = suite.allowed(diagnostics);
        return Err(Box::new((suite, kept)));
    }
    let analysis = expectation_graph::analyze(&suite);
    diagnostics.extend(analysis.diagnostics.iter().cloned());
    let planned = expectation_story::plan_stories(&suite, &analysis);
    diagnostics.extend(planned.diagnostics);
    diagnostics.extend(expectation_story::untested(
        &suite,
        &analysis,
        &planned.plans,
    ));
    let (diagnostics, used) = suite.allowed(diagnostics);
    Ok((
        Checked {
            suite,
            analysis,
            plans: planned.plans,
            diagnostics,
        },
        used,
    ))
}

/// Runs the command with the process's arguments, and exits with its status: 0, 1 for errors in
/// the suite, 2 for usage. A library, so that a project can ship the command under its own
/// package.
pub fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        // Asked for, so it is the answer, not an error: stdout and 0.
        Some("--help" | "-h" | "help") => {
            print!("{USAGE}");
            return;
        }
        Some("--version" | "-V") => {
            println!("expectation {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        _ => {}
    }
    // `--by <states>` takes a value; the other options are flags.
    let mut take = |name: &str| {
        args.iter().position(|a| a == name).map(|i| {
            let v = args.get(i + 1).cloned().unwrap_or_else(|| {
                eprintln!("error: {name} needs a value");
                exit(2)
            });
            args.drain(i..i + 2);
            v
        })
    };
    let by = take("--by");
    let look = (
        take("--stylesheet"),
        take("--state-shot-ratio"),
        take("--screenshots"),
    );
    let results = take("--results");
    let expected = expectation_story::Provenance {
        app_revision: take("--expect-app-revision"),
        data_mode: take("--expect-data-mode"),
        fixture: take("--expect-fixture"),
    };
    // `--section` may be given more than once.
    let mut sections = vec![];
    while let Some(v) = take("--section") {
        sections.push(v);
    }
    let base_url = take("--base-url");
    // Choosing tests: `--tag`, `--skip-tag` and `--grep` may be given more than once.
    let (mut tags, mut skip_tags, mut titles) = (vec![], vec![], vec![]);
    while let Some(v) = take("--tag") {
        tags.push(v);
    }
    while let Some(v) = take("--skip-tag") {
        skip_tags.push(v);
    }
    while let Some(v) = take("--grep") {
        titles.push(v);
    }
    let mut owners = vec![];
    while let Some(v) = take("--owner") {
        owners.push(v);
    }
    // `--allow` may be given more than once, and takes codes separated by commas.
    let mut check_allow = vec![];
    while let Some(v) = take("--allow") {
        check_allow.extend(
            v.split(',')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty()),
        );
    }
    let check_format = match take("--format").as_deref() {
        None | Some("text") => Format::Text,
        Some("json") => Format::Json,
        Some("github") => Format::Github,
        Some(other) => {
            eprintln!("error: --format is text, json or github, not {other}");
            exit(2)
        }
    };
    let approved_only = args.iter().any(|a| a == "--approved-only");
    let reader = args.iter().any(|a| a == "--reader");
    let flag = |f: &str| args.iter().any(|a| a == f);
    let pos: Vec<&str> = args
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(|s| s.as_str())
        .collect();
    match pos.as_slice() {
        ["init"] => init("expectations"),
        ["init", dir] => init(dir),
        ["check", dir] => {
            // Every platform the suite declares reads as a suite of its own, and must check clean.
            check(
                dir,
                &CheckOptions {
                    allow: check_allow,
                    strict: flag("--strict"),
                    format: check_format,
                    owners: owners.clone(),
                },
            );
        }
        ["graph", dir] => {
            let c = load(dir);
            if flag("--dot") {
                print!("{}", expectation_graph::export::dot(&c.suite, &c.analysis));
            } else {
                print!(
                    "{}",
                    expectation_graph::export::mermaid(&c.suite, &c.analysis, &|_| None)
                );
            }
        }
        ["states", dir] => {
            let c = load(dir);
            let by = states_by(&c.suite, by.as_deref());
            let map = expectation_graph::states::explore(
                &c.suite,
                &c.analysis.precedence,
                &by,
                Default::default(),
            );
            if flag("--dot") {
                print!("{}", expectation_graph::states::dot(&c.suite, &map));
            } else {
                print!("{}", expectation_graph::states::mermaid(&c.suite, &map));
            }
            if map.truncated {
                eprintln!("warning: the search hit its limits, so the map may be missing states");
            }
        }
        ["plan", dir] => {
            let mut c = load(dir);
            if has_errors(&c.diagnostics) {
                eprint!("{}", render_all(&c.diagnostics, &c.suite.sources));
                exit(1);
            }
            if flag("--coverage") {
                let extra = expectation_story::coverage_plans(&c.suite, &c.analysis, &c.plans);
                c.plans.extend(extra);
            }
            if flag("--state-pictures") {
                let visits = expectation_story::visit_plans(&c.suite, &c.analysis, &c.plans);
                c.plans.extend(visits);
            }
            let selection = expectation_story::Selection {
                sections: sections.clone(),
                tags: tags.clone(),
                skip_tags: skip_tags.clone(),
                titles: titles.clone(),
                owners: owners.clone(),
            };
            let chosen = selection.choose(&c.suite, &c.plans).unwrap_or_else(|e| {
                eprintln!("error: {e}");
                exit(2)
            });
            if flag("--list") {
                for (p, _) in c.plans.iter().zip(&chosen).filter(|(_, k)| **k) {
                    let tags = expectation_story::plan_tags(&c.suite, p);
                    let mut line = match &p.stable_id {
                        Some(id) => format!("{id}  {}", p.title),
                        None => p.title.clone(),
                    };
                    if !tags.is_empty() {
                        line += &format!("  [{}]", tags.join(", "));
                    }
                    if let Some(o) = expectation_story::plan_owner(&c.suite, p) {
                        line += &format!("  {}", o.names.join(", "));
                    }
                    println!("{line}");
                }
            } else {
                for (p, _) in c.plans.iter().zip(&chosen).filter(|(_, k)| **k) {
                    print_plan(&c.suite, p);
                }
            }
        }
        ["status", dir, out] => status(dir, out, results),
        ["docs", dir, out] => docs(
            dir,
            out,
            look,
            (approved_only, reader),
            results,
            (sections, base_url),
            &expected,
        ),
        ["screenshots", "prune", store, dirs @ ..] if !dirs.is_empty() => {
            prune_screenshots(store, dirs, flag("--dry-run"))
        }
        ["screenshots", "push", store, bucket] => {
            sync_bucket(store, bucket, true, flag("--dry-run"))
        }
        ["screenshots", "pull", bucket, store] => {
            sync_bucket(store, bucket, false, flag("--dry-run"))
        }
        ["screenshots", "lfs", store] => lfs_screenshots(store),
        _ => {
            eprint!("{USAGE}");
            exit(2);
        }
    }
}

/// Where every feature and story stands, from the results the runs saved: JSON on stdout.
fn status(dir: &str, out: &str, results: Option<String>) {
    let mut c = load(dir);
    let extra = expectation_story::coverage_plans(&c.suite, &c.analysis, &c.plans);
    c.plans.extend(extra);
    let visits = expectation_story::visit_plans(&c.suite, &c.analysis, &c.plans);
    c.plans.extend(visits);
    let results_dir = results.map_or_else(|| Path::new(out).join("results"), |r| r.into());
    let report = expectation_story::load_results_for(&results_dir, &c.plans, None);
    print!(
        "{}",
        expectation_story::status_json(&c.suite, &c.plans, &report)
    );
}

/// The suite `init` writes: small enough to read in a minute, and it checks with no warnings, so
/// the first thing a new suite shows is what a clean one looks like.
pub const STARTER: &str = include_str!("starter.expect");

/// Writes the starter suite to `dir`, unless a suite is already there.
fn init(dir: &str) {
    let fail = |e: String| -> ! {
        eprintln!("error: {e}");
        exit(2)
    };
    let root = Path::new(dir);
    if has_suite(root) {
        fail(format!(
            "{dir} already has `.expect` files; `init` only starts a new suite"
        ));
    }
    let file = root.join("turnstile.expect");
    std::fs::create_dir_all(root)
        .and_then(|_| std::fs::write(&file, STARTER))
        .unwrap_or_else(|e| fail(format!("couldn't write {}: {e}", file.display())));
    println!("wrote {}", file.display());
    println!("next: expectation check {dir}");
    println!("      expectation plan {dir} --coverage");
    println!("      expectation docs {dir} docs");
}

/// Whether any `.expect` file is under `dir`.
fn has_suite(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        let p = e.path();
        if p.is_dir() {
            has_suite(&p)
        } else {
            p.extension().is_some_and(|x| x == "expect")
        }
    })
}

/// The manual, once for each platform the suite declares (the first at `out`, the others
/// under `out/platforms/`), each with the results its own runs saved under `out/results`.
fn docs(
    dir: &str,
    out: &str,
    (stylesheet, ratio, shots): (Option<String>, Option<String>, Option<String>),
    (approved_only, reader): (bool, bool),
    results: Option<String>,
    (sections, base_url): (Vec<String>, Option<String>),
    expected: &expectation_story::Provenance,
) {
    let fail = |e: String| -> ! {
        eprintln!("error: {e}");
        exit(2)
    };
    let css = stylesheet
        .map(|p| expectation_docs::read_stylesheet(Path::new(&p)).unwrap_or_else(|e| fail(e)));
    let ratio = ratio.map(|r| expectation_docs::parse_ratio(&r).unwrap_or_else(|e| fail(e)));
    let look = expectation_docs::Look {
        stylesheet: css.as_deref(),
        shot_ratio: ratio,
        screenshots: shots
            .as_deref()
            .map_or_else(Default::default, expectation_docs::Screenshots::parse),
        reader,
        shared: None,
        code: &[],
        expected: (!expected.is_empty()).then_some(expected),
    };
    if let Some(expectation_docs::Screenshots::Dir(d)) =
        shots.as_deref().map(expectation_docs::Screenshots::parse)
        && !d.is_dir()
    {
        let given = d.display().to_string();
        if given.contains("://") || bucket_tool(&given).is_ok() {
            fail(format!(
                "--screenshots {given}: give the address it is served at (https://…), or pull it \
                 first: `expectation screenshots pull {given} <dir>` and `--screenshots <dir>`"
            ));
        }
        fail(format!("--screenshots {given}: no such directory"));
    }
    let first = load(dir);
    let platforms = first.suite.platforms.clone();
    let names: Vec<Option<String>> = if platforms.is_empty() {
        vec![None]
    } else {
        platforms.into_iter().map(Some).collect()
    };
    // Every platform's tests and results, then the pages: each one's dropdown knows the others' pages.
    let mut manuals = vec![];
    let mut codes = vec![];
    for name in &names {
        let platform = name
            .as_deref()
            .filter(|n| Some(*n) != first.suite.platforms.first().map(String::as_str));
        // The whole suite must check clean either way; a manual of the approved part is a view of it.
        let mut c = match platform {
            Some(n) => load_for(dir, n),
            None => load(dir),
        };
        if approved_only {
            c = load_platform_with(dir, platform, true);
            if c.suite.features.is_empty() && c.suite.stories.is_empty() {
                eprintln!(
                    "warning: nothing is marked `Approval: approved`, so the manual is empty"
                );
            }
        }
        if has_errors(&c.diagnostics) {
            eprint!("{}", render_all(&c.diagnostics, &c.suite.sources));
            if approved_only {
                eprintln!(
                    "note: --approved-only leaves out what isn't marked `Approval: approved`; an approved \
                     story or expectation can't rely on behaviour that isn't"
                );
            }
            exit(1);
        }
        // The same tests a run has (stories and generated ones), with whatever results
        // runs have saved under <out>/results.
        let extra = expectation_story::coverage_plans(&c.suite, &c.analysis, &c.plans);
        c.plans.extend(extra);
        let visits = expectation_story::visit_plans(&c.suite, &c.analysis, &c.plans);
        c.plans.extend(visits);
        let results_dir = results.as_deref().map_or_else(
            || Path::new(out).join("results"),
            |r| Path::new(r).to_path_buf(),
        );
        let mut report =
            expectation_story::load_results_for(&results_dir, &c.plans, name.as_deref());
        // A later platform's pictures are in its own folder of the shared screenshots; a
        // per-test name outside it is another platform's picture, or nobody's.
        if let Some(p) = platform {
            report.only_shots_under(&expectation_story::platform_shots(p));
        }
        // Coverage files that extensions wrote next to the results, held to these results.
        let (found, errors) = expectation_story::load_contracts_for(&results_dir, name.as_deref());
        for e in errors {
            eprintln!("warning: coverage file {e}");
        }
        let contracts: Vec<expectation_story::Coverage> = found
            .into_iter()
            .map(|contract| {
                for p in &contract.problems {
                    eprintln!("warning: {}: {p}", contract.file);
                }
                expectation_story::Coverage::judge(contract, &c.plans, &report)
            })
            .collect();
        // How much of the program's source ran, from files an extension wrote next to the results.
        let (code, errors) =
            expectation_story::load_code_coverage_for(&results_dir, name.as_deref());
        for e in errors {
            eprintln!("warning: code coverage file {e}");
        }
        for c in &code {
            for p in &c.problems {
                eprintln!("warning: {}: {p}", c.file);
            }
        }
        codes.push(code);
        // Just some sections, for a preview: resolved in this platform's suite.
        let partial = (!sections.is_empty()).then(|| {
            let ids: Vec<_> = sections
                .iter()
                .map(|w| {
                    expectation_docs::partial::find_sections(&c.suite, w)
                        .unwrap_or_else(|e| fail(e))
                })
                .collect();
            // A platform's manual is under platforms/<name>/ in the full manual too.
            let base = base_url.as_ref().map(|b| match (platform, name) {
                (Some(_), Some(n)) => format!(
                    "{}/platforms/{}/",
                    b.trim_end_matches('/'),
                    expectation_model::text::slug(n)
                ),
                _ => b.clone(),
            });
            expectation_docs::partial::Partial::of(&c.suite, &ids, base)
        });
        manuals.push((c, report, contracts, partial));
    }
    // The default manual shows a section that doesn't run on the default platform with the
    // results of its own first platform.
    if manuals.len() > 1 {
        let (first, rest) = manuals.split_first_mut().unwrap();
        for (name, other) in names.iter().skip(1).zip(rest.iter()) {
            let Some(name) = name else { continue };
            let suite = &first.0.suite;
            first
                .1
                .borrow_from(&first.0.plans, &other.1, &other.0.plans, |p| {
                    suite.shown_platform(p.section) == Some(name.as_str())
                });
        }
    }
    if sections.is_empty() && base_url.is_some() {
        fail("--base-url is for a partial manual: give it with --section".into());
    }
    let docs_of = |i: usize, siblings: &[expectation_docs::Sibling]| {
        let (c, report, contracts, partial) = &manuals[i];
        let docs = expectation_docs::Docs {
            suite: &c.suite,
            analysis: &c.analysis,
            plans: &c.plans,
            report: Some(report),
            suite_dir: Some(Path::new(dir)),
            siblings,
            outline: None,
            inventory: &[],
            contracts,
            partial: partial.as_ref(),
            look: expectation_docs::Look {
                shared: (i > 0 && names[i].is_some()).then_some((Path::new(out), 2)),
                code: &codes[i],
                ..look
            },
        };
        let tree = match &names[i] {
            Some(n) if i > 0 => Path::new(out)
                .join("platforms")
                .join(expectation_model::text::slug(n)),
            _ => Path::new(out).to_path_buf(),
        };
        let written = docs.write(&tree);
        if written.is_ok() {
            let broken = expectation_docs::broken_links(&tree);
            for b in broken.iter().take(10) {
                eprintln!("warning: broken link in {b}");
            }
            if broken.len() > 10 {
                eprintln!("warning: and {} more broken links", broken.len() - 10);
            }
        }
        written
    };
    // Only a suite with several platforms offers the same page on the others, so only then are
    // all the pages worked out ahead of writing them.
    let several = manuals.len() > 1;
    let all: Vec<expectation_docs::Sibling> = (0..if several { manuals.len() } else { 0 })
        .map(|i| {
            let (c, report, contracts, partial) = &manuals[i];
            expectation_docs::Docs {
                suite: &c.suite,
                analysis: &c.analysis,
                plans: &c.plans,
                report: Some(report),
                suite_dir: None,
                siblings: &[],
                outline: None,
                inventory: &[],
                contracts,
                partial: partial.as_ref(),
                look,
            }
            .sibling()
        })
        .collect();
    for (i, name) in names.iter().enumerate().take(manuals.len()) {
        match docs_of(i, &all) {
            Ok(files) => println!(
                "wrote {} pages to {out}{}",
                files.len(),
                name.as_ref()
                    .filter(|_| i > 0)
                    .map(|n| format!(" ({n})"))
                    .unwrap_or_default()
            ),
            Err(e) => {
                eprintln!("error: couldn't write {out}: {e}");
                exit(2);
            }
        }
    }
}

/// The states `--by` names, comma separated, or none for the default.
fn states_by(suite: &Suite, by: Option<&str>) -> Vec<expectation_model::VarId> {
    let Some(by) = by else { return vec![] };
    by.split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| match suite.vocabulary.find_var(n) {
            Some(v) => v.id,
            None => {
                let known: Vec<&str> = suite
                    .vocabulary
                    .variables
                    .iter()
                    .map(|v| v.subject.as_str())
                    .collect();
                eprintln!(
                    "error: --by: no state called «{n}» (the states are: {})",
                    known.join(", ")
                );
                exit(2)
            }
        })
        .collect()
}

/// How `check` prints what it finds.
#[derive(Clone, Copy, PartialEq)]
enum Format {
    Text,
    Json,
    Github,
}

struct CheckOptions {
    /// Warning codes `--allow` lets go everywhere.
    allow: Vec<String>,
    /// `--strict`: a warning fails the check too.
    strict: bool,
    format: Format,
    /// `--owner`: only what these own (`Owner:` in the suite).
    owners: Vec<String>,
}

/// One diagnostic as `check` reports it: once, with the platforms it came up on.
struct Found {
    diagnostic: Diagnostic,
    platforms: Vec<String>,
}

/// Checks the suite as every platform reads it. A diagnostic that comes up on several is
/// reported once; one that comes up on only some says which.
fn check(dir: &str, o: &CheckOptions) {
    let mut first = Some(try_load_counting(dir, None, false));
    let declared = match first.as_ref().unwrap() {
        Ok((c, _)) => c.suite.platforms.clone(),
        Err(unread) => unread.0.platforms.clone(),
    };
    let (allows, owners) = match first.as_ref().unwrap() {
        Ok((c, _)) => (c.suite.allows.clone(), c.suite.owners.clone()),
        Err(unread) => (unread.0.allows.clone(), unread.0.owners.clone()),
    };
    // Who owns where a diagnostic is: the nearest `Owner:`.
    let owned = expectation_model::Suite {
        owners,
        ..Default::default()
    };
    let owner_of = |d: &Diagnostic| {
        d.labels
            .first()
            .and_then(|l| owned.owner_at(&l.span))
            .map(|o| o.names.clone())
    };
    for want in &o.owners {
        if !owned.owners.iter().any(|x| x.is(want)) {
            let all = owned.all_owners();
            if all.is_empty() {
                eprintln!("error: no owner `{want}`: nothing in the suite has `Owner:`");
            } else {
                eprintln!(
                    "error: no owner `{want}` in the suite; it has {}",
                    all.join(", ")
                );
            }
            exit(2);
        }
    }
    let readings: Vec<Option<String>> = std::iter::once(None)
        .chain(declared.iter().skip(1).cloned().map(Some))
        .collect();
    let label = |p: &Option<String>| {
        p.clone()
            .or_else(|| declared.first().cloned())
            .unwrap_or_default()
    };

    let mut found: Vec<Found> = vec![];
    let mut index: std::collections::HashMap<(String, &'static str, String, Option<Span>), usize> =
        Default::default();
    let mut summaries = vec![];
    let mut used: AllowCounts = vec![];
    let mut sources = expectation_model::Sources::default();
    let mut complete = true;
    for platform in &readings {
        let loaded = match first.take() {
            Some(l) => l,
            None => try_load_counting(dir, platform.as_deref(), false),
        };
        let diagnostics = match loaded {
            Ok((c, u)) => {
                merge_used(&mut used, &u);
                summaries.push(summary(&c, platform.as_deref()));
                sources = c.suite.sources;
                c.diagnostics
            }
            Err(unread) => {
                let (s, d) = *unread;
                complete = false;
                sources = s.sources;
                d
            }
        };
        for d in diagnostics {
            if d.severity == Severity::Warning && o.allow.iter().any(|a| a == d.code) {
                continue;
            }
            let key = (
                d.message.clone(),
                d.code,
                d.help.clone().unwrap_or_default(),
                d.labels.first().map(|l| l.span.clone()),
            );
            match index.get(&key) {
                Some(&k) => found[k].platforms.push(label(platform)),
                None => {
                    index.insert(key, found.len());
                    found.push(Found {
                        diagnostic: d,
                        platforms: vec![label(platform)],
                    });
                }
            }
        }
    }
    // An `Allow:` that let nothing go on any platform is out of date, or names a code that
    // doesn't exist. Only known when every platform read without errors.
    if complete && !o.allow.iter().any(|c| c == "unneeded-allow") {
        for (i, a) in allows.iter().enumerate() {
            let idle: Vec<&str> = a
                .codes
                .iter()
                .enumerate()
                .filter(|(c, _)| used.get(i).and_then(|u| u.get(*c)).copied().unwrap_or(0) == 0)
                .map(|(_, code)| code.as_str())
                .collect();
            if idle.is_empty() {
                continue;
            }
            found.push(Found {
                diagnostic: Diagnostic::warning(
                    "unneeded-allow",
                    format!("`Allow:` lets no `{}` warning go here", idle.join("`, `")),
                )
                .at(&a.span, "")
                .help("remove it, or check the code against the warnings `check` reports"),
                platforms: readings.iter().map(label).collect(),
            });
        }
    }
    let all = readings.len();
    // With `--owner`, what others own is left out, and only counted.
    let mut elsewhere = 0;
    let diagnostics: Vec<(Diagnostic, Option<Vec<String>>)> = found
        .into_iter()
        .filter_map(|f| {
            let mut d = f.diagnostic;
            if all > 1 && f.platforms.len() < all {
                d.notes.push(format!("on {} only", f.platforms.join(", ")));
            }
            let owner = owner_of(&d);
            let mine = o.owners.is_empty()
                || owner.as_ref().is_some_and(|names| {
                    o.owners.iter().any(|w| {
                        let bare = |n: &str| n.trim_start_matches('@').to_lowercase();
                        names.iter().any(|n| bare(n) == bare(w))
                    })
                });
            if !mine {
                elsewhere += 1;
                return None;
            }
            if let Some(names) = &owner {
                d.notes.push(format!("owned by {}", names.join(", ")));
            }
            Some((d, owner))
        })
        .collect();
    let (diagnostics, owner_list): (Vec<Diagnostic>, Vec<Option<Vec<String>>>) =
        diagnostics.into_iter().unzip();
    let errors = diagnostics.iter().filter(|d| d.is_error()).count();
    let warnings = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    match o.format {
        Format::Text => {
            if !diagnostics.is_empty() {
                eprint!("{}", render_all(&diagnostics, &sources));
            }
            for s in &summaries {
                println!("{}", s.line);
            }
            if elsewhere > 0 {
                println!("{elsewhere} more for other owners, left out");
            }
        }
        Format::Github => {
            for d in &diagnostics {
                println!("{}", d.github());
            }
            for s in &summaries {
                eprintln!("{}", s.line);
            }
        }
        Format::Json => {
            let mut sorted: Vec<(&Diagnostic, &Option<Vec<String>>)> =
                diagnostics.iter().zip(&owner_list).collect();
            sorted.sort_by(|a, b| a.0.sort_key().cmp(&b.0.sort_key()));
            let items: Vec<String> = sorted
                .iter()
                .map(|(d, owner)| match owner {
                    Some(names) => d.json(&[format!(
                        "\"owner\": [{}]",
                        names
                            .iter()
                            .map(|n| json_string(n))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )]),
                    None => d.json(&[]),
                })
                .collect();
            let sums: Vec<String> = summaries.iter().map(|s| s.json.clone()).collect();
            println!(
                "{{\"errors\": {errors}, \"warnings\": {warnings}, \"elsewhere\": {elsewhere}, \"complete\": {complete}, \"platforms\": [{}], \"diagnostics\": [{}], \"suites\": [{}]}}",
                readings
                    .iter()
                    .map(|p| json_string(&label(p)))
                    .filter(|p| p != "\"\"")
                    .collect::<Vec<_>>()
                    .join(", "),
                items.join(",\n  "),
                sums.join(", ")
            );
        }
    }
    if errors > 0 || (o.strict && warnings > 0) {
        exit(1);
    }
}

/// Adds one reading's counts of what each code of each `Allow:` let go to the total.
fn merge_used(total: &mut Vec<Vec<usize>>, one: &[Vec<usize>]) {
    if total.len() < one.len() {
        total.resize(one.len(), vec![]);
    }
    for (t, n) in total.iter_mut().zip(one) {
        if t.len() < n.len() {
            t.resize(n.len(), 0);
        }
        for (a, b) in t.iter_mut().zip(n) {
            *a += b;
        }
    }
}

/// The line `check` ends with for one reading of the suite, and the same as JSON.
struct Summary {
    line: String,
    json: String,
}

fn summary(c: &Checked, platform: Option<&str>) -> Summary {
    let s = &c.suite;
    let deepest = c
        .analysis
        .flow
        .level
        .iter()
        .flatten()
        .max()
        .copied()
        .unwrap_or(0);
    let n = |k: usize, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
    let line = format!(
        "{}{}: {} in {}, {} ({}); {}; flow DAG {}, {} deep{}",
        s.name,
        platform.map(|p| format!(" on {p}")).unwrap_or_default(),
        n(s.expectations.len(), "expectation", "expectations"),
        n(s.features.len(), "feature", "features"),
        n(s.stories.len(), "story", "stories"),
        n(c.plans.len(), "test", "tests"),
        n(c.analysis.exceptions().count(), "exception", "exceptions"),
        n(c.analysis.flow.edges.len(), "edge", "edges"),
        n(deepest as usize + 1, "level", "levels"),
        if c.analysis.flow.truncated {
            " (search truncated)"
        } else {
            ""
        }
    );
    let json = format!(
        "{{\"name\": {}, \"platform\": {}, \"expectations\": {}, \"features\": {}, \"stories\": {}, \"tests\": {}, \"exceptions\": {}, \"searchStopped\": {}}}",
        json_string(&s.name),
        s.platform.as_deref().map_or("null".into(), json_string),
        s.expectations.len(),
        s.features.len(),
        s.stories.len(),
        c.plans.len(),
        c.analysis.exceptions().count(),
        c.analysis.flow.truncated
    );
    Summary { line, json }
}

fn print_plan(s: &Suite, p: &Plan) {
    let v = &s.vocabulary;
    println!("{}", p.title);
    println!("  arrange  {}", v.describe(&p.start));
    for (i, step) in p.steps.iter().enumerate() {
        let when: Vec<String> = step
            .text
            .iter()
            .filter(|t| !matches!(t.keyword, expectation_model::Keyword::Then))
            .map(|t| t.text.clone())
            .collect();
        println!("  {}. when   {}", i + 1, when.join(" and "));
        for &e in &step.fired {
            println!("       fires  «{}»", s.exp(e).name);
        }
        for c in &step.checks {
            let why = match &c.because {
                Because::Arranged => "arranged".to_string(),
                Because::Expectation(e) => format!("«{}»", s.exp(*e).name),
                Because::Story(span) => format!("story, {span}"),
                Because::Setup(x) => format!("setup of «{}»", s.section(*x).name),
            };
            println!(
                "       check  {}  ({why})",
                v.var(c.var).describe(&c.expect)
            );
        }
    }
    println!();
}

/// `expectation screenshots prune`: delete what a content-addressed store holds that no results
/// file names. Only files named by a hash (`<64 hex>.<ext>`) are touched, in the store and its
/// `thumbs/`; with no results files at all, nothing is.
fn prune_screenshots(store: &str, dirs: &[&str], dry_run: bool) {
    let mut named = std::collections::HashSet::new();
    let mut files = 0;
    for d in dirs {
        for entry in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "tsv")
                || expectation_story::sidecar::is_sidecar(&path, None)
            {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if !text.starts_with("expectation-results ") {
                continue;
            }
            files += 1;
            named.extend(expectation_story::screenshots_named(&text));
        }
    }
    if files == 0 {
        eprintln!(
            "error: no results files in {}, so nothing is pruned",
            dirs.join(", ")
        );
        exit(2);
    }
    let hashed = |name: &str| {
        name.split_once('.').is_some_and(|(stem, ext)| {
            stem.len() == 64
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                && !ext.is_empty()
                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        })
    };
    let (mut gone, mut kept, mut bytes) = (0, 0, 0u64);
    let store = Path::new(store);
    for dir in [store.to_path_buf(), store.join("thumbs")] {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !entry.path().is_file() || !hashed(&name) {
                continue;
            }
            if named.contains(&name) {
                kept += 1;
                continue;
            }
            bytes += entry.metadata().map_or(0, |m| m.len());
            gone += 1;
            if dry_run {
                println!("would remove {}", entry.path().display());
            } else if let Err(e) = std::fs::remove_file(entry.path()) {
                eprintln!("error: couldn't remove {}: {e}", entry.path().display());
            }
        }
    }
    println!(
        "{} {gone} screenshots ({:.1} MB) that none of {files} results files names; kept {kept}",
        if dry_run { "would remove" } else { "removed" },
        bytes as f64 / 1_048_576.0
    );
}

/// How a bucket is reached: by the command-line tool its provider ships. Expectation doesn't
/// talk to clouds itself; the tool brings its own credentials and configuration.
#[derive(Debug, PartialEq)]
enum Bucket {
    /// `s3://bucket/prefix`, with the AWS CLI. An S3-compatible store (R2, MinIO) works with
    /// `AWS_ENDPOINT_URL` set, which the AWS CLI reads.
    S3,
    /// `gs://bucket/prefix`, with `gcloud storage`, or `gsutil` without it.
    Gcs,
    /// An rclone remote, `name:path`: any provider rclone knows.
    Rclone,
}

fn bucket_tool(dest: &str) -> Result<Bucket, String> {
    if dest.starts_with("s3://") {
        Ok(Bucket::S3)
    } else if dest.starts_with("gs://") {
        Ok(Bucket::Gcs)
    } else if dest
        .split_once(':')
        .is_some_and(|(name, _)| name.len() > 1 && !name.contains(['/', '\\', '.']))
    {
        Ok(Bucket::Rclone)
    } else {
        Err(format!(
            "{dest}: a bucket is s3://bucket/prefix, gs://bucket/prefix, or an rclone remote (name:path)"
        ))
    }
}

fn installed(program: &str) -> bool {
    std::process::Command::new(program)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The command that copies `from` to `to` for this kind of bucket, adding what `to` lacks and
/// deleting nothing. In a content-addressed store a name never changes content, so a file that
/// is there already is skipped. Hidden files (a write in progress) stay behind.
fn sync_command(
    kind: &Bucket,
    from: &str,
    to: &str,
    dry_run: bool,
) -> Result<std::process::Command, String> {
    let hidden = r"(^|.*/)\.[^/]*$";
    let mut cmd;
    match kind {
        Bucket::S3 => {
            if !installed("aws") {
                return Err("s3:// needs the AWS CLI (`aws`): https://aws.amazon.com/cli/".into());
            }
            cmd = std::process::Command::new("aws");
            cmd.args(["s3", "sync", from, to, "--size-only"]).args([
                "--exclude",
                ".*",
                "--exclude",
                "*/.*",
            ]);
            if dry_run {
                cmd.arg("--dryrun");
            }
        }
        Bucket::Gcs if installed("gcloud") => {
            cmd = std::process::Command::new("gcloud");
            cmd.args([
                "storage",
                "rsync",
                from,
                to,
                "--recursive",
                "--exclude",
                hidden,
            ]);
            if dry_run {
                cmd.arg("--dry-run");
            }
        }
        Bucket::Gcs => {
            if !installed("gsutil") {
                return Err(
                    "gs:// needs `gcloud` or `gsutil`: https://cloud.google.com/sdk".into(),
                );
            }
            cmd = std::process::Command::new("gsutil");
            cmd.args(["-m", "rsync", "-r", "-x", hidden]);
            if dry_run {
                cmd.arg("-n");
            }
            cmd.args([from, to]);
        }
        Bucket::Rclone => {
            if !installed("rclone") {
                return Err("an rclone remote needs `rclone`: https://rclone.org".into());
            }
            cmd = std::process::Command::new("rclone");
            cmd.args(["copy", from, to, "--ignore-existing"]).args([
                "--exclude",
                ".*",
                "--exclude",
                "**/.*",
            ]);
            if dry_run {
                cmd.arg("--dry-run");
            }
        }
    }
    Ok(cmd)
}

/// `expectation screenshots push` and `pull`: a store to a bucket, or a bucket to a store.
fn sync_bucket(store: &str, bucket: &str, push: bool, dry_run: bool) {
    let fail = |e: String| -> ! {
        eprintln!("error: {e}");
        exit(2)
    };
    let kind = bucket_tool(bucket).unwrap_or_else(|e| fail(e));
    if push && !Path::new(store).is_dir() {
        fail(format!("{store}: no such directory"));
    }
    if !push && !dry_run {
        std::fs::create_dir_all(store).unwrap_or_else(|e| fail(format!("{store}: {e}")));
    }
    let (from, to) = if push {
        (store, bucket)
    } else {
        (bucket, store)
    };
    let mut cmd = sync_command(&kind, from, to, dry_run).unwrap_or_else(|e| fail(e));
    eprintln!(
        "{} {from} to {to}",
        if dry_run { "would copy" } else { "copying" }
    );
    let tool = cmd.get_program().to_string_lossy().into_owned();
    match cmd.status() {
        Ok(s) if s.success() => {}
        Ok(s) => fail(format!("{tool} exited with {s}")),
        Err(e) => fail(format!("couldn't run {tool}: {e}")),
    }
}

/// The lines that keep a store's images in Git LFS. SVGs stay in Git: they are text, and diff.
const LFS_ATTRIBUTES: &[&str] = &[
    "*.png filter=lfs diff=lfs merge=lfs -text",
    "*.jpg filter=lfs diff=lfs merge=lfs -text",
    "*.jpeg filter=lfs diff=lfs merge=lfs -text",
    "*.webp filter=lfs diff=lfs merge=lfs -text",
];

/// `expectation screenshots lfs`: write the `.gitattributes` that keeps a store's images in Git
/// LFS. Lines already there are kept, and running it again changes nothing.
fn lfs_screenshots(store: &str) {
    let dir = Path::new(store);
    let path = dir.join(".gitattributes");
    let had = std::fs::read_to_string(&path).unwrap_or_default();
    let missing: Vec<&str> = LFS_ATTRIBUTES
        .iter()
        .copied()
        .filter(|l| !had.lines().any(|h| h.trim() == *l))
        .collect();
    if missing.is_empty() {
        println!(
            "{} already keeps the store's images in Git LFS",
            path.display()
        );
    } else {
        let mut text = had.clone();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if had.is_empty() {
            text.push_str(
                "# Screenshots in Git LFS (`expectation screenshots lfs`). SVGs stay in Git.\n",
            );
        }
        for l in &missing {
            text.push_str(l);
            text.push('\n');
        }
        if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, text)) {
            eprintln!("error: couldn't write {}: {e}", path.display());
            exit(2);
        }
        println!("wrote {}", path.display());
    }
    let lfs = std::process::Command::new("git")
        .args(["lfs", "version"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !lfs {
        eprintln!(
            "warning: Git LFS isn't installed here. Install it (https://git-lfs.com) and run \
             `git lfs install`, or the images are committed to Git as they are"
        );
    }
}
