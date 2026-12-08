//! Running some of a suite's tests: by section, by tag, by title. The rest are not run, and a
//! partial run doesn't throw away what an earlier run saved for them.

use expectation_harness::{Acceptance, Bindings, RunOptions};
use expectation_story::{Report, Selection, Status, plan_tags};

const ROOT: &str = "
Suite: Lamp
  Tags: lamp
Vocabulary:
  State: the lamp is off | on
  State: the dimmer is low | high
  Event: the user flips the switch
  Event: the user turns the dimmer
Background:
  Given the lamp is off
  And the dimmer is low
";

const SWITCH: &str = "
Section: Switch
  Tags: smoke
  Owner: @hardware
Feature: Switch
  Expectation: Flipping turns it on
    Given the lamp is off
    When the user flips the switch
    Then the lamp is on
Story: Light
  Tags: release
  When the user flips the switch
  Then the lamp is on
";

const DIMMER: &str = "
Section: Dimmer
Feature: Dimmer
  Tags: slow
  Expectation: Turning the dimmer brightens it
    Given the dimmer is low
    When the user turns the dimmer
    Then the dimmer is high
  Expectation: Turning it again keeps it bright
    Tags: Edge
    Owner: @dimmers
    Given the dimmer is high
    When the user turns the dimmer
    Then the dimmer is high
";

#[derive(Clone, Default)]
struct Lamp {
    on: bool,
    high: bool,
}

fn lamp() -> Acceptance {
    let loaded = expectation_language::load_sources(
        "lamp",
        &[
            ("lamp.expect", ROOT),
            ("01-switch/s.expect", SWITCH),
            ("02-dimmer/d.expect", DIMMER),
        ],
    );
    assert!(!loaded.has_errors(), "{}", loaded.render_diagnostics());
    Acceptance::from_loaded(loaded)
        .unwrap_or_else(|e| panic!("{e}"))
        .with_coverage()
}

fn driver() -> Bindings<Lamp> {
    Bindings::new(Lamp::default())
        .observe("the lamp", |w: &Lamp| if w.on { "on" } else { "off" })
        .observe("the dimmer", |w: &Lamp| if w.high { "high" } else { "low" })
        .arrange("the lamp", |w, v| w.on = v.to_string() == "on")
        .arrange("the dimmer", |w, v| w.high = v.to_string() == "high")
        .on("the user flips the switch", |w| w.on = true)
        .on("the user turns the dimmer", |w| w.high = true)
        .on_reset(|w| *w = Lamp::default())
}

fn titles(a: &Acceptance, sel: Selection) -> Vec<String> {
    let chosen = sel.choose(&a.suite, &a.plans).unwrap();
    a.plans
        .iter()
        .zip(chosen)
        .filter(|(_, c)| *c)
        .map(|(p, _)| p.title.clone())
        .collect()
}

#[test]
fn tags_come_from_where_a_test_is_and_what_it_is_for() {
    let a = lamp();
    let tags = |title: &str| {
        let p = a.plans.iter().find(|p| p.title.contains(title)).unwrap();
        plan_tags(&a.suite, p)
    };
    // A story: its own, its section's, the suite's.
    assert_eq!(tags("Light"), vec!["release", "smoke", "lamp"]);
    // A generated test: its expectation's (lowercased), its feature's, its sections'.
    assert_eq!(tags("Turning it again"), vec!["edge", "slow", "lamp"]);
}

#[test]
fn a_selection_narrows_by_each_kind_it_names() {
    let a = lamp();
    let all = a.plans.len();
    assert_eq!(titles(&a, Selection::default()).len(), all);
    let by = |f: fn(&mut Selection)| {
        let mut s = Selection::default();
        f(&mut s);
        titles(&a, s)
    };
    assert_eq!(by(|s| s.tags = vec!["smoke".into()]), vec!["Light"]);
    assert_eq!(
        by(|s| s.sections = vec!["Dimmer".into()]).len(),
        all - 1,
        "everything but the switch's story"
    );
    // Kinds narrow each other; a skipped tag leaves a test out whatever chose it.
    assert!(
        by(|s| {
            s.sections = vec!["02-dimmer".into()];
            s.tags = vec!["@edge".into()];
        })
        .iter()
        .all(|t| t.contains("Turning it again"))
    );
    assert!(
        by(|s| s.skip_tags = vec!["slow".into()])
            .iter()
            .all(|t| !t.contains("dimmer") && !t.contains("Turning"))
    );
    assert_eq!(by(|s| s.titles = vec!["LIGHT".into()]), vec!["Light"]);
    // A name the suite doesn't have is an error, not a run of nothing.
    let mut s = Selection {
        tags: vec!["smoek".into()],
        ..Default::default()
    };
    let err = s.choose(&a.suite, &a.plans).unwrap_err();
    assert!(
        err.contains("no tag `smoek`") && err.contains("smoke"),
        "{err}"
    );
    s.tags = vec![];
    s.sections = vec!["Nope".into()];
    assert!(s.choose(&a.suite, &a.plans).is_err());
}

#[test]
fn a_team_runs_the_tests_it_owns() {
    let a = lamp();
    let owned = |o: &str| {
        titles(
            &a,
            Selection {
                owners: vec![o.into()],
                ..Default::default()
            },
        )
    };
    assert_eq!(owned("@hardware"), vec!["Light"]);
    // The `@` may be left out; the expectation's own owner, not its section's.
    let dimmers = owned("dimmers");
    assert!(!dimmers.is_empty());
    assert!(
        dimmers.iter().all(|t| t.contains("Turning it again")),
        "{dimmers:?}"
    );
    let err = Selection {
        owners: vec!["@hardwear".into()],
        ..Default::default()
    }
    .choose(&a.suite, &a.plans)
    .unwrap_err();
    assert!(err.contains("@hardware"), "{err}");
}

#[test]
fn a_test_with_an_id_keeps_its_results_when_it_is_renamed() {
    let with_id = |switch: &str, dimmer: &str| {
        let loaded = expectation_language::load_sources(
            "lamp",
            &[
                ("lamp.expect", ROOT),
                ("01-switch/s.expect", switch),
                ("02-dimmer/d.expect", dimmer),
            ],
        );
        assert!(!loaded.has_errors(), "{}", loaded.render_diagnostics());
        Acceptance::from_loaded(loaded)
            .unwrap_or_else(|e| panic!("{e}"))
            .with_coverage()
    };
    let story = SWITCH.replace("  Tags: release", "  Id: LAMP-1\n  Tags: release");
    let before = with_id(&story, DIMMER);
    let light = before.plans.iter().find(|p| p.title == "Light").unwrap();
    assert_eq!(
        light.slug, "lamp-1",
        "its slug is its id's, not its section's"
    );
    let report = before.run(&mut driver(), &RunOptions::default());
    let saved = report.save(&before.plans);

    // Renamed: the slug and the saved results are its id's, so they stay.
    let renamed = story.replace("Story: Light", "Story: Lights on");
    let after = with_id(&renamed, DIMMER);
    let loaded = Report::load(&saved, &after.plans);
    let i = after
        .plans
        .iter()
        .position(|p| p.title == "Lights on")
        .unwrap();
    assert_eq!(after.plans[i].slug, "lamp-1");
    assert_eq!(loaded.results[i].status, Status::Passed);

    // Without the id, the same rename loses them.
    let plain = with_id(SWITCH, DIMMER);
    let saved = plain
        .run(&mut driver(), &RunOptions::default())
        .save(&plain.plans);
    let after = with_id(&SWITCH.replace("Story: Light", "Story: Lights on"), DIMMER);
    let loaded = Report::load(&saved, &after.plans);
    let i = after
        .plans
        .iter()
        .position(|p| p.title == "Lights on")
        .unwrap();
    assert_eq!(loaded.results[i].status, Status::NotRun);

    // `--grep` finds it by its id.
    let a = with_id(&story, DIMMER);
    assert_eq!(
        titles(
            &a,
            Selection {
                titles: vec!["lamp-1".into()],
                ..Default::default()
            }
        ),
        vec!["Light"]
    );
}

#[test]
fn a_partial_run_runs_only_what_it_chose_and_keeps_the_rest_of_the_saved_results() {
    let docs = std::env::temp_dir().join(format!("expectation-selection-{}", std::process::id()));
    std::fs::remove_dir_all(&docs).ok();

    // A full run first.
    let full = lamp();
    let report = full.run(&mut driver(), &RunOptions::default());
    assert!(report.results.iter().all(|r| r.status == Status::Passed));
    full.publish(&docs, "app", &report).unwrap();

    // Then only the smoke tests.
    let smoke = Selection {
        tags: vec!["smoke".into()],
        ..Default::default()
    };
    let some = lamp().select(smoke).unwrap();
    let report = some.run(&mut driver(), &RunOptions::default());
    let ran: Vec<&str> = some
        .plans
        .iter()
        .zip(&report.results)
        .filter(|(_, r)| r.status == Status::Passed)
        .map(|(p, _)| p.title.as_str())
        .collect();
    assert_eq!(ran, vec!["Light"]);
    assert!(
        report
            .results
            .iter()
            .filter(|r| r.status != Status::Passed)
            .all(|r| r.status == Status::NotRun)
    );
    // The saved results still have the dimmer's tests, from the first run.
    let merged = some.publish(&docs, "app", &report).unwrap();
    assert!(
        merged.results.iter().all(|r| r.status == Status::Passed),
        "{:?}",
        merged.results.iter().map(|r| r.status).collect::<Vec<_>>()
    );
    std::fs::remove_dir_all(&docs).ok();
}
