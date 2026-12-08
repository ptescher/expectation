//! The `.expect` file format: a Gherkin-flavoured language for a suite's vocabulary,
//! expectations and user stories.
//!
//! ```text
//! Suite: Kettle
//!
//! Vocabulary:
//!   State: the kettle is off | heating | dry
//!   State: the dial is 0..100 %
//!   Event: the user presses reset
//!
//! Background:
//!   Given the kettle is off
//!
//! Feature: Heating
//!   Expectation: Turning the dial up starts the kettle
//!     Given the kettle is off
//!     When the dial is above 55 %
//!     Then the kettle is heating
//!
//! Story: First cup
//!   As a tea drinker
//!   I want to start the kettle by turning the dial
//!
//!   Scenario: Turn it on
//!     When the dial is 80 %
//!     Then the kettle is heating
//! ```
//!
//! [`load_dir`] reads every `*.expect` file under a directory into one suite;
//! [`load_sources`] does the same from strings.

mod approval;
mod lens;
mod parse;
mod resolve;
pub mod sizing;
pub mod step;

use expectation_model::{Diagnostic, Suite};
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "expect";

/// A suite and everything wrong with it. Check [`Loaded::has_errors`] before using the suite:
/// steps that didn't resolve are left out of it.
pub struct Loaded {
    pub suite: Suite,
    pub diagnostics: Vec<Diagnostic>,
}

impl Loaded {
    pub fn has_errors(&self) -> bool {
        expectation_model::diagnostic::has_errors(&self.diagnostics)
    }

    pub fn render_diagnostics(&self) -> String {
        expectation_model::diagnostic::render_all(&self.diagnostics, &self.suite.sources)
    }
}

/// Parse named sources, in order, as one suite (for its default platform).
pub fn load_sources(name: &str, sources: &[(&str, &str)]) -> Loaded {
    load_sources_for(name, sources, None)
}

/// As [`load_sources`], read for `platform` (see `lens`): its variants replace the plain lines
/// and what is `On:` elsewhere is left out. `None` is the default platform.
pub fn load_sources_for(name: &str, sources: &[(&str, &str)], platform: Option<&str>) -> Loaded {
    load_sources_with(name, sources, platform, false)
}

/// As [`load_sources_for`], keeping only what is approved (`Approval: approved`) if
/// `approved_only`: the suite behind a manual of agreed behaviour, not one to run or check.
/// See the `approval` module for what stays.
pub fn load_sources_with(
    name: &str,
    sources: &[(&str, &str)],
    platform: Option<&str>,
    approved_only: bool,
) -> Loaded {
    let mut diags = vec![];
    let mut suite = Suite {
        name: name.to_string(),
        ..Suite::default()
    };
    let mut files = vec![];
    for (file, text) in sources {
        let mut raw = parse::parse(file, text, &mut diags);
        raw.dir = file
            .rsplit_once('/')
            .map(|(d, _)| d.to_string())
            .unwrap_or_default();
        files.push(raw);
        suite.sources.insert((*file).into(), text.to_string());
    }
    (suite.platforms, suite.platform) = lens::apply(&mut files, platform, &mut diags);
    for (name, text, span) in files.iter().flat_map(|f| &f.platform_about) {
        if suite.platforms.contains(name) {
            suite.platform_about.push((name.clone(), text.clone()));
        } else {
            diags.push(
                Diagnostic::error("unknown-platform", format!("no platform called `{name}`"))
                    .at(span, "")
                    .help(format!("the platforms are {}", suite.platforms.join(", "))),
            );
        }
    }
    if approved_only {
        approval::only_approved(&mut files, &mut diags);
    }
    resolve::resolve(&mut suite, &files, &mut diags);
    // A state declared wrong is one error, not one more for every step that uses it.
    diags.retain(|d| d.code != step::OF_BROKEN_STATE);
    // Kept, not applied: a command applies them to everything it reports, and can tell an
    // `Allow:` that lets nothing go (see `Suite::allowed`).
    for f in &files {
        for a in &f.allows {
            suite.allows.push(expectation_model::Allow {
                codes: a.codes.clone(),
                span: a.span.clone(),
                reach: match a.lines {
                    None => expectation_model::Reach::Directory(f.dir.clone()),
                    Some((from, to)) => expectation_model::Reach::Lines {
                        file: a.span.file.to_string(),
                        from,
                        to,
                    },
                },
            });
        }
    }
    for f in &files {
        for o in &f.owners {
            suite.owners.push(expectation_model::Owner {
                names: o.names.clone(),
                span: o.span.clone(),
                reach: match o.lines {
                    None => expectation_model::Reach::Directory(f.dir.clone()),
                    Some((from, to)) => expectation_model::Reach::Lines {
                        file: o.span.file.to_string(),
                        from,
                        to,
                    },
                },
            });
        }
    }
    Loaded {
        suite,
        diagnostics: diags,
    }
}

/// Every `*.expect` file under `dir` (recursively, in path order) as one suite, named by its
/// `Suite:` line or else after the directory. File names in diagnostics are relative to `dir`.
pub fn load_dir(dir: &Path) -> std::io::Result<Loaded> {
    load_dir_for(dir, None)
}

/// As [`load_dir`], read for `platform`.
pub fn load_dir_for(dir: &Path, platform: Option<&str>) -> std::io::Result<Loaded> {
    load_dir_with(dir, platform, false)
}

/// As [`load_dir_for`], keeping only what is approved if `approved_only` (see
/// [`load_sources_with`]).
pub fn load_dir_with(
    dir: &Path,
    platform: Option<&str>,
    approved_only: bool,
) -> std::io::Result<Loaded> {
    let mut paths = vec![];
    collect(dir, &mut paths)?;
    paths.sort();
    let mut texts = vec![];
    for p in &paths {
        let rel = p
            .strip_prefix(dir)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/");
        texts.push((rel, std::fs::read_to_string(p)?));
    }
    let refs: Vec<(&str, &str)> = texts
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let mut loaded = load_sources_with(&suite_name(dir), &refs, platform, approved_only);
    if paths.is_empty() {
        loaded.diagnostics.push(Diagnostic::error(
            "empty-suite",
            format!("no .{EXTENSION} files in {}", dir.display()),
        ));
    }
    Ok(loaded)
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let p = entry?.path();
        if p.is_dir() {
            collect(&p, out)?;
        } else if p.extension().is_some_and(|e| e == EXTENSION) {
            out.push(p);
        }
    }
    Ok(())
}

/// "child_lock" -> "Child lock".
fn suite_name(dir: &Path) -> String {
    let base = dir
        .canonicalize()
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()));
    let base = base
        .unwrap_or_else(|| "Expectations".into())
        .replace(['_', '-'], " ");
    let mut c = base.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use expectation_model::{Constraint, ExpId, Keyword};

    const SUITE: &str = "
Suite: Kettle basics

Vocabulary:
  State: the kettle is off | heating | dry
  State: the dial is 0..100 %
  State: the child lock is on | off
  Event: the user presses reset

Background:
  Given the kettle is off
  And the dial is 0 %

Feature: Heating
  The kettle starts off.

  Expectation: Turning the dial up starts the kettle
    Given the kettle is off
    When the dial is above 55 %
    Then the kettle is heating

  Expectation: The child lock holds the kettle
    Overrides: Turning the dial up starts the kettle
    Given the kettle is off
    And the child lock is on
    When the dial is above 55 %
    Then the kettle is off

  Expectation: Never dry while off
    Given the kettle is off
    Then the kettle is not dry

Story: First cup
  As a tea drinker
  I want to boil the kettle

  Given the dial is 0 %
  When the dial is 80 %
  Then the kettle is heating
  When the dial is 0 %
  And the user presses reset
  Then the kettle is off
";

    #[test]
    fn any_as_line_before_i_want_is_narrative() {
        let src = "\
Vocabulary:
  State: the kettle is off | heating
  Event: the user presses start
Background:
  Given the kettle is off
Feature: F
  Expectation: Start
    Given the kettle is off
    When the user presses start
    Then the kettle is heating
Story: S
  As someone who drinks green tea
  I want hot water
  So that I can make tea

  As you will see, it starts at once.
  When the user presses start
  Then the kettle is heating
";
        let l = load_sources("t", &[("t.expect", src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let story = &l.suite.stories[0];
        assert_eq!(story.narrative.len(), 3);
        assert_eq!(story.narrative[0], "As someone who drinks green tea");
        // An "As …" line with no "I want" after it is the introduction.
        assert_eq!(
            story.description,
            vec!["As you will see, it starts at once."]
        );
    }

    #[test]
    fn launch_is_inherited_and_overridden() {
        let l = load_sources(
            "t",
            &[
                ("t.expect", "Section: Root\nLaunch: run the app\n"),
                ("a/a.expect", "Section: A\n"),
                ("b/b.expect", "Section: B\nLaunch: run the other app\n"),
            ],
        );
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = &l.suite;
        let launch =
            |name: &str| s.launch_of(s.sections.iter().find(|x| x.name == name).unwrap().id);
        assert_eq!(launch("Root"), Some("run the app"));
        assert_eq!(launch("A"), Some("run the app"));
        assert_eq!(launch("B"), Some("run the other app"));
    }

    #[test]
    fn warns_about_a_command_in_a_say() {
        let l = load_sources(
            "t",
            &[(
                "t.expect",
                "Vocabulary:\n  Event: the user starts it\n    Say: run `cargo run -p towers` in a terminal\n",
            )],
        );
        assert!(
            l.render_diagnostics().contains("launch-in-step"),
            "{}",
            l.render_diagnostics()
        );
        let l = load_sources(
            "t",
            &[(
                "t.expect",
                "Vocabulary:\n  Event: the user unlocks it\n    Say: press `UNLOCK`\n",
            )],
        );
        assert!(
            !l.render_diagnostics().contains("launch-in-step"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn a_state_can_have_a_set_for_each_value() {
        let l = load_sources(
            "t",
            &[(
                "t.expect",
                "Vocabulary:\n  State: the link is up | lost | weak\n    Set: lost: switch off the radio\n    Set: up: switch on the radio\n    Set: make the link {value}\n",
            )],
        );
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let var = &l.suite.vocabulary.variables[0];
        assert_eq!(var.set.as_deref(), Some("make the link {value}"));
        assert_eq!(
            var.sets,
            vec![
                ("lost".to_string(), "switch off the radio".to_string()),
                ("up".to_string(), "switch on the radio".to_string())
            ]
        );
    }

    #[test]
    fn every_value_but_not_over_reads_over() {
        let l = load_sources(
            "t",
            &[(
                "t.expect",
                "Vocabulary:\n  State: the game is won | a draw | not over\n",
            )],
        );
        let var = &l.suite.vocabulary.variables[0];
        assert_eq!(
            var.predicate(&expectation_model::Constraint::OneOf(
                expectation_model::Mask::from(0b011)
            )),
            "is over"
        );
        assert_eq!(
            var.predicate(&expectation_model::Constraint::OneOf(
                expectation_model::Mask::from(0b110)
            )),
            "is not won"
        );
    }

    /// The warnings a suite gets, in order.
    fn warnings(sources: &[(&str, &str)]) -> Vec<&'static str> {
        let l = load_sources("t", sources);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        l.diagnostics
            .iter()
            .filter(|d| !d.is_error() && d.code != "unused-word")
            .map(|d| d.code)
            .collect()
    }

    const SIZING_VOCAB: &str = "Vocabulary:\n State: the light is off | on\n State: the switch is up | down\n Event: the user presses A\n";

    /// A feature with `n` expectations, the first `hidden` of them `Docs: hidden`.
    fn feature(name: &str, n: usize, hidden: usize) -> String {
        let mut out = format!("Feature: {name}\n");
        for i in 0..n {
            let docs = if i < hidden { "  Docs: hidden\n" } else { "" };
            out += &format!(
                " Expectation: {name} {i}\n{docs}  Given the light is off\n  When the user presses A\n  Then the light is on\n"
            );
        }
        out
    }

    /// A story with a scenario of that many numbered steps for each of `scenarios`.
    fn story(name: &str, scenarios: &[usize]) -> String {
        let mut out = format!("Story: {name}\n");
        for (i, &steps) in scenarios.iter().enumerate() {
            out += &format!(" Scenario: {name} {i}\n");
            for _ in 0..steps {
                out +=
                    "  When the user presses A\n  And the switch is up\n  Then the light is on\n";
            }
        }
        out
    }

    #[test]
    fn warns_about_tutorials_too_many_short_or_long() {
        let suite = |stories: &str| warnings(&[("t.expect", &format!("{SIZING_VOCAB}{stories}"))]);
        let none: Vec<&str> = vec![];
        assert_eq!(suite(&story("S", &[3])), none);
        assert_eq!(suite(&story("S", &[8])), none);
        assert_eq!(suite(&story("S", &[3, 4])), vec!["many-scenarios"]);
        assert_eq!(
            suite(&story("S", &[3, 1])),
            vec!["many-scenarios", "short-story"]
        );
        assert_eq!(suite(&story("S", &[2])), vec!["short-story"]);
        assert_eq!(suite(&story("S", &[9])), vec!["long-story"]);
        // Steps straight under the story are its one scenario, and an `And` joins the When before it.
        assert_eq!(
            suite("Story: S\n When the user presses A\n And the switch is up\n"),
            vec!["short-story"]
        );
    }

    #[test]
    fn warns_about_topics_too_big_or_too_small() {
        let suite = |body: String| {
            warnings(&[(
                "t.expect",
                &format!("{SIZING_VOCAB}{body}{}", story("S", &[3])),
            )])
        };
        let none: Vec<&str> = vec![];
        assert_eq!(suite(feature("F", 8, 0)), none);
        assert_eq!(suite(feature("F", 9, 0)), vec!["big-feature"]);
        // Hidden expectations aren't on the page.
        assert_eq!(suite(feature("F", 10, 2)), none);
        // One behaviour is fine as a topic when it's alone in its section.
        assert_eq!(suite(feature("F", 1, 0)), none);
        assert_eq!(
            suite(feature("F", 1, 0) + &feature("G", 2, 0)),
            vec!["small-feature"]
        );
        assert_eq!(
            suite(feature("F", 3, 2) + &feature("G", 2, 0)),
            vec!["small-feature"]
        );
    }

    #[test]
    fn warns_about_sections_crowded_or_without_a_tutorial() {
        let features = |n: usize, p: &str| {
            (0..n)
                .map(|i| feature(&format!("{p}{i}"), 2, 0))
                .collect::<String>()
        };
        let stories = |n: usize, p: &str| {
            (0..n)
                .map(|i| story(&format!("{p}{i}"), &[3]))
                .collect::<String>()
        };
        let one = |body: String| {
            warnings(&[("t.expect", &format!("{SIZING_VOCAB}Section: Root\n{body}"))])
        };
        let none: Vec<&str> = vec![];
        assert_eq!(one(features(8, "F") + &stories(8, "S")), none);
        assert_eq!(
            one(features(9, "F") + &stories(1, "S")),
            vec!["crowded-section"]
        );
        assert_eq!(
            one(features(1, "F") + &stories(9, "S")),
            vec!["crowded-section"]
        );
        assert_eq!(one(features(2, "F")), vec!["no-tutorial"]);
        assert_eq!(one(features(1, "F")), none);
        // A subsection's pages are its own, not its parent's.
        let root = format!(
            "{SIZING_VOCAB}Section: Root\n{}{}",
            features(5, "F"),
            stories(1, "S")
        );
        let sub = format!("Section: Sub\n{}{}", features(5, "G"), stories(1, "T"));
        assert_eq!(warnings(&[("t.expect", &root), ("a/a.expect", &sub)]), none);
        // A section without a `Section:` line is pointed at by its first feature.
        let l = load_sources(
            "t",
            &[("t.expect", &root), ("a/a.expect", &features(2, "G"))],
        );
        assert_eq!(
            l.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
            vec!["no-tutorial"]
        );
        assert!(
            l.render_diagnostics().contains("a/a.expect:1"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn parses_a_suite() {
        let l = load_sources("t", &[("t.expect", SUITE)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = &l.suite;
        assert_eq!(s.name, "Kettle basics");
        assert_eq!(s.vocabulary.variables.len(), 3);
        assert_eq!(s.background.vars().count(), 2);
        assert_eq!(s.features[0].description, vec!["The kettle starts off."]);
        let [start, lock, never] = &s.expectations[..] else {
            panic!()
        };
        assert!(start.trigger.event.is_none() && start.trigger.changes.vars().count() == 1);
        assert_eq!(lock.overrides, vec![start.id]);
        assert!(never.is_invariant());
        assert_eq!(
            never.then.get(expectation_model::VarId(0)),
            Some(&Constraint::OneOf(expectation_model::Mask::from(0b011)))
        );

        let story = &s.stories[0];
        assert_eq!(story.narrative.len(), 2);
        let sc = &story.scenarios[0];
        assert_eq!(sc.name, "First cup");
        assert_eq!(sc.steps.len(), 2);
        assert!(
            sc.steps[1].action.event.is_some() && sc.steps[1].action.changes.vars().count() == 1
        );
        assert_eq!(sc.steps[1].steps[1].keyword, Keyword::And);
    }

    #[test]
    fn sections_nest_by_directory_and_layer_their_setup() {
        let vocab = "Suite: Sketch\nVocabulary:\n State: the tool is none | PEN\n State: the drawing has 0..100 shapes\n Event: the user presses PEN\n Event: the user clicks the canvas\nBackground:\n Given the tool is none\n And the drawing has 0 shapes\n";
        let tools = "Feature: Tools\n Expectation: PEN picks the pen\n  Given the tool is none\n  When the user presses PEN\n  Then the tool is PEN\n";
        let drawing = "Section: Drawing\n Everything here starts with the pen.\nBackground:\n Given the tool is PEN\nFeature: Shapes\n Expectation: Clicking adds a shape\n  Given the tool is PEN\n  When the user clicks the canvas\n  Then the drawing goes up by 1\n";
        let l = load_sources(
            "x",
            &[
                ("root.expect", vocab),
                ("tools.expect", tools),
                ("03-drawing/shapes.expect", drawing),
            ],
        );
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = &l.suite;
        assert_eq!(s.sections.len(), 2);
        let (root, drawing) = (&s.sections[0], &s.sections[1]);
        assert_eq!(
            (root.name.as_str(), drawing.name.as_str()),
            ("Sketch", "Drawing")
        );
        assert_eq!(drawing.slug, "drawing");
        assert_eq!(drawing.parent, Some(root.id));
        assert_eq!(
            drawing.description,
            vec!["Everything here starts with the pen."]
        );
        // The drawing section starts from the root's start with its own setup on top.
        assert_eq!(
            s.describe(&drawing.start),
            "the tool is PEN and the drawing has 0 shapes"
        );
        assert_eq!(s.feature(s.exp(ExpId(1)).feature).section, drawing.id);
        assert_eq!(
            s.exp(ExpId(1)).shifts,
            vec![(
                expectation_model::VarId(1),
                expectation_model::Shift::By(1.0)
            )]
        );
    }

    #[test]
    fn phrases_say_more_with_less() {
        let src = "Vocabulary:
 State: the tool is pan | PEN
   Set: pick the {value} tool
 State: the drawing has 0..100 shapes
 Event: the user presses PEN
   Say: press PEN
 Event: the user clicks the canvas
 Phrase: the user picks the pen
   Say: press PEN
   When the user presses PEN
 Phrase: the user draws two shapes
   Say: click the canvas twice
   When the user clicks the canvas
   When the user clicks the canvas
 Phrase: drawing has started
   Given the tool is PEN
   And the drawing has 0 shapes
Feature: F
 Expectation: A click adds a shape
  Given drawing has started
  When the user clicks the canvas
  Then the drawing has 1 shape
Story: S
 As an artist
 I want to draw
 Drawing starts on a blank canvas.
 When the user picks the pen
 When the user draws two shapes
 Then the drawing has 2 shapes
";
        let l = load_sources("t", &[("t.expect", src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = &l.suite;
        assert_eq!(s.vocabulary.events[0].say.as_deref(), Some("press PEN"));
        assert_eq!(
            s.vocabulary.variables[0].set.as_deref(),
            Some("pick the {value} tool")
        );
        assert_eq!(s.vocabulary.phrases.len(), 3);
        // A setup phrase in a Given is its facts.
        assert_eq!(s.exp(ExpId(0)).given.vars().count(), 2);
        let story = &s.stories[0];
        assert_eq!(story.narrative.len(), 2);
        assert_eq!(story.description, vec!["Drawing starts on a blank canvas."]);
        // Two written steps make three actions: the two-click phrase is one group of two.
        let steps = &story.scenarios[0].steps;
        assert_eq!(
            steps.iter().map(|st| st.group).collect::<Vec<_>>(),
            vec![1, 2, 2]
        );
        assert_eq!(
            steps[1].written.len(),
            2,
            "the When and the Then, as written"
        );
        assert!(steps[2].written.is_empty());
        assert_eq!(
            steps[2].checks.len(),
            1,
            "the Then checks after the last click"
        );
        assert!(matches!(
            steps[1].written[0].meaning,
            Some(expectation_model::Said::Phrase(_))
        ));
    }

    fn glossary_of(src: &str) -> Loaded {
        load_sources("t", &[("t.expect", src)])
    }

    #[test]
    fn a_term_can_name_outside_documentation() {
        let l = glossary_of(
            "Term: Account
  The customer's account within this domain.
  Reference: AccountResponse | https://api.example.com/docs/models/AccountResponse
Term: Plain
  No reference.
Term: Bare
  Reference: https://example.com/bare
",
        );
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let g = &l.suite.glossary;
        assert_eq!(g[0].name, "Account");
        assert_eq!(g[0].slug, "account");
        assert_eq!(
            g[0].description,
            vec!["The customer's account within this domain."]
        );
        let r = g[0].reference.as_ref().unwrap();
        assert_eq!(r.url, "https://api.example.com/docs/models/AccountResponse");
        assert_eq!(r.label.as_deref(), Some("AccountResponse"));
        assert!(g[1].reference.is_none());
        assert_eq!(
            g[2].reference.as_ref().unwrap().text(),
            "https://example.com/bare"
        );
    }

    #[test]
    fn unsafe_reference_urls_are_errors() {
        for url in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "data:text/html,hi",
            "file:///etc/passwd",
            "//example.com/x",
            "https://",
            "https://e.com/a b",
            "https://e.com/\"onclick=\"x",
            "https://e.com/<script>",
            "ftp://e.com/x",
            "",
        ] {
            let l = glossary_of(&format!("Term: T\n  Reference: L | {url}\n"));
            assert!(l.has_errors(), "{url:?} should be refused");
            assert!(l.suite.glossary[0].reference.is_none());
        }
    }

    #[test]
    fn an_expectation_can_be_pending() {
        let body = "Vocabulary:
 State: the kettle is off | heating
 Event: the user presses start
Feature: F
  Expectation: A
    Status: pending
    Given the kettle is off
    When the user presses start
    Then the kettle is heating
  Expectation: B
    Given the kettle is heating
    When the user presses start
    Then the kettle is off
";
        let l = glossary_of(body);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        assert!(l.suite.expectations[0].pending);
        assert!(!l.suite.expectations[1].pending);
        assert!(glossary_of(&body.replace("Status: pending", "Status: later")).has_errors());
        assert!(glossary_of("Term: T\n  Status: pending\n").has_errors());
    }

    #[test]
    fn a_reference_belongs_in_a_term_once() {
        assert!(glossary_of("Reference: https://e.com/x\n").has_errors());
        assert!(
            glossary_of("Term: T\n  Reference: https://e.com/a\n  Reference: https://e.com/b\n")
                .has_errors()
        );
    }

    #[test]
    fn docs_lines_say_what_the_reader_sees() {
        let src = "Vocabulary:
 State: the kettle is off | dry
   Shows: dry: the display says DRY
 State: the drawing has 0..650 shapes
   Shows: the counter reads {value} SHAPES
 State: the ink is 0..100 %
   Shows: at least 99 %: the ink is full
 Event: the user starts the kettle
Term: display
  The panel on the front of the kettle.
Feature: F
  When the kettle is off, Space starts it.
  Expectation: E
    Docs: hidden
    Given the kettle is off
    When the user starts the kettle
    Then the kettle is dry
";
        let l = load_sources("t", &[("t.expect", src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = &l.suite;
        let v = &s.vocabulary;
        let shown = |step: &str| match step::resolve(step, &expectation_model::Span::new("t", 1), v)
        {
            Ok(step::Meaning::Fact(f)) => v.var(f.var).shown(&f.constraint),
            _ => panic!("{step} isn't a state"),
        };
        assert_eq!(
            shown("the kettle is dry").as_deref(),
            Some("the display says DRY")
        );
        assert_eq!(shown("the kettle is off"), None);
        assert_eq!(
            shown("the drawing has 3 shapes").as_deref(),
            Some("the counter reads 3 SHAPES")
        );
        assert_eq!(
            shown("the ink is at least 99 %").as_deref(),
            Some("the ink is full")
        );
        assert_eq!(s.glossary[0].name, "display");
        // A "When" line in a feature's description is prose: features hold no steps.
        assert_eq!(
            s.features[0].description,
            vec!["When the kettle is off, Space starts it."]
        );
        assert!(s.expectations[0].hidden);
    }

    const PLATFORMS: &str = "Suite: Sketch
Vocabulary:
  Platform: desktop | iOS
  State: the door is locked | unlocked
    Shows: unlocked: the UNLOCKED light comes on
    Shows[iOS]: unlocked: the UNLOCKED badge turns green
  State: the tool is pan | PEN
  Event: the user unlocks the door
    Say: press UNLOCK
    Say[iOS]: tap UNLOCK
  Phrase: the app is open
    Say: open it on the Mac
    Given the door is locked
    And the tool is pan
  Phrase[iOS]: the app is open
    Say: open the app on the phone
    Given the door is locked
Background:
  Given the app is open

Feature: Unlocking
  Expectation: UNLOCK unlocks
    Given the door is locked
    When the user unlocks the door
    Then the door is unlocked

Feature: Drawing
  On: desktop
  Expectation: PEN picks the pen
    Given the tool is pan
    When the user unlocks the door
    Then the tool is PEN
";

    #[test]
    fn a_platform_reads_its_own_variants() {
        let sources = [("s.expect", PLATFORMS)];
        let desktop = load_sources_for("s", &sources, None);
        assert!(!desktop.has_errors(), "{}", desktop.render_diagnostics());
        let s = &desktop.suite;
        assert_eq!(
            (s.platforms.clone(), s.platform.as_deref()),
            (vec!["desktop".into(), "iOS".into()], Some("desktop"))
        );
        assert_eq!(s.vocabulary.events[0].say.as_deref(), Some("press UNLOCK"));
        assert_eq!(s.expectations.len(), 2);
        assert_eq!(
            s.background.vars().count(),
            2,
            "the plain phrase sets the tool too"
        );

        let ios = load_sources_for("s", &sources, Some("iOS"));
        assert!(!ios.has_errors(), "{}", ios.render_diagnostics());
        let s = &ios.suite;
        assert_eq!(s.platform.as_deref(), Some("iOS"));
        assert_eq!(s.vocabulary.events[0].say.as_deref(), Some("tap UNLOCK"));
        assert_eq!(
            s.vocabulary.phrases.len(),
            1,
            "one `the app is open`, the iOS one"
        );
        assert_eq!(
            s.vocabulary.phrases[0].say.as_deref(),
            Some("open the app on the phone")
        );
        assert_eq!(
            s.background.vars().count(),
            1,
            "iOS has no tool in its start"
        );
        assert_eq!(s.expectations.len(), 1, "Drawing is on desktop only");
        let shown = s.vocabulary.variables[0]
            .shows
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>();
        assert_eq!(shown, vec!["the UNLOCKED badge turns green"]);
    }

    #[test]
    fn platform_mistakes_are_reported() {
        let vocab = "Vocabulary:\n Platform: desktop | iOS\n State: the door is locked | unlocked\n Event: the user unlocks the door\n";
        let with = |rest: &str| format!("{vocab}{rest}");
        assert_eq!(
            errors(&with("Event: x\n Say[watch]: tap\n")),
            vec!["unknown-platform"]
        );
        assert_eq!(
            errors(&with("Event: y\n Say[desktop]: tap\n")),
            vec!["default-platform"]
        );
        assert_eq!(
            errors(&with("Feature: F\n On: Android\n")),
            vec!["unknown-platform"]
        );
        assert_eq!(errors("Feature: F\n On: iOS\n"), vec!["unknown-platform"]);
        let l = load_sources_for("t", &[("t.expect", vocab)], Some("Android"));
        assert_eq!(
            l.diagnostics
                .iter()
                .map(|d| d.code)
                .filter(|c| *c != "unused-word")
                .collect::<Vec<_>>(),
            vec!["unknown-platform"]
        );
    }

    fn errors(src: &str) -> Vec<&'static str> {
        let l = load_sources("t", &[("t.expect", src)]);
        l.diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn reports_mistakes() {
        let vocab =
            "Vocabulary:\n State: the kettle is off | heating\n Event: the user presses reset\n";
        let with = |rest: &str| format!("{vocab}{rest}");
        assert_eq!(
            errors(&with(
                "Feature: F\n Expectation: E\n  Given the kettle is heating\n"
            )),
            vec!["no-then"]
        );
        assert_eq!(
            errors(&with(
                "Feature: F\n Expectation: E\n  Then the kettle is boiling\n"
            )),
            vec!["bad-value"]
        );
        assert_eq!(
            errors(&with(
                "Feature: F\n Expectation: E\n  Then the teapot is heating\n"
            )),
            vec!["unknown-step"]
        );
        assert_eq!(
            errors(&with(
                "Feature: F\n Expectation: E\n  Given the kettle is heating\n  And the kettle is off\n  Then the kettle is heating\n"
            )),
            vec!["contradiction"]
        );
        assert_eq!(
            errors(&with(
                "Feature: F\n Expectation: E\n  Then the user presses reset\n"
            )),
            vec!["misplaced-event"]
        );
        assert_eq!(
            errors(&with(
                "Feature: F\n Expectation: E\n  Overrides: Nope\n  Then the kettle is heating\n"
            )),
            vec!["bad-override"]
        );
        assert_eq!(errors(&with("Expectation: E\n")), vec!["syntax"]);
        assert_eq!(
            errors(&with("Story: S\n Then the kettle is heating\n")),
            vec!["syntax", "empty-story"]
        );
        let vacuous = load_sources(
            "t",
            &[(
                "t.expect",
                &with(
                    "Feature: F\n Expectation: E\n  When the kettle is off or heating\n  Then the kettle is heating\n",
                ),
            )],
        );
        assert_eq!(
            vacuous
                .diagnostics
                .iter()
                .map(|d| d.code)
                .filter(|c| *c != "unused-word")
                .collect::<Vec<_>>(),
            vec!["says-nothing"]
        );
        let typo = load_sources(
            "t",
            &[(
                "t.expect",
                &with("Feature: F\n Expectation: E\n  Gvien the kettle is heating\n"),
            )],
        );
        let codes: Vec<_> = typo
            .diagnostics
            .iter()
            .map(|d| d.code)
            .filter(|c| *c != "unused-word")
            .collect();
        assert_eq!(codes, vec!["maybe-step", "no-then"]);
    }

    const LAMP: &str = "
Vocabulary:
  State: the lamp is off | on
  Event: the user flips the switch
  Event: the user hits the lamp
Background:
  Given the lamp is off
Feature: Switching
  Approval: approved
  The switch turns the lamp on.
  Expectation: Flip on
    Given the lamp is off
    When the user flips the switch
    Then the lamp is on
  Expectation: Flip off
    Approval: proposed
    Given the lamp is on
    When the user flips the switch
    Then the lamp is off
Feature: Smashing
  Hitting it.
  Expectation: Smash
    Approval: approved
    Given the lamp is on
    When the user hits the lamp
    Then the lamp is off
Feature: Dusting
  Approval: proposed
  Expectation: Dust
    Given the lamp is on
    When the user hits the lamp
    Then the lamp is on
Story: Light it
  Approval: approved
  Scenario: x
    When the user flips the switch
    Then the lamp is on
Story: Draft
  Scenario: x
    When the user flips the switch
    Then the lamp is on
";

    #[test]
    fn approval_marks_nothing_by_itself() {
        let l = load_sources_with("S", &[("s.expect", LAMP)], None, false);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        assert_eq!(l.suite.expectations.len(), 4);
        assert_eq!(l.suite.stories.len(), 2);
    }

    #[test]
    fn only_approved_keeps_what_is_approved_and_what_it_inherits() {
        let l = load_sources_with("S", &[("s.expect", LAMP)], None, true);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let names = |v: Vec<&str>| v.join(", ");
        // The feature's approval is inherited, an expectation's own wins, and an unmarked
        // feature stays for the expectation that is approved but loses its description.
        assert_eq!(
            names(
                l.suite
                    .expectations
                    .iter()
                    .map(|e| e.name.as_str())
                    .collect()
            ),
            "Flip on, Smash"
        );
        let feature = |n: &str| l.suite.features.iter().find(|f| f.name == n);
        assert!(!feature("Switching").unwrap().description.is_empty());
        assert!(feature("Smashing").unwrap().description.is_empty());
        assert!(feature("Dusting").is_none());
        assert_eq!(l.suite.stories.len(), 1);
        assert_eq!(l.suite.stories[0].name, "Light it");
    }

    #[test]
    fn a_suite_without_approvals_has_an_empty_approved_part() {
        let src = LAMP
            .replace("Approval: approved", "")
            .replace("Approval: proposed", "");
        let l = load_sources_with("S", &[("s.expect", &src)], None, true);
        assert!(l.suite.features.is_empty() && l.suite.stories.is_empty());
    }

    #[test]
    fn approval_must_make_sense() {
        let err = |src: &str| {
            let l = load_sources_with("S", &[("s.expect", src)], None, false);
            l.render_diagnostics()
        };
        let head =
            "Vocabulary:\n  State: the lamp is off | on\n  Event: the user flips the switch\n";
        let bad = |extra: &str| err(&format!("{head}{extra}"));
        assert!(bad("Feature: F\n  Approval: maybe\n").contains("`approved` or `proposed`"));
        assert!(
            bad("Feature: F\n  Approval: approved\n  Approval: proposed\n").contains("given once")
        );
        assert!(bad("Approval: approved\n").contains("belongs right under"));
        assert!(
            bad("Feature: F\n  Approval: proposed\n  Expectation: E\n    Approval: approved\n    Given the lamp is off\n    When the user flips the switch\n    Then the lamp is on\n")
                .contains("approval-conflict")
        );
    }

    #[test]
    fn an_approved_expectation_cannot_override_one_that_is_not() {
        let src = LAMP.replace(
            "  Expectation: Smash\n",
            "  Expectation: Smash\n    Overrides: Dust\n",
        );
        let l = load_sources_with("S", &[("s.expect", &src)], None, true);
        assert!(l.render_diagnostics().contains("approval-dependency"));
        // The full suite is fine with it.
        assert!(!load_sources_with("S", &[("s.expect", &src)], None, false).has_errors());
    }

    const ROOT: &str = "Vocabulary:\n  Scopes: sections\n  State: the user is signed in | out\n  Event: the user signs out\nBackground:\n  Given the user is signed in\n";

    /// A section's file: its own lamp (`words` are its values) and one expectation about it.
    fn area(words: &str, tag: &str) -> String {
        format!(
            "Vocabulary:\n  State: the lamp is {words}\n  Event: the user flips the switch\nBackground:\n  Given the lamp is on\nFeature: Lamp {tag}\n  Expectation: Flip {tag}\n    Given the lamp is on\n    When the user flips the switch\n    Then the lamp is off\n"
        )
    }

    fn codes(l: &Loaded) -> Vec<&'static str> {
        l.diagnostics.iter().map(|d| d.code).collect()
    }

    fn error_codes(l: &Loaded) -> Vec<&'static str> {
        l.diagnostics
            .iter()
            .filter(|d| d.severity == expectation_model::diagnostic::Severity::Error)
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn without_scopes_the_same_word_in_two_sections_is_one_word_and_warns() {
        let (a, b) = (area("on | off", "a"), area("on | off", "b"));
        let l = load_sources("S", &[("a/a.expect", &a), ("b/b.expect", &b)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        assert_eq!(l.suite.vocabulary.variables.len(), 1);
        assert!(
            codes(&l).contains(&"vocabulary-collision"),
            "{:?}",
            codes(&l)
        );
    }

    #[test]
    fn scoped_sections_can_declare_the_same_word_differently() {
        let (a, b) = (area("on | off", "a"), area("on | off | broken", "b"));
        let l = load_sources(
            "S",
            &[
                ("vocab.expect", ROOT),
                ("a/a.expect", &a),
                ("b/b.expect", &b),
            ],
        );
        assert!(error_codes(&l).is_empty(), "{}", l.render_diagnostics());
        assert!(!codes(&l).contains(&"vocabulary-collision"));
        let v = &l.suite.vocabulary;
        let lamps: Vec<_> = v.variables.iter().filter(|v| v.key == "lamp").collect();
        assert_eq!(
            lamps.iter().map(|v| v.scope.as_deref()).collect::<Vec<_>>(),
            vec![Some("a"), Some("b")]
        );
        // Each expectation is about its own section's lamp.
        let scopes: Vec<_> = l
            .suite
            .expectations
            .iter()
            .map(|e| v.var(e.given.vars().next().unwrap()).scope.clone())
            .collect();
        assert_eq!(scopes, vec![Some("a".to_string()), Some("b".to_string())]);
    }

    #[test]
    fn scoped_sections_share_the_words_in_the_top_directory() {
        let shared = |tag: &str| {
            format!(
                "Feature: Out {tag}\n  Expectation: Sign out {tag}\n    Given the user is signed in\n    When the user signs out\n    Then the user is out\n"
            )
        };
        let (a, b) = (
            format!("{}{}", area("on | off", "a"), shared("a")),
            format!("{}{}", area("on | off", "b"), shared("b")),
        );
        let l = load_sources(
            "S",
            &[
                ("vocab.expect", ROOT),
                ("a/a.expect", &a),
                ("b/b.expect", &b),
            ],
        );
        assert!(error_codes(&l).is_empty(), "{}", l.render_diagnostics());
        // One shared user state, and a lamp each.
        let v = &l.suite.vocabulary;
        assert_eq!(v.variables.iter().filter(|v| v.key == "user").count(), 1);
        assert_eq!(v.variables.iter().filter(|v| v.key == "lamp").count(), 2);
    }

    #[test]
    fn the_same_word_declared_alike_in_two_sections_suggests_sharing_it() {
        let (a, b) = (area("on | off", "a"), area("on | off", "b"));
        let l = load_sources(
            "S",
            &[
                ("vocab.expect", ROOT),
                ("a/a.expect", &a),
                ("b/b.expect", &b),
            ],
        );
        let dup: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.code == "duplicate-word")
            .collect();
        assert_eq!(dup.len(), 1, "{}", l.render_diagnostics());
        // Declared differently, they are two words and nothing is said.
        let c = area("on | off | broken", "b");
        let l = load_sources(
            "S",
            &[
                ("vocab.expect", ROOT),
                ("a/a.expect", &a),
                ("b/b.expect", &c),
            ],
        );
        assert!(!codes(&l).contains(&"duplicate-word"));
    }

    #[test]
    fn a_scoped_word_is_used_only_by_its_own_section() {
        // «b» declares a lamp and never uses it, while «a» uses its own.
        let a = area("on | off", "a");
        let b = "Vocabulary:\n  State: the lamp is on | off\n";
        let l = load_sources(
            "S",
            &[
                ("vocab.expect", ROOT),
                ("a/a.expect", &a),
                ("b/b.expect", b),
            ],
        );
        let unused: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.code == "unused-word" && d.message.contains("lamp"))
            .collect();
        assert_eq!(unused.len(), 1, "{}", l.render_diagnostics());
    }

    #[test]
    fn a_word_of_another_section_is_not_visible() {
        let b = "Feature: B\n  Expectation: Hit\n    Given the lamp is on\n    When the user flips the switch\n    Then the lamp is off\n";
        let a = area("on | off", "a");
        let l = load_sources(
            "S",
            &[
                ("vocab.expect", ROOT),
                ("a/a.expect", &a),
                ("b/b.expect", b),
            ],
        );
        assert!(
            codes(&l).contains(&"unknown-step"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn a_scoped_word_cannot_shadow_a_shared_one() {
        let a = "Vocabulary:\n  State: the user is signed in | out\n";
        let l = load_sources("S", &[("vocab.expect", ROOT), ("a/a.expect", a)]);
        assert!(
            codes(&l).contains(&"vocabulary-shadow"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn scopes_belongs_in_the_top_directory_and_says_sections() {
        let l = load_sources("S", &[("a/a.expect", "Vocabulary:\n  Scopes: sections\n")]);
        assert!(l.render_diagnostics().contains("top directory"));
        let l = load_sources("S", &[("a.expect", "Vocabulary:\n  Scopes: teams\n")]);
        assert!(l.render_diagnostics().contains("can only say `sections`"));
    }

    #[test]
    fn two_different_says_for_one_word_warn_and_the_first_wins() {
        let decl = |say: &str| {
            format!(
                "Vocabulary:\n  State: the lamp is on | off\n    Set: {say}\n  Event: the user flips the switch\n    Say: {say}\n"
            )
        };
        let (a, b) = (decl("press the button"), decl("press N"));
        let l = load_sources("S", &[("a/a.expect", &a), ("b/b.expect", &b)]);
        let says = l
            .diagnostics
            .iter()
            .filter(|d| d.code == "conflicting-say")
            .count();
        assert_eq!(says, 2, "{}", l.render_diagnostics());
        assert_eq!(
            l.suite.vocabulary.events[0].say.as_deref(),
            Some("press the button")
        );
        // The same Say twice is fine, and scoped words don't meet.
        let l = load_sources("S", &[("a/a.expect", &a), ("b/b.expect", &a)]);
        assert!(!codes(&l).contains(&"conflicting-say"));
        let root = "Vocabulary:\n  Scopes: sections\n";
        let l = load_sources(
            "S",
            &[("v.expect", root), ("a/a.expect", &a), ("b/b.expect", &b)],
        );
        assert!(
            !codes(&l).contains(&"conflicting-say"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn platforms_can_say_what_they_are() {
        let src = "Vocabulary:\n  Platform: desktop | iOS\n    About: desktop: the app on a computer\n    About: iOS: the app on an iPad\n";
        let l = load_sources("S", &[("s.expect", src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        assert_eq!(
            l.suite.platform_about,
            vec![
                ("desktop".to_string(), "the app on a computer".to_string()),
                ("iOS".to_string(), "the app on an iPad".to_string())
            ]
        );
        let bad = src.replace("About: iOS:", "About: Android:");
        assert!(codes(&load_sources("S", &[("s.expect", &bad)])).contains(&"unknown-platform"));
        let bad = src.replace("About: iOS: the app on an iPad", "About: iOS");
        assert!(load_sources("S", &[("s.expect", &bad)]).has_errors());
    }

    #[test]
    fn a_phrase_can_use_a_phrase_written_after_it() {
        let src = |order: [&str; 2]| {
            format!(
                "Vocabulary:\n  State: the lamp is on | off\n  State: the dial is 0..100 %\n{}{}Background:\n  Given the lamp is off\n",
                order[0], order[1]
            )
        };
        let outer =
            "  Phrase: the lamp is ready\n    Given the lamp is off\n    And the dial is zero\n";
        let inner = "  Phrase: the dial is zero\n    Given the dial is 0 %\n";
        // Either order reads the same.
        for order in [[outer, inner], [inner, outer]] {
            let l = load_sources("S", &[("s.expect", &src(order))]);
            assert!(!l.has_errors(), "{}", l.render_diagnostics());
            assert_eq!(l.suite.vocabulary.phrases.len(), 2);
        }
        // Two phrases that use each other can't be read.
        let a = "  Phrase: a\n    Given b\n";
        let b = "  Phrase: b\n    Given a\n";
        let l = load_sources("S", &[("s.expect", &src([a, b]))]);
        assert!(l.has_errors());
        assert!(
            codes(&l).contains(&"unknown-step"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn words_nothing_uses_are_reported() {
        let src = "Vocabulary:\n  State: the lamp is on | off\n  State: the fuse is ok | blown\n  Event: the user flips the switch\n  Event: the user kicks the wall\n  Phrase: the lamp is lit\n    Given the lamp is on\n  Phrase: the room is dark\n    Given the lamp is off\nBackground:\n  Given the room is dark\nFeature: F\n  Expectation: Flip\n    Given the room is dark\n    When the user flips the switch\n    Then the lamp is on\n";
        let l = load_sources("S", &[("s.expect", src)]);
        let unused: Vec<String> = l
            .diagnostics
            .iter()
            .filter(|d| d.code == "unused-word")
            .map(|d| d.message.clone())
            .collect();
        assert_eq!(
            unused,
            vec![
                "the state «the fuse» is declared but no step uses it",
                "the event «the user kicks the wall» is declared but no step uses it",
                "the phrase «the lamp is lit» is declared but no step uses it",
            ],
            "{}",
            l.render_diagnostics()
        );
    }

    const KETTLE: &str = "\
Vocabulary:
  State: the kettle is off | heating
  State: the dial is 0..100 %
    Shows: over 50 %: the light is red
  Event: the user starts the kettle
Background:
  Given the kettle is off
  And the dial is 0 %
Feature: F
  Expectation: Start
    Given the kettle is off
    When the user starts the kettle
    Then the kettle is heating
";

    #[test]
    fn a_comment_after_a_line_is_named() {
        let src = KETTLE.replace(
            "State: the kettle is off | heating",
            "State: the kettle is off | heating   # the two it can be",
        );
        let l = load_sources("t", &[("t.expect", &src)]);
        let d = l
            .diagnostics
            .iter()
            .find(|d| d.code == "trailing-comment")
            .expect("a trailing-comment warning");
        assert_eq!(d.labels[0].span.line, 2);
        // An instruction can hold a `#` of its own.
        let src = KETTLE.replace(
            "Event: the user starts the kettle",
            "Event: the user starts the kettle\n    Say: press # to start",
        );
        let l = load_sources("t", &[("t.expect", &src)]);
        assert!(l.diagnostics.iter().all(|d| d.code != "trailing-comment"));
    }

    #[test]
    fn a_story_introduction_can_start_with_when() {
        let src = format!(
            "{KETTLE}Story: First cup
  As a tea drinker
  I want hot water

  When you first unpack the kettle, it is off.

  Scenario: Start it
    When the user starts the kettle
    Then the kettle is heating
"
        );
        let l = load_sources("t", &[("t.expect", &src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let story = &l.suite.stories[0];
        assert_eq!(
            story.description,
            vec!["When you first unpack the kettle, it is off."]
        );
        assert_eq!(story.scenarios.len(), 1);
    }

    #[test]
    fn shows_reads_a_comparison_as_steps_do() {
        let l = load_sources("t", &[("t.expect", KETTLE)]);
        assert!(
            l.diagnostics.iter().all(|d| d.code != "shows-what"),
            "{}",
            l.render_diagnostics()
        );
        let v = &l.suite.vocabulary;
        let shown = |step: &str| match step::resolve(step, &expectation_model::Span::new("t", 1), v)
        {
            Ok(step::Meaning::Fact(f)) => v.var(f.var).shown(&f.constraint),
            _ => panic!("{step} isn't a state"),
        };
        assert_eq!(
            shown("the dial is above 50 %").as_deref(),
            Some("the light is red")
        );
    }

    fn screens(n: usize) -> String {
        (0..n)
            .map(|i| format!("s{i}"))
            .collect::<Vec<_>>()
            .join(" | ")
    }

    #[test]
    fn a_state_can_have_hundreds_of_values() {
        let src = format!(
            "Vocabulary:\n  State: the screen is {}\n  Event: the user goes on\nBackground:\n  Given the screen is s0\nFeature: F\n  Expectation: Far along\n    Given the screen is s199\n    When the user goes on\n    Then the screen is s200 or s255\n",
            screens(256)
        );
        let l = load_sources("t", &[("t.expect", &src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let e = &l.suite.expectations[0];
        let var = &l.suite.vocabulary.variables[0];
        assert_eq!(
            var.predicate(e.then.get(var.id).unwrap()),
            "is s200 or s255"
        );
        let too_many = src.replace(&screens(256), &screens(257));
        let l = load_sources("t", &[("t.expect", &too_many)]);
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.code == "bad-state" && d.message.contains("at most 256"))
        );
    }

    #[test]
    fn a_state_declared_wrong_is_one_error_not_one_per_step() {
        let src = "Vocabulary:\n  State: the screen is home\n  Event: the user goes on\nBackground:\n  Given the screen is home\nFeature: F\n  Expectation: One\n    Given the screen is home\n    When the user goes on\n    Then the screen is home\n  Expectation: Two\n    Given the screen is home\n    When the user goes on\n    Then the dial is up\n";
        let l = load_sources("t", &[("t.expect", src)]);
        // The declaration's error, and the step that is unknown for its own reasons.
        assert_eq!(
            error_codes(&l),
            vec!["bad-state", "unknown-step"],
            "{}",
            l.render_diagnostics()
        );
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.message.contains("the dial is up"))
        );
    }

    #[test]
    fn an_allow_reaches_its_directory_or_its_item() {
        use expectation_model::Reach;
        let src = "Section: Cart\n  Allow: big-feature\nVocabulary:\n  State: the cart is empty | full\n  Event: the user adds\nFeature: A\n  Allow: untested\n  Expectation: A1\n    When the user adds\n    Then the cart is full\n  Expectation: A2\n    Allow: unreachable\n    Given the cart is full\n    When the user adds\n    Then the cart is full\n\nFeature: B\n  Expectation: B1\n    When the user adds\n    Then the cart is full\nStory: S\n  Allow: short-story\n  When the user adds\n  Then the cart is full\n";
        let l = load_sources("t", &[("cart/c.expect", src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let reach: Vec<(&str, &Reach)> = l
            .suite
            .allows
            .iter()
            .map(|a| (a.codes[0].as_str(), &a.reach))
            .collect();
        let lines = |from, to| Reach::Lines {
            file: "cart/c.expect".into(),
            from,
            to,
        };
        assert_eq!(
            reach,
            vec![
                ("big-feature", &Reach::Directory("cart".into())),
                // The feature and its expectations, up to the next feature.
                ("untested", &lines(6, 16)),
                // The expectation alone.
                ("unreachable", &lines(11, 16)),
                ("short-story", &lines(21, u32::MAX)),
            ]
        );
        let bad = load_sources(
            "t",
            &[(
                "t.expect",
                "Allow: untested\nVocabulary:\n  Allow: Untested\n",
            )],
        );
        assert_eq!(error_codes(&bad), vec!["syntax", "syntax"]);
    }

    const PLANS: &str = "Vocabulary:
  State: the plan is basic | pro | team
  State: the price is low | high
  Event: the user opens checkout
Background:
  Given the plan is basic
  And the price is low
";

    #[test]
    fn examples_make_one_expectation_or_story_per_row() {
        let src = format!(
            "{PLANS}Feature: Prices
  Expectation: The <plan> plan's price
    Given the plan is <plan>
    When the user opens checkout
    Then the price is <price>
    Examples:
      | plan  | price |
      | pro   | high  |
      | team  | high  |
  Expectation: Checking out keeps the plan
    Given the plan is <plan>
    When the user opens checkout
    Then the plan is <plan>
    Examples:
      | plan |
      | pro  |
Story: Paying for <plan>
  Given the plan is <plan>
  When the user opens checkout
  Then the price is <price>
  Examples:
    | plan | price |
    | pro  | high  |
    | team | high  |
"
        );
        let l = load_sources("t", &[("t.expect", &src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let names: Vec<(&str, u32)> = l
            .suite
            .expectations
            .iter()
            .map(|e| (e.name.as_str(), e.span.line))
            .collect();
        // Named by filling in the title, or by the row after it; each is where its row is.
        assert_eq!(
            names,
            vec![
                ("The pro plan's price", 15),
                ("The team plan's price", 16),
                ("Checking out keeps the plan (pro)", 23),
            ]
        );
        let stories: Vec<&str> = l.suite.stories.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(stories, vec!["Paying for pro", "Paying for team"]);
        assert_eq!(l.suite.stories[1].scenarios[0].name, "Paying for team");
    }

    #[test]
    fn a_table_that_does_not_fit_its_steps_says_so() {
        let load = |table: &str| {
            let src = format!(
                "{PLANS}Feature: Prices
  Expectation: The <plan> plan's price
    Given the plan is <plan>
    When the user opens checkout
    Then the price is <cost>
    Examples:
{table}"
            );
            load_sources("t", &[("t.expect", &src)])
        };
        // A column the steps don't have: said once, not once per row.
        let l = load("      | plan | price |\n      | pro  | high  |\n      | team | high  |\n");
        let missing: Vec<&str> = l
            .diagnostics
            .iter()
            .filter(|d| d.code == "examples")
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            missing,
            vec![
                "nothing says `<price>`, so the column `price` changes nothing",
                "the Examples have no column `cost`",
            ],
            "{}",
            l.render_diagnostics()
        );
        // A row too short, and a table with no rows.
        let l = load("      | plan | cost |\n      | pro |\n");
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.message == "this row has 1 values for 2 columns")
        );
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.message.starts_with("`Examples:` needs a table"))
        );
        // A bad value in a row points at the row.
        let l = load("      | plan | cost |\n      | pro  | free |\n");
        let bad = l.diagnostics.iter().find(|d| d.is_error()).unwrap();
        assert_eq!(bad.labels[0].span.line, 15, "{}", l.render_diagnostics());
    }

    #[test]
    fn a_platform_group_stands_for_its_platforms() {
        let src = "Vocabulary:
  Platform: web | iOS | android
  Platform group: mobile = iOS | android
  State: the door is locked | unlocked
  Event: the user unlocks the door
    Say: click UNLOCK
    Say[mobile]: tap UNLOCK
    Say[android]: press UNLOCK
Background:
  Given the door is locked
Feature: Touch
  On: mobile
  Expectation: Unlocking
    Given the door is locked
    When the user unlocks the door
    Then the door is unlocked
";
        let read = |p: Option<&str>| {
            let l = load_sources_for("t", &[("t.expect", src)], p);
            assert!(!l.has_errors(), "{}", l.render_diagnostics());
            (
                l.suite.vocabulary.events[0].say.clone().unwrap(),
                l.suite.expectations.len(),
            )
        };
        assert_eq!(read(None), ("click UNLOCK".into(), 0));
        assert_eq!(read(Some("iOS")), ("tap UNLOCK".into(), 1));
        // A platform's own line beats its group's.
        assert_eq!(read(Some("android")), ("press UNLOCK".into(), 1));

        // A group with the default in it applies there too.
        let touch = src.replace("Say[mobile]", "Say[touch]").replace(
            "  State: the door",
            "  Platform group: touch = web | iOS\n  State: the door",
        );
        let l = load_sources("t", &[("t.expect", &touch)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        assert_eq!(
            l.suite.vocabulary.events[0].say.as_deref(),
            Some("tap UNLOCK")
        );

        let bad = src.replace("iOS | android\n  State", "iOS | windows\n  State");
        let l = load_sources("t", &[("t.expect", &bad)]);
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.message == "no platform called `windows`"),
            "{}",
            l.render_diagnostics()
        );
    }

    #[test]
    fn an_id_names_one_thing_and_each_row_gets_its_own() {
        let src = format!(
            "{PLANS}Feature: Prices
  Id: PRICES
  Expectation: The <plan> plan's price
    Id: PRICE-1
    Given the plan is <plan>
    When the user opens checkout
    Then the price is <price>
    Examples:
      | plan  | price |
      | pro   | high  |
      | team  | high  |
Story: Paying
  Id: pay
  Given the plan is pro
  When the user opens checkout
  Then the price is high
"
        );
        let l = load_sources("t", &[("t.expect", &src)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = &l.suite;
        assert_eq!(s.features[0].stable_id.as_deref(), Some("PRICES"));
        let ids: Vec<_> = s
            .expectations
            .iter()
            .map(|e| e.stable_id.as_deref())
            .collect();
        assert_eq!(
            ids,
            vec![Some("PRICE-1-pro-high"), Some("PRICE-1-team-high")]
        );
        assert_eq!(s.stories[0].stable_id.as_deref(), Some("pay"));
        // The table, as written, for the docs; each copy says which row it is.
        assert_eq!(s.tables.len(), 1);
        assert_eq!(s.tables[0].title, "The <plan> plan's price");
        assert_eq!(s.tables[0].columns, vec!["plan", "price"]);
        assert_eq!(
            s.expectations[1].row.as_ref().map(|r| r.values.clone()),
            Some(vec!["team".to_string(), "high".to_string()])
        );

        // An id is used once in the whole suite, whatever names it, ignoring case.
        let twice = src.replace("Id: pay", "Id: prices");
        let l = load_sources("t", &[("t.expect", &twice)]);
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.code == "duplicate" && d.message.contains("prices")),
            "{}",
            l.render_diagnostics()
        );
        let bad = src.replace("Id: pay", "Id: pay now");
        let l = load_sources("t", &[("t.expect", &bad)]);
        assert!(l.diagnostics.iter().any(|d| d.code == "syntax"));
    }

    #[test]
    fn the_nearest_owner_owns_what_is_under_it() {
        let root = "Suite: Shop\n  Owner: @web-platform\nVocabulary:\n  State: the cart is empty | full\n  Event: the user adds\n";
        let cart = "Section: Cart\n  Owner: @checkout\nFeature: Adding\n  Expectation: Adding fills it\n    When the user adds\n    Then the cart is full\n  Expectation: Adding again\n    Owner: @cart-team, @checkout\n    Given the cart is full\n    When the user adds\n    Then the cart is full\n";
        let l = load_sources("t", &[("shop.expect", root), ("cart/c.expect", cart)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let owner = |name: &str| {
            let e = l
                .suite
                .expectations
                .iter()
                .find(|e| e.name == name)
                .unwrap();
            l.suite.owner_at(&e.span).unwrap().names.join(" ")
        };
        assert_eq!(owner("Adding fills it"), "@checkout");
        assert_eq!(owner("Adding again"), "@cart-team @checkout");
        assert_eq!(
            l.suite
                .owner_at(&l.suite.vocabulary.events[0].span)
                .unwrap()
                .names,
            vec!["@web-platform"]
        );
        assert_eq!(
            l.suite.all_owners(),
            vec!["@web-platform", "@checkout", "@cart-team"]
        );
        let twice = cart.replace("Owner: @checkout\n", "Owner: @checkout\n  Owner: @cart\n");
        let l = load_sources("t", &[("shop.expect", root), ("cart/c.expect", &twice)]);
        assert_eq!(error_codes(&l), vec!["syntax"]);
    }
}
