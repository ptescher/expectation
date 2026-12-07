//! Runs a suite's stories as acceptance tests against the system under test, and writes the
//! documentation from what happened.
//!
//! ```ignore
//! let acceptance = Acceptance::load("expectations")?.with_coverage();
//! let mut driver = Bindings::new(world).observe(...).set(...).on(...);
//! acceptance.assert_passes(&mut driver, &RunOptions { docs_dir: Some("docs/behaviour".into()), ..Default::default() });
//! ```
//!
//! The system under test plugs in through [`Driver`], or [`Bindings`] for closures.

pub mod bindings;
pub mod driver;
pub mod run;
/// The external services a run needs: see the crate.
pub use expectation_service as service;

pub use bindings::Bindings;
pub use driver::{Capture, Checkpoint, Driver, Need, Progress, Screenshot};
pub use run::{RunOptions, Worker, run, run_parallel};

use expectation_docs::Docs;
pub use expectation_docs::parse_ratio;
use expectation_graph::Analysis;
use expectation_language::Loaded;
use expectation_model::diagnostic::{has_errors, render_all};
use expectation_model::{Diagnostic, Suite};
pub use expectation_story::{Began, Control, Exchange, Policy, Provenance, Redaction, Role};
use expectation_story::{Plan, Report};
use std::path::Path;

/// A suite that has been checked and planned, ready to run.
pub struct Acceptance {
    pub suite: Suite,
    pub analysis: Analysis,
    pub plans: Vec<Plan>,
    /// Warnings (and notes) from checking it; errors stop it loading.
    pub diagnostics: Vec<Diagnostic>,
    /// The directory it was loaded from, if it was.
    pub dir: Option<std::path::PathBuf>,
    /// Set by [`Acceptance::load_for`]: the platform this is the suite of. Its results are
    /// its own, and its docs are one tree of several (see [`Acceptance::tree`]).
    pub platform: Option<String>,
    /// The controls an integration says the program has (see [`Acceptance::with_inventory`]).
    pub inventory: Vec<Control>,
    /// The custom stylesheet for the HTML site (see [`Acceptance::with_stylesheet`]).
    pub stylesheet: Option<String>,
    /// The shape of the state map's screenshots (see [`Acceptance::with_shot_ratio`]).
    pub shot_ratio: Option<f32>,
    /// Where the docs find the screenshots (see [`Acceptance::with_screenshots`]).
    pub screenshots: Option<String>,
    /// Write the reader edition of the manual (see [`Acceptance::with_reader`]).
    pub reader: bool,
    /// What the manual is for (see [`Acceptance::with_expected`]).
    pub expected: Option<expectation_story::Provenance>,
}

impl Acceptance {
    /// Load, check and plan the suite in `dir`. Anything that's an error — a step outside the
    /// vocabulary, an unsettled conflict, a story relying on unspecified behaviour — fails
    /// it, with every diagnostic rendered.
    pub fn load(dir: impl AsRef<Path>) -> Result<Self, String> {
        Self::read(dir.as_ref(), None)
    }

    /// As [`Acceptance::load`], for one platform of a suite that declares several: the
    /// variants written for it replace the plain lines, and what is `On:` elsewhere is
    /// left out. Run the same suite on each platform with its own driver.
    pub fn load_for(dir: impl AsRef<Path>, platform: &str) -> Result<Self, String> {
        let mut a = Self::read(dir.as_ref(), Some(platform))?;
        a.platform = a.suite.platform.clone();
        Ok(a)
    }

    fn read(dir: &Path, platform: Option<&str>) -> Result<Self, String> {
        let loaded = expectation_language::load_dir_for(dir, platform)
            .map_err(|e| format!("couldn't read {}: {e}", dir.display()))?;
        let mut a = Self::from_loaded(loaded)?;
        a.dir = Some(dir.to_path_buf());
        Ok(a)
    }

    /// Where this platform's docs go under the docs directory `dir`: the default platform's
    /// (and a suite without platforms) are in `dir` itself, the others' in `dir/platforms/<name>`.
    pub fn tree(&self, dir: &Path) -> std::path::PathBuf {
        match self.suite.platform.as_deref() {
            Some(p) if self.suite.platforms.first().map(String::as_str) != Some(p) => {
                dir.join("platforms").join(expectation_model::text::slug(p))
            }
            _ => dir.to_path_buf(),
        }
    }

    /// The folder under the docs' `screenshots/` for this platform's per-test screenshots
    /// (`platforms/<name>`), so each platform's results name its own pictures. `None` for the
    /// default platform and a suite without platforms: theirs are in `screenshots/` itself.
    pub fn screenshots_under(&self) -> Option<String> {
        match self.suite.platform.as_deref() {
            Some(p) if self.suite.platforms.first().map(String::as_str) != Some(p) => {
                Some(expectation_story::platform_shots(p))
            }
            _ => None,
        }
    }

    /// What to run with so that [`Acceptance::publish`] to the docs directory `dir` finds the
    /// screenshots: they are taken into `dir/screenshots/`, a later platform's in a folder of
    /// its own there.
    pub fn run_options(&self, dir: impl Into<std::path::PathBuf>) -> RunOptions {
        RunOptions {
            docs_dir: Some(dir.into()),
            screenshots_under: self.screenshots_under(),
            ..Default::default()
        }
    }

    pub fn from_loaded(loaded: Loaded) -> Result<Self, String> {
        let Loaded {
            suite,
            mut diagnostics,
        } = loaded;
        if has_errors(&diagnostics) {
            return Err(render_all(&diagnostics, &suite.sources));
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
        // The warnings the suite's `Allow:` lines let go aren't reported.
        let (diagnostics, _) = suite.allowed(diagnostics);
        if has_errors(&diagnostics) {
            return Err(render_all(&diagnostics, &suite.sources));
        }
        Ok(Acceptance {
            suite,
            analysis,
            plans: planned.plans,
            diagnostics,
            dir: None,
            platform: None,
            inventory: vec![],
            stylesheet: None,
            shot_ratio: None,
            screenshots: None,
            reader: false,
            expected: None,
        })
    }

    /// Add generated tests for the expectations no story exercises ("Reaching «…»"): with
    /// them, every expectation has a verdict. For the state map's pictures as well, add
    /// [`Acceptance::with_state_pictures`] after it.
    pub fn with_coverage(mut self) -> Self {
        let extra = expectation_story::coverage_plans(&self.suite, &self.analysis, &self.plans);
        self.plans.extend(extra);
        self
    }

    /// Add a test for each state a move from a start that no test passes through ("Visiting
    /// the state after «…»"), so the state map has a screenshot of every state it shows at
    /// first. They add pictures, not verdicts, and each arranges a start of its own, so a quick
    /// run can leave them out and a docs build can have them. Call it last: it adds only the
    /// states the tests there are already don't pass through.
    pub fn with_state_pictures(mut self) -> Self {
        let visits = expectation_story::visit_plans(&self.suite, &self.analysis, &self.plans);
        self.plans.extend(visits);
        self
    }

    /// Controls the program is known to have, from an integration. The interaction coverage
    /// lists them whether or not a run reached them, so what no test touched shows as a gap.
    pub fn with_inventory(mut self, controls: impl IntoIterator<Item = Control>) -> Self {
        self.inventory.extend(controls);
        self
    }

    /// Style the HTML site with the CSS file at `path`, loaded after the built-in styles. A
    /// missing, empty or malformed file is an error here, before anything runs. Without this,
    /// the suite's `theme.css` is used if it has one.
    pub fn with_stylesheet(mut self, path: impl AsRef<Path>) -> Result<Self, String> {
        self.stylesheet = Some(expectation_docs::read_stylesheet(path.as_ref())?);
        Ok(self)
    }

    /// The reader edition of the manual: no "How this is tested" blocks, "Tested by" lists or
    /// placeholders for missing screenshots, and the test report linked from one place.
    pub fn with_reader(mut self) -> Self {
        self.reader = true;
        self
    }

    /// Draw the state map's screenshots at `ratio` (width over height; see
    /// [`expectation_docs::parse_ratio`]).
    pub fn with_shot_ratio(mut self, ratio: f32) -> Self {
        self.shot_ratio = Some(ratio);
        self
    }

    /// Where the docs find the screenshots the results name: a store directory (the
    /// `RunOptions::screenshot_store` the tests ran with) or a URL prefix where it is served.
    /// By default they are in the docs directory's own `screenshots/`.
    pub fn with_screenshots(mut self, at: impl Into<String>) -> Self {
        self.screenshots = Some(at.into());
        self
    }

    /// Say what the manual is for (a build, its data), so each test's page says whether its
    /// result was run against the same: results merged from earlier runs, or other runners,
    /// may be about another build. A result that is isn't changed or hidden, only labelled.
    pub fn with_expected(mut self, provenance: expectation_story::Provenance) -> Self {
        self.expected = (!provenance.is_empty()).then_some(provenance);
        self
    }

    pub fn render_diagnostics(&self) -> String {
        render_all(&self.diagnostics, &self.suite.sources)
    }

    pub fn run(&self, driver: &mut dyn Driver, opts: &RunOptions) -> Report {
        run::run(&self.suite, &self.plans, driver, opts)
    }

    /// As [`Acceptance::run`], with what the driver needs from outside started first (see [`service`]).
    pub fn run_with(
        &self,
        driver: &mut dyn Driver,
        opts: &RunOptions,
        services: &mut service::Services,
    ) -> Report {
        run::run_with(&self.suite, &self.plans, driver, opts, services)
    }

    /// As [`Acceptance::run_with`], on `workers` threads, each with the driver and services
    /// `make` builds for it (see [`run::run_parallel`]).
    pub fn run_parallel<F>(&self, workers: usize, opts: &RunOptions, make: F) -> Report
    where
        F: Fn(usize) -> Worker + Sync,
    {
        run::run_parallel(&self.suite, &self.plans, workers, opts, make)
    }

    pub fn docs<'a>(&'a self, report: Option<&'a Report>) -> Docs<'a> {
        Docs {
            suite: &self.suite,
            analysis: &self.analysis,
            plans: &self.plans,
            report,
            suite_dir: self.dir.as_deref(),
            siblings: &[],
            outline: None,
            inventory: &self.inventory,
            contracts: &[],
            partial: None,
            look: expectation_docs::Look {
                stylesheet: self.stylesheet.as_deref(),
                shot_ratio: self.shot_ratio,
                screenshots: self
                    .screenshots
                    .as_deref()
                    .map_or_else(Default::default, expectation_docs::Screenshots::parse),
                reader: self.reader,
                shared: None,
                code: &[],
                expected: self.expected.as_ref(),
            },
        }
    }

    /// Save `report` as `runner`'s results in `dir/results/` (a platform's runner saves its
    /// own: `app@iOS.tsv`), merge them with the results that apply to this platform, and write
    /// its docs (Markdown and the HTML site) from the lot. Returns the merged report.
    pub fn publish(&self, dir: &Path, runner: &str, report: &Report) -> std::io::Result<Report> {
        let results = dir.join("results");
        std::fs::create_dir_all(&results)?;
        let file = expectation_story::results_file(runner, self.platform.as_deref());
        std::fs::write(results.join(file), report.save(&self.plans))?;
        let mut merged = expectation_story::load_results_for(
            &results,
            &self.plans,
            self.suite.platform.as_deref(),
        );
        // A later platform's pictures are in its own folder of the shared screenshots; a
        // per-test name outside it is another platform's picture, or nobody's.
        if let Some(under) = self.screenshots_under() {
            merged.only_shots_under(&under);
        }
        // What extensions made of this platform's evidence, held to these results.
        let (found, _) =
            expectation_story::load_contracts_for(&results, self.suite.platform.as_deref());
        let judged: Vec<_> = found
            .into_iter()
            .map(|c| expectation_story::Coverage::judge(c, &self.plans, &merged))
            .collect();
        let mut docs = self.docs(Some(&merged));
        docs.contracts = &judged;
        let (code, _) =
            expectation_story::load_code_coverage_for(&results, self.suite.platform.as_deref());
        docs.look.code = &code;
        if self.tree(dir) != dir {
            docs.look.shared = Some((dir, 2));
        }
        docs.write(&self.tree(dir))?;
        Ok(merged)
    }

    /// Run every plan, write the docs to `opts.docs_dir` (if set) whatever happened, and panic
    /// with what failed. For `#[test]`s. Tests that aren't supported yet, are pending or weren't
    /// run don't fail it: see [`Acceptance::assert_passes_with`] for a gate that wants them run.
    pub fn assert_passes(&self, driver: &mut dyn Driver, opts: &RunOptions) -> Report {
        self.assert_passes_with(driver, opts, Policy::Lenient)
    }

    /// As [`Acceptance::assert_passes`], held to `policy`: with [`Policy::Required`] it also
    /// panics when a test that isn't pending didn't run (the driver can't yet, a service is
    /// missing), and with [`Policy::All`] when anything is pending too. It judges this run:
    /// results saved by earlier ones don't stand in for a test that didn't run now.
    pub fn assert_passes_with(
        &self,
        driver: &mut dyn Driver,
        opts: &RunOptions,
        policy: Policy,
    ) -> Report {
        let report = self.run(driver, opts);
        if let Some(dir) = &opts.docs_dir {
            self.docs(Some(&report))
                .write(dir)
                .expect("writing the docs");
        }
        if !report.passed() {
            panic!(
                "acceptance tests failed:\n{}{}",
                report.failures(&self.suite, &self.plans),
                report.incomplete(&self.plans, policy)
            );
        }
        if !report.meets(policy) {
            panic!(
                "acceptance tests didn't all run:\n{}",
                report.incomplete(&self.plans, policy)
            );
        }
        report
    }
}
