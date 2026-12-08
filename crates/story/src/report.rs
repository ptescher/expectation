//! Results of running plans, and what they say about each expectation.

use crate::controls::Control;
use crate::exchange::{self, Exchange};
use crate::plan::{Because, Check, Plan};
use expectation_model::{ExpId, Suite, Value};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Passed,
    Failed,
    /// Not run, because an earlier step failed.
    Skipped,
    /// Not run, because the driver can't do something it needs yet.
    Unsupported,
    /// Not run, because it depends on an expectation marked `Status: pending`: behaviour
    /// written ahead of its implementation. Not a failure, and not a driver gap either.
    Pending,
    /// No result: it hasn't been run.
    NotRun,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Passed => "passed",
            Status::Failed => "failed",
            Status::Skipped => "skipped",
            Status::Unsupported => "unsupported",
            Status::Pending => "pending",
            Status::NotRun => "not-run",
        }
    }

    fn parse(s: &str) -> Option<Status> {
        [
            Status::Passed,
            Status::Failed,
            Status::Skipped,
            Status::Unsupported,
            Status::Pending,
            Status::NotRun,
        ]
        .into_iter()
        .find(|x| x.name() == s)
    }

    /// Did it run (pass or fail), as opposed to not running at all?
    pub fn ran(self) -> bool {
        matches!(self, Status::Passed | Status::Failed)
    }
}

#[derive(Clone, Debug)]
pub struct CheckResult {
    pub observed: Option<Value>,
    pub passed: bool,
    pub error: Option<String>,
}

/// One run of the tests: an id no other run has, and when it started. Evidence gathered outside
/// Expectation (a network capture, a log) names the run it came from, so it is only ever
/// credited to the results of that run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub id: String,
    /// Wall-clock milliseconds since the Unix epoch.
    pub started_ms: u64,
    /// What it ran against, as far as whoever started it said.
    pub provenance: Provenance,
}

/// What a run was made against: which build of the program, and what data it had. A test's
/// fingerprint says the test hasn't changed; this says what it was a test of, so a pass saved
/// for one build isn't read as evidence about another.
///
/// Every part is what the caller said (`RunOptions::provenance`, `expectation-run
/// --app-revision`), or nothing. Nothing is collected from the environment, and the results
/// and the manual publish it, so say only what may be published: a commit, a version, the name
/// of a fixture; not a credential, and not the data itself. A part nobody gave is unknown,
/// and is never guessed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Provenance {
    /// The program's revision: a commit, a version, a build number.
    pub app_revision: Option<String>,
    /// The kind of data it ran on: `fixtures`, `live`, `recorded`.
    pub data_mode: Option<String>,
    /// Which fixture or data source that was, by a name that is safe to publish.
    pub fixture: Option<String>,
}

/// How a result's [`Provenance`] compares with the one a manual is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agreement {
    /// Every part that was asked for is what the run said.
    Matching,
    /// A part differs: the result is about something else. It is still what that run saw, and
    /// not a failure.
    Mismatched,
    /// Nothing differs, but the run didn't say a part that was asked for.
    Unknown,
}

impl Provenance {
    /// Each part, as the results files key it and as the manual calls it.
    pub fn parts(&self) -> [(&'static str, &'static str, Option<&str>); 3] {
        [
            (
                "app-revision",
                "application revision",
                self.app_revision.as_deref(),
            ),
            ("data-mode", "data mode", self.data_mode.as_deref()),
            ("fixture", "fixture", self.fixture.as_deref()),
        ]
    }

    /// Nothing was said.
    pub fn is_empty(&self) -> bool {
        self.parts().iter().all(|(_, _, v)| v.is_none())
    }

    fn set(&mut self, key: &str, value: &str) {
        let slot = match key {
            "app-revision" => &mut self.app_revision,
            "data-mode" => &mut self.data_mode,
            "fixture" => &mut self.fixture,
            // A part a later version says: not this one's to keep.
            _ => return,
        };
        *slot = Some(value.to_string());
    }

    /// How this compares with `expected`, over the parts `expected` says. `None` when it says
    /// none: there is nothing to compare with.
    pub fn agreement(&self, expected: &Provenance) -> Option<Agreement> {
        let mut out = None;
        for ((_, _, mine), (_, _, want)) in self.parts().into_iter().zip(expected.parts()) {
            let Some(want) = want else { continue };
            match mine {
                Some(mine) if mine != want => return Some(Agreement::Mismatched),
                Some(_) => out = out.or(Some(Agreement::Matching)),
                None => out = Some(Agreement::Unknown),
            }
        }
        out
    }
}

impl Run {
    /// A new run, starting now.
    pub fn start() -> Run {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let started_ms = now_ms();
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        Run {
            id: format!("{started_ms:x}-{:x}-{n:x}", std::process::id()),
            started_ms,
            provenance: Provenance::default(),
        }
    }

    /// The same run, made against `provenance`.
    pub fn against(mut self, provenance: Provenance) -> Run {
        self.provenance = provenance;
        self
    }
}

/// Wall-clock milliseconds since the Unix epoch: what step windows and runs are measured in, so
/// that timestamps from other tools (a HAR's `startedDateTime`) can be lined up with them.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// When a step ran, in wall-clock milliseconds since the Unix epoch: from the start of its action
/// (or, for a test's start, of resetting it) to after its screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub start_ms: u64,
    pub end_ms: u64,
}

/// A file the driver handed over for a step (a network capture, a log), saved as it was. The
/// runner doesn't read it; extensions do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// 0 is the test's start; 1 is its first step.
    pub step: usize,
    pub media_type: String,
    /// Relative to the attachments directory: `<run>/<plan>/<step>/<name>`.
    pub path: String,
}

/// How a test got to its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Began {
    /// The system was reset and the start arranged.
    Arranged,
    /// The test before it on the same driver had passed and left the system where this one
    /// starts: everything it is given was observed to hold, so nothing was reset or arranged.
    Continued,
    /// The system was put back to a checkpoint taken when another test with the same start was
    /// arranged, and everything it is given was observed to hold there.
    Restored,
}

impl Began {
    pub fn name(self) -> &'static str {
        match self {
            Began::Arranged => "arranged",
            Began::Continued => "continued",
            Began::Restored => "restored",
        }
    }

    pub fn parse(s: &str) -> Option<Began> {
        [Began::Arranged, Began::Continued, Began::Restored]
            .into_iter()
            .find(|b| b.name() == s)
    }
}

#[derive(Clone, Debug)]
pub struct StepResult {
    pub status: Status,
    /// Same order as the plan step's checks; empty if skipped.
    pub checks: Vec<CheckResult>,
    /// Relative to the docs directory.
    pub screenshot: Option<String>,
    /// The HTTP requests it made and what came back, redacted to be published (see
    /// [`crate::exchange`]): what the docs show of an API where they'd show a screenshot.
    pub exchanges: Vec<Exchange>,
    pub error: Option<String>,
    /// How many times the checks were observed before they passed or it gave up.
    pub polls: u32,
    /// When it ran, if it did.
    pub window: Option<Window>,
    /// Not a result of this version of the test: it ran before the test changed, and this
    /// only keeps what it showed (see [`PlanResult::stale`]).
    pub stale: bool,
}

impl StepResult {
    pub fn skipped() -> Self {
        Self::with(Status::Skipped)
    }

    pub fn with(status: Status) -> Self {
        StepResult {
            status,
            checks: vec![],
            screenshot: None,
            exchanges: vec![],
            error: None,
            polls: 0,
            window: None,
            stale: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlanResult {
    pub status: Status,
    pub start: StepResult,
    pub steps: Vec<StepResult>,
    /// The controls the driver listed while the test ran, if it can.
    pub controls: Vec<Control>,
    /// The ones the test's actions used (`Control::key`s), not counting arranging the start.
    pub used: Vec<String>,
    /// The run this result came from, if it was saved by a version of Expectation that says.
    pub run: Option<Run>,
    /// How it got to its start, if it got that far and the results say.
    pub began: Option<Began>,
    /// What the driver handed over while it ran.
    pub attachments: Vec<Attachment>,
    /// Not run since the test changed: saved results exist, but for an older version of it.
    /// Its status is `NotRun`. If the steps still line up, each keeps the screenshot it had.
    pub stale: bool,
}

impl PlanResult {
    /// The same status throughout, with nothing observed.
    pub fn with(status: Status, plan: &Plan) -> Self {
        PlanResult {
            status,
            start: StepResult::with(status),
            steps: plan
                .steps
                .iter()
                .map(|_| StepResult::with(status))
                .collect(),
            controls: vec![],
            used: vec![],
            run: None,
            began: None,
            attachments: vec![],
            stale: false,
        }
    }

    /// A plan that was run before it changed: not run now, but remembering what each step
    /// looked like if the steps are still the same ones.
    fn stale(plan: &Plan, old: PlanResult) -> Self {
        let mut r = PlanResult::with(Status::NotRun, plan);
        r.stale = old.status.ran();
        if r.stale {
            r.start.stale = true;
            r.start.screenshot = old.start.screenshot;
            r.start.exchanges = old.start.exchanges;
            if old.steps.len() == plan.steps.len() {
                for (new, old) in r.steps.iter_mut().zip(old.steps) {
                    new.stale = true;
                    new.screenshot = old.screenshot;
                    new.exchanges = old.exchanges;
                }
            } else {
                for step in &mut r.steps {
                    step.stale = true;
                }
            }
        }
        r
    }
}

/// What a run must show to count as done. [`Report::passed`] is the first: fine while a suite
/// is being adopted, when tests the driver can't run yet shouldn't stop anyone. The others are
/// for a gate (a release, a merge) that needs the tests to have run.
///
/// A policy is about the report of the run that was just made. Results loaded from files and
/// merged say what other runs showed, so don't judge a merged report with one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    /// Nothing failed. What isn't supported yet, is pending or wasn't run doesn't count against it.
    #[default]
    Lenient,
    /// Every test ran and passed, but for the ones that depend on an expectation marked
    /// `Status: pending`: those are behaviour that is known not to be built, and are listed
    /// apart. A run of no tests doesn't meet it.
    Required,
    /// Every test ran and passed, with nothing pending. A run of no tests doesn't meet it.
    All,
}

impl Policy {
    /// `required` or `all`, as `expectation-run --strict` takes them; `lenient` is the default.
    pub fn parse(s: &str) -> Option<Policy> {
        match s {
            "lenient" => Some(Policy::Lenient),
            "required" => Some(Policy::Required),
            "all" => Some(Policy::All),
            _ => None,
        }
    }

    /// Does a test with this status count against the policy?
    fn rejects(self, status: Status) -> bool {
        match (self, status) {
            (_, Status::Failed) => true,
            (Policy::Lenient, _) | (_, Status::Passed) => false,
            (Policy::Required, Status::Pending) => false,
            _ => true,
        }
    }
}

/// One result per plan, in plan order.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub results: Vec<PlanResult>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A test checked its promises and they held.
    Verified,
    /// A test checked its promises and one didn't hold.
    Failed,
    /// No test that ran checked it.
    Untested,
    /// The tests that would check it can't run yet: the driver doesn't support them.
    Unsupported,
    /// It is marked `Status: pending`: written ahead of the behaviour, so nothing has checked it.
    /// Unlike `Unsupported`, this is on purpose, and it never counts as verified.
    Pending,
    /// The tests that would check it haven't run.
    NotRun,
}

impl Report {
    /// For the tests `wanted` (of `plans`), take the results another platform's manual has
    /// for the same tests (`from`, of `from_plans`, matched by slug): a section that doesn't
    /// run on this platform shows its own. A test whose steps differ keeps what it has.
    pub fn borrow_from(
        &mut self,
        plans: &[Plan],
        from: &Report,
        from_plans: &[Plan],
        wanted: impl Fn(&Plan) -> bool,
    ) {
        for (i, plan) in plans.iter().enumerate() {
            if !wanted(plan) {
                continue;
            }
            let Some(j) = from_plans.iter().position(|p| p.slug == plan.slug) else {
                continue;
            };
            let Some(theirs) = from.results.get(j) else {
                continue;
            };
            if theirs.steps.len() == plan.steps.len()
                && let Some(mine) = self.results.get_mut(i)
            {
                *mine = theirs.clone();
            }
        }
    }

    /// For the results of a platform whose per-test screenshots are in `screenshots/<under>/`
    /// (see [`platform_shots`]): forget the ones named anywhere else. Such a name is from
    /// before platforms had folders of their own, and what is at it now may be another
    /// platform's picture. Screenshots named by content (`screenshots/<hash>.png`) stay: the
    /// same name is the same picture on every platform.
    pub fn only_shots_under(&mut self, under: &str) {
        let own = format!("screenshots/{}/", under.trim_matches('/'));
        for r in &mut self.results {
            for step in std::iter::once(&mut r.start).chain(&mut r.steps) {
                let other = step.screenshot.as_deref().is_some_and(|p| {
                    !p.starts_with(&own)
                        && p.strip_prefix("screenshots/")
                            .is_none_or(|rest| rest.contains('/'))
                });
                if other {
                    step.screenshot = None;
                }
            }
        }
    }

    /// Nothing failed. Tests that aren't supported yet, are pending, or weren't run, don't count
    /// against it, and none of them counts as verified either.
    pub fn passed(&self) -> bool {
        !self.results.iter().any(|r| r.status == Status::Failed)
    }

    /// Does this run meet `policy`? [`Policy::Lenient`] is [`Report::passed`]; the others also
    /// want every test (or every test that isn't pending) to have run, and at least one test.
    pub fn meets(&self, policy: Policy) -> bool {
        (policy == Policy::Lenient || !self.results.is_empty())
            && !self.results.iter().any(|r| policy.rejects(r.status))
    }

    /// Why this run doesn't meet `policy`, for a failure message: each test that didn't run
    /// (unsupported, pending, not run), with its status and the reason it gave, and then the
    /// pending ones [`Policy::Required`] lets by, apart. Empty when the policy is met, and when
    /// all that is wrong is what failed: that is in [`Report::failures`].
    pub fn incomplete(&self, plans: &[Plan], policy: Policy) -> String {
        let mut s = String::new();
        if self.meets(policy) {
            return s;
        }
        if self.results.is_empty() {
            return "No tests were selected, so nothing was verified.\n".into();
        }
        let line = |s: &mut String, plan: &Plan, r: &PlanResult| {
            let _ = write!(s, "– {}: {}", r.status.name(), plan.title);
            match r
                .start
                .error
                .as_deref()
                .filter(|_| r.status != Status::Failed)
            {
                Some(why) => {
                    let _ = writeln!(s, " ({why})");
                }
                None => s.push('\n'),
            }
        };
        for (plan, r) in plans.iter().zip(&self.results) {
            if policy.rejects(r.status) && r.status != Status::Failed {
                line(&mut s, plan, r);
            }
        }
        let allowed: Vec<_> = plans
            .iter()
            .zip(&self.results)
            .filter(|(_, r)| r.status == Status::Pending && !policy.rejects(r.status))
            .filter(|_| !s.is_empty())
            .collect();
        if !allowed.is_empty() {
            s.push_str("Pending, and not required:\n");
            for (plan, r) in allowed {
                line(&mut s, plan, r);
            }
        }
        s
    }

    pub fn count(&self, status: Status) -> usize {
        self.results.iter().filter(|r| r.status == status).count()
    }

    /// For plans that haven't run.
    pub fn not_run(plans: &[Plan]) -> Report {
        Report {
            results: plans
                .iter()
                .map(|p| PlanResult::with(Status::NotRun, p))
                .collect(),
        }
    }

    /// Plan by plan, the more informative of the two: a result that ran over one that's
    /// unsupported, and either over none. Merges the runs of different drivers.
    pub fn merge(mut self, other: Report) -> Report {
        let rank = |r: &PlanResult| match r.status {
            Status::NotRun if r.stale => 2,
            Status::NotRun => 0,
            // A driver that can't run it says nothing about whether another one did.
            Status::Unsupported => 1,
            // Pending comes from the suite, so every driver says it; it still beats a driver gap.
            Status::Pending => 3,
            _ => 4,
        };
        for (mine, theirs) in self.results.iter_mut().zip(other.results) {
            if rank(&theirs) > rank(mine) {
                *mine = theirs;
            }
        }
        self
    }

    /// Each expectation's verdict, from the checks it contributed.
    pub fn verdicts(&self, suite: &Suite, plans: &[Plan]) -> Vec<Verdict> {
        let mut out = vec![Verdict::Untested; suite.expectations.len()];
        let mut mark = |checks: &[Check], results: &[CheckResult]| {
            for (c, r) in checks.iter().zip(results) {
                let Because::Expectation(e) = c.because else {
                    continue;
                };
                let v = &mut out[e.0 as usize];
                if !r.passed {
                    *v = Verdict::Failed;
                } else if *v == Verdict::Untested {
                    *v = Verdict::Verified;
                }
            }
        };
        for (plan, result) in plans.iter().zip(&self.results) {
            mark(&plan.start_checks, &result.start.checks);
            for (step, r) in plan.steps.iter().zip(&result.steps) {
                mark(&step.checks, &r.checks);
            }
        }
        // Untested only because the tests that would check it can't run yet, or haven't.
        for (status, verdict) in [
            (Status::Unsupported, Verdict::Unsupported),
            (Status::NotRun, Verdict::NotRun),
        ] {
            for (plan, result) in plans.iter().zip(&self.results) {
                if result.status != status {
                    continue;
                }
                for e in plan
                    .start_invariants
                    .iter()
                    .copied()
                    .chain(plan.steps.iter().flat_map(|s| s.exercises()))
                {
                    if out[e.0 as usize] == Verdict::Untested {
                        out[e.0 as usize] = verdict;
                    }
                }
            }
        }
        // A pending expectation is never anything else, whatever ran around it.
        for (e, v) in suite.expectations.iter().zip(&mut out) {
            if e.pending {
                *v = Verdict::Pending;
            }
        }
        out
    }

    /// The results as text, one line per plan, step and check, keyed by each plan's slug so
    /// they load back onto a suite that has changed since.
    pub fn save(&self, plans: &[Plan]) -> String {
        let field = |s: &str| s.replace(['\t', '\n'], " ");
        let opt = |s: &Option<String>| s.as_deref().map(field).unwrap_or_else(|| "-".into());
        let mut out = String::from("expectation-results 1\n");
        // A run line applies to the plans after it, up to the next one. Readers that don't know
        // it skip it, as they skip every line they don't know.
        let mut run: Option<&Run> = None;
        for (plan, r) in plans.iter().zip(&self.results) {
            if r.status == Status::NotRun {
                continue;
            }
            if r.run.as_ref() != run {
                run = r.run.as_ref();
                match run {
                    Some(x) => {
                        let _ = writeln!(out, "run\t{}\t{}", field(&x.id), x.started_ms);
                        // What the run was against, a line for each part that was said.
                        for (key, _, value) in x.provenance.parts() {
                            if let Some(v) = value.map(field).filter(|v| !v.is_empty()) {
                                let _ = writeln!(out, "provenance\t{key}\t{v}");
                            }
                        }
                    }
                    None => out.push_str("run\t-\t-\n"),
                }
            }
            let _ = writeln!(
                out,
                "plan\t{}\t{}\t{}",
                plan.slug,
                r.status.name(),
                fingerprint(plan)
            );
            if let Some(b) = r.began {
                let _ = writeln!(out, "began\t{}", b.name());
            }
            for c in &r.controls {
                let _ = writeln!(
                    out,
                    "control\t{}\t{}\t{}\t{}\t{}",
                    field(&c.view),
                    field(&c.id),
                    field(&c.kind),
                    field(&c.label),
                    opt(&c.event)
                );
            }
            for key in &r.used {
                let _ = writeln!(out, "used\t{}", field(key));
            }
            for (n, step) in std::iter::once(&r.start).chain(&r.steps).enumerate() {
                let _ = writeln!(
                    out,
                    "step\t{n}\t{}\t{}\t{}\t{}",
                    step.status.name(),
                    step.polls,
                    opt(&step.screenshot),
                    opt(&step.error)
                );
                if let Some(w) = step.window {
                    let _ = writeln!(out, "window\t{n}\t{}\t{}", w.start_ms, w.end_ms);
                }
                for x in &step.exchanges {
                    exchange::save(&mut out, n, x);
                }
                for a in r.attachments.iter().filter(|a| a.step == n) {
                    let _ = writeln!(
                        out,
                        "attachment\t{n}\t{}\t{}",
                        field(&a.media_type),
                        field(&a.path)
                    );
                }
                for c in &step.checks {
                    let observed = match &c.observed {
                        Some(Value::Number(v)) => format!("n:{v}"),
                        Some(Value::Enum(s)) => format!("e:{}", field(s)),
                        None => "-".into(),
                    };
                    let _ = writeln!(
                        out,
                        "check\t{}\t{observed}\t{}",
                        c.passed as u8,
                        opt(&c.error)
                    );
                }
            }
        }
        out
    }

    /// Results saved by [`Report::save`], lined up with `plans`. Plans it has nothing for, or
    /// whose steps no longer line up, haven't been run.
    pub fn load(text: &str, plans: &[Plan]) -> Report {
        let opt = |s: &str| (s != "-").then(|| s.to_string());
        let mut found: std::collections::HashMap<String, PlanResult> = Default::default();
        let mut current: Option<(String, PlanResult)> = None;
        // What each saved plan was when it ran; a plan that has changed since hasn't run.
        let mut prints: std::collections::HashMap<String, String> = Default::default();
        let mut run: Option<Run> = None;
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["run", id, started, ..] => {
                    run = match (*id, started.parse()) {
                        ("-", _) | (_, Err(_)) => None,
                        (id, Ok(started_ms)) => Some(Run {
                            id: id.to_string(),
                            started_ms,
                            provenance: Provenance::default(),
                        }),
                    };
                }
                // About the run line before it, and so about the plans after.
                ["provenance", key, value, ..] => {
                    if let Some(run) = run.as_mut() {
                        run.provenance.set(key, value);
                    }
                }
                ["window", n, start, end] => {
                    let Some((_, r)) = current.as_mut() else {
                        continue;
                    };
                    let (Ok(n), Ok(start_ms), Ok(end_ms)) =
                        (n.parse::<usize>(), start.parse(), end.parse())
                    else {
                        continue;
                    };
                    let step = if n == 0 {
                        Some(&mut r.start)
                    } else {
                        r.steps.get_mut(n - 1)
                    };
                    if let Some(step) = step {
                        step.window = Some(Window { start_ms, end_ms });
                    }
                }
                ["exchange", ..] => {
                    let Some((_, r)) = current.as_mut() else {
                        continue;
                    };
                    let Some((n, x)) = exchange::load(&f) else {
                        continue;
                    };
                    let step = if n == 0 {
                        Some(&mut r.start)
                    } else {
                        r.steps.get_mut(n - 1)
                    };
                    if let Some(step) = step {
                        step.exchanges.push(x);
                    }
                }
                [
                    kind
                    @ ("request-header" | "request-body" | "response-header" | "response-body"),
                    rest @ ..,
                ] => {
                    // Part of the exchange before it: the last one of the last step read.
                    let Some((_, r)) = current.as_mut() else {
                        continue;
                    };
                    let step = r.steps.last_mut().unwrap_or(&mut r.start);
                    let Some(x) = step.exchanges.last_mut() else {
                        continue;
                    };
                    let un = exchange::unescape;
                    match (*kind, rest) {
                        ("request-header", [k, v]) => x.request_headers.push((un(k), un(v))),
                        ("response-header", [k, v]) => x.response_headers.push((un(k), un(v))),
                        ("request-body", [b]) => x.request_body = Some(un(b)),
                        ("response-body", [b]) => x.response_body = Some(un(b)),
                        _ => {}
                    }
                }
                ["attachment", n, media_type, path] => {
                    if let (Some((_, r)), Ok(step)) = (current.as_mut(), n.parse()) {
                        r.attachments.push(Attachment {
                            step,
                            media_type: media_type.to_string(),
                            path: path.to_string(),
                        });
                    }
                }
                ["plan", slug, status, rest @ ..] => {
                    found.extend(current.take());
                    if let [print] = rest {
                        prints.insert(slug.to_string(), print.to_string());
                    }
                    let status = Status::parse(status).unwrap_or(Status::NotRun);
                    current = Some((
                        slug.to_string(),
                        PlanResult {
                            status,
                            start: StepResult::with(status),
                            steps: vec![],
                            controls: vec![],
                            used: vec![],
                            run: run.clone(),
                            began: None,
                            attachments: vec![],
                            stale: false,
                        },
                    ));
                }
                ["control", view, id, kind, label, rest @ ..] => {
                    if let Some((_, r)) = current.as_mut() {
                        let mut c = Control::new(*view, *id, *kind, *label);
                        c.event = rest.first().and_then(|e| opt(e));
                        r.controls.push(c);
                    }
                }
                ["began", how, ..] => {
                    if let Some((_, r)) = current.as_mut() {
                        r.began = Began::parse(how);
                    }
                }
                ["used", key] => {
                    if let Some((_, r)) = current.as_mut() {
                        r.used.push(key.to_string());
                    }
                }
                ["step", n, status, polls, shot, error] => {
                    let Some((_, r)) = current.as_mut() else {
                        continue;
                    };
                    let step = StepResult {
                        status: Status::parse(status).unwrap_or(Status::NotRun),
                        checks: vec![],
                        screenshot: opt(shot),
                        exchanges: vec![],
                        error: opt(error),
                        polls: polls.parse().unwrap_or(0),
                        window: None,
                        stale: false,
                    };
                    if *n == "0" {
                        r.start = step
                    } else {
                        r.steps.push(step)
                    }
                }
                ["check", passed, observed, error] => {
                    let Some((_, r)) = current.as_mut() else {
                        continue;
                    };
                    let observed = match observed.split_once(':') {
                        Some(("n", v)) => v.parse().ok().map(Value::Number),
                        Some(("e", v)) => Some(Value::Enum(v.to_string())),
                        _ => None,
                    };
                    let check = CheckResult {
                        observed,
                        passed: *passed == "1",
                        error: opt(error),
                    };
                    r.steps
                        .last_mut()
                        .unwrap_or(&mut r.start)
                        .checks
                        .push(check);
                }
                _ => {}
            }
        }
        found.extend(current);
        let results = plans
            .iter()
            .map(|p| match found.remove(&p.slug) {
                Some(r)
                    if r.steps.len() == p.steps.len()
                        && prints
                            .get(&p.slug)
                            .is_none_or(|print| *print == fingerprint(p)) =>
                {
                    r
                }
                // Changed since it ran: not run now, and not something a driver can't do.
                Some(old) => PlanResult::stale(p, old),
                None => PlanResult::with(Status::NotRun, p),
            })
            .collect();
        Report { results }
    }

    /// What went wrong, for a test failure message.
    pub fn failures(&self, suite: &Suite, plans: &[Plan]) -> String {
        let mut s = String::new();
        for (plan, result) in plans.iter().zip(&self.results) {
            if result.status != Status::Failed {
                continue;
            }
            let _ = writeln!(s, "✗ {}", plan.title);
            let steps = std::iter::once((None, &plan.start_checks, &result.start)).chain(
                plan.steps
                    .iter()
                    .zip(&result.steps)
                    .map(|(p, r)| (Some(p), &p.checks, r)),
            );
            for (step, checks, r) in steps {
                if r.status != Status::Failed {
                    continue;
                }
                let what = match step {
                    None => "arranging the start".to_string(),
                    Some(p) => p
                        .text
                        .iter()
                        .map(|t| format!("{} {}", t.keyword.as_str(), t.text))
                        .collect::<Vec<_>>()
                        .join(" "),
                };
                let _ = writeln!(s, "    at: {what}");
                if let Some(e) = &r.error {
                    let _ = writeln!(s, "    error: {e}");
                }
                for (c, cr) in checks.iter().zip(&r.checks).filter(|(_, cr)| !cr.passed) {
                    let var = suite.vocabulary.var(c.var);
                    let why = match &c.because {
                        Because::Arranged => "arranged".to_string(),
                        Because::Expectation(e) => format!("«{}»", suite.exp(*e).name),
                        Because::Story(span) => format!("the story, {span}"),
                        Because::Setup(x) => format!("the setup of «{}»", suite.section(*x).name),
                    };
                    let seen = match (&cr.observed, &cr.error) {
                        (_, Some(e)) => format!("couldn't observe it: {e}"),
                        (Some(v), _) => format!("observed {v}"),
                        (None, _) => "not observed".into(),
                    };
                    let _ = writeln!(
                        s,
                        "    expected {} ({why}); {seen}",
                        var.describe(&c.expect)
                    );
                }
            }
        }
        s
    }
}

/// A short hash of the test as it is written (its title and the lines of its steps), so that
/// results saved for an older version of it aren't shown as its results. Nothing in it depends on
/// how the suite numbers its states and events, nor on the code under test: adding a word to the
/// vocabulary, or changing the app, leaves the results of every unchanged test standing.
///
/// A test with an `Id:` is known by it, not by its title: renaming it leaves its print, and its
/// results, as they were. Only its steps say whether it has changed.
pub fn fingerprint(plan: &Plan) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |s: &str| {
        for b in s.bytes().chain([0]) {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    };
    if plan.stable_id.is_none() {
        eat(&plan.title);
    }
    // Results saved before it was marked pending (or after it stopped being) aren't its results.
    // Only a pending plan adds to the print, so every other plan's print, and its saved results,
    // are what they were before pending existed.
    if plan.pending {
        eat("pending");
    }
    for t in &plan.given {
        eat(&t.text);
    }
    for step in &plan.steps {
        for t in &step.text {
            eat(&t.text);
        }
        // A step with checks the story did not write (a generated test's) still changes the print.
        eat(&step.checks.len().to_string());
    }
    format!("{h:016x}")
}

/// The folder under `screenshots/` for the per-test screenshots of `platform`, when it isn't
/// the suite's first: `platforms/<name>`. The first platform's are in `screenshots/` itself.
pub fn platform_shots(platform: &str) -> String {
    format!("platforms/{}", expectation_model::text::slug(platform))
}

/// The screenshots a results file names, by file name (`<hash>.png` for
/// `screenshots/<hash>.png`), whatever test or step they are from.
pub fn screenshots_named(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            match f.as_slice() {
                ["step", _, _, _, shot, _] if *shot != "-" => {
                    shot.rsplit('/').next().map(String::from)
                }
                _ => None,
            }
        })
        .collect()
}

/// Every `*.tsv` results file in `dir` (one per driver that has run), merged and lined up
/// with `plans`. Nothing there: nothing has run.
pub fn load_results(dir: &std::path::Path, plans: &[Plan]) -> Report {
    load_results_for(dir, plans, None)
}

/// The results file for `runner` on `platform`: `app@iOS.tsv`. A runner that is the same
/// on every platform has none: `api.tsv`.
pub fn results_file(runner: &str, platform: Option<&str>) -> String {
    match platform {
        Some(p) => format!("{runner}@{p}.tsv"),
        None => format!("{runner}.tsv"),
    }
}

/// As [`load_results`], for the docs of `platform`: the results of runners that are the same on
/// every platform (`api.tsv`), and of those that ran on this one (`app@iOS.tsv`), not the
/// results another platform's run saved.
pub fn load_results_for(dir: &std::path::Path, plans: &[Plan], platform: Option<&str>) -> Report {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "tsv"))
        // Extensions' files sit next to the results; they aren't results.
        .filter(|p| !crate::sidecar::is_sidecar(p, None))
        .filter(|p| {
            match p
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.split_once('@'))
            {
                Some((_, on)) => Some(on) == platform,
                None => true,
            }
        })
        .collect();
    files.sort();
    let mut report = Report::not_run(plans);
    for f in files {
        if let Ok(text) = std::fs::read_to_string(&f) {
            report = report.merge(Report::load(&text, plans));
        }
    }
    report
}

/// An expectation's verdict is about the expectation; this is the id it's indexed by.
pub fn verdict_of(verdicts: &[Verdict], e: ExpId) -> Verdict {
    verdicts
        .get(e.0 as usize)
        .copied()
        .unwrap_or(Verdict::Untested)
}
