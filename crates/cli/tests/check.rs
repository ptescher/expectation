//! `expectation check` on a suite of several platforms and teams: each problem once, warnings a
//! team has decided to live with left out, and output a pull request or a tool can read.

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_expectation"))
        .args(args)
        .output()
        .unwrap()
}

/// A suite in a fresh directory, from (path, text) pairs.
fn suite(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("expectation-check-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for (path, text) in files {
        let p = dir.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

const ROOT: &str = "Suite: Door
Vocabulary:
  Platform: web | iOS
  State: the door is locked | unlocked
  Event: the user unlocks the door
  Event: the user locks the door

Background:
  Given the door is locked
";

/// Two expectations no story exercises (`untested` on both platforms), and one only on iOS.
const DOOR: &str = "Feature: Locking
  Expectation: Unlocking
    Given the door is locked
    When the user unlocks the door
    Then the door is unlocked

  Expectation: Locking
    Given the door is unlocked
    When the user locks the door
    Then the door is locked

  Expectation: Locking on iOS
    On: iOS
    Given the door is unlocked
    When the user locks the door
    Then the door is locked
";

fn text(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout)
}

#[test]
fn a_warning_on_every_platform_is_reported_once_and_one_on_some_says_where() {
    let dir = suite("once", &[("root.expect", ROOT), ("door.expect", DOOR)]);
    let out = run(&["check", dir.to_str().unwrap()]);
    let t = text(&out);
    assert!(out.status.success(), "{t}");
    assert_eq!(
        t.matches("no story exercises «Unlocking»").count(),
        1,
        "{t}"
    );
    assert!(t.contains("note: on iOS only"), "{t}");
    // Both readings still end with their summary.
    assert!(t.contains("Door: 2 expectations"), "{t}");
    assert!(t.contains("Door on iOS: 3 expectations"), "{t}");
}

#[test]
fn allow_lines_and_flags_let_warnings_go_and_strict_fails_on_the_rest() {
    let feature = DOOR.replace(
        "  Expectation: Locking\n",
        "  Expectation: Locking\n    Allow: untested\n",
    );
    let dir = suite("allow", &[("root.expect", ROOT), ("door.expect", &feature)]);
    let path = dir.to_str().unwrap();
    let t = text(&run(&["check", path]));
    // The Allow reaches its own expectation, not the one before or after it.
    assert!(!t.contains("«Locking»"), "{t}");
    assert!(t.contains("«Unlocking»"), "{t}");
    assert!(t.contains("«Locking on iOS»"), "{t}");

    // With warnings left, --strict fails; --allow lets the rest go.
    assert_eq!(run(&["check", path, "--strict"]).status.code(), Some(1));
    let out = run(&["check", path, "--strict", "--allow", "untested,unused-word"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn an_allow_that_lets_nothing_go_is_a_warning() {
    let root = ROOT.replace(
        "Suite: Door\n",
        "Suite: Door\n  Allow: untested, no-such-code\n",
    );
    let dir = suite("unneeded", &[("root.expect", &root), ("door.expect", DOOR)]);
    let t = text(&run(&["check", dir.to_str().unwrap()]));
    assert!(
        t.contains("warning[unneeded-allow]: `Allow:` lets no `no-such-code` warning go here"),
        "{t}"
    );
    assert!(!t.contains("warning[untested]"), "{t}");
}

#[test]
fn an_allow_never_hides_an_error() {
    let root = ROOT.replace("Suite: Door\n", "Suite: Door\n  Allow: unknown-step\n");
    let door = DOOR.replace("Then the door is unlocked", "Then the door is ajar");
    let dir = suite("errors", &[("root.expect", &root), ("door.expect", &door)]);
    let out = run(&["check", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out).contains("error[bad-value]"));
}

#[test]
fn json_and_github_output() {
    let dir = suite("formats", &[("root.expect", ROOT), ("door.expect", DOOR)]);
    let path = dir.to_str().unwrap();
    let out = run(&["check", path, "--format", "json"]);
    assert!(out.status.success());
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.starts_with("{\"errors\": 0, \"warnings\": "), "{json}");
    assert!(json.contains("\"platforms\": [\"web\", \"iOS\"]"), "{json}");
    assert!(json.contains("\"code\": \"untested\""), "{json}");
    assert!(
        json.contains("\"file\": \"door.expect\", \"line\": 2"),
        "{json}"
    );
    assert!(json.contains("\"notes\": [\"on iOS only\"]"), "{json}");
    assert!(json.contains("\"platform\": \"iOS\""), "{json}");

    let out = run(&["check", path, "--format", "github"]);
    let gh = String::from_utf8_lossy(&out.stdout);
    assert!(
        gh.lines()
            .any(|l| l.starts_with("::warning file=door.expect,line=2,title=untested::")),
        "{gh}"
    );
    assert_eq!(
        run(&["check", path, "--format", "xml"]).status.code(),
        Some(2)
    );
}

#[test]
fn a_team_checks_what_it_owns() {
    let root = ROOT.replace("Suite: Door\n", "Suite: Door\n  Owner: @platform\n");
    let door = DOOR.replace(
        "  Expectation: Locking on iOS\n",
        "  Expectation: Locking on iOS\n    Owner: @ios-team\n",
    );
    let dir = suite("owner", &[("root.expect", &root), ("door.expect", &door)]);
    let path = dir.to_str().unwrap();
    let t = text(&run(&["check", path, "--owner", "ios-team"]));
    assert!(t.contains("«Locking on iOS»"), "{t}");
    assert!(t.contains("owned by @ios-team"), "{t}");
    assert!(!t.contains("«Unlocking»"), "{t}");
    assert!(t.contains("more for other owners, left out"), "{t}");

    let out = run(&["check", path, "--format", "json"]);
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"owner\": [\"@platform\"]"), "{json}");
    assert!(json.contains("\"owner\": [\"@ios-team\"]"), "{json}");

    assert_eq!(
        run(&["check", path, "--owner", "@nobody"]).status.code(),
        Some(2)
    );
}
