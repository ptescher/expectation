//! Expectations, features and stories: what a suite says, after its text has been resolved
//! against the vocabulary.

use crate::condition::{Condition, Constraint, Interval};
use crate::diagnostic::{Sources, Span};
use crate::vocabulary::{EventId, VarId, Variable, Vocabulary};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExpId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FeatureId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoryId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SectionId(pub u32);

/// `Approval:` on a feature, expectation or story: whether the *specification* is agreed. It says
/// nothing about whether the behaviour is built (`Status: pending`) or tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approval {
    Approved,
    Proposed,
}

/// A Then that's relative to what was there before: "the drawing goes up by 1 item", "the
/// selected item stays the same".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shift {
    By(f64),
    Same,
}

impl Shift {
    /// What `var` can be afterwards, given what it could be before.
    pub fn apply(self, var: &Variable, before: Option<&Constraint>) -> Constraint {
        let before = before.copied().unwrap_or_else(|| var.full());
        match (self, before, var.full()) {
            (Shift::By(d), Constraint::Range(r), Constraint::Range(full)) => Constraint::Range(
                Interval {
                    lo: r.lo + d,
                    hi: r.hi + d,
                    ..r
                }
                .intersect(&full),
            ),
            _ => before,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Given,
    When,
    Then,
    And,
    But,
}

impl Keyword {
    pub fn as_str(self) -> &'static str {
        match self {
            Keyword::Given => "Given",
            Keyword::When => "When",
            Keyword::Then => "Then",
            Keyword::And => "And",
            Keyword::But => "But",
        }
    }
}

/// A step as written, kept for docs and generated tests, with what it turned out to mean
/// (none if it didn't resolve) so docs can say it in the reader's words.
#[derive(Clone, Debug)]
pub struct StepText {
    pub keyword: Keyword,
    pub text: String,
    pub span: Span,
    pub meaning: Option<Said>,
}

/// What a step says, once resolved.
#[derive(Clone, Copy, Debug)]
pub enum Said {
    Fact(VarId, Constraint),
    Event(EventId),
    Phrase(PhraseId),
    Shift(VarId, Shift),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PhraseId(pub u32);

/// A step of your own, built from others: a higher-level way to say a setup or a sequence of
/// actions, like "the user draws a triangle" for PEN, three clicks on the canvas and DONE.
/// Specs read better and stay put when the details change; docs say it with `say`.
#[derive(Clone, Debug)]
pub struct Phrase {
    /// As [`crate::Variable::scope`].
    pub scope: Option<String>,
    pub id: PhraseId,
    pub name: String,
    pub key: String,
    /// How docs say it: an instruction for actions ("press NEW, draw three shapes on the
    /// canvas, then press SAVE"), a clause for a setup ("a drawing saved").
    pub say: Option<String>,
    pub span: Span,
    pub body: PhraseBody,
}

#[derive(Clone, Debug)]
pub enum PhraseBody {
    /// Facts, for Givens (and Thens).
    Setup(Vec<Fact>),
    /// Actions in order, for Whens: one for an expectation, any number in a story.
    Actions(Vec<Trigger>),
}

/// One resolved step: "the dial is above 55 %".
#[derive(Clone, Debug)]
pub struct Fact {
    pub var: VarId,
    pub constraint: Constraint,
    pub span: Span,
}

/// What sets an expectation off: an event, a change the outside world makes to some states,
/// or both at once.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Trigger {
    pub event: Option<EventId>,
    pub changes: Condition,
}

impl Trigger {
    /// No event and no change: the expectation is an invariant that holds whenever its Given does.
    pub fn is_none(&self) -> bool {
        self.event.is_none() && self.changes.is_unconstrained()
    }

    /// Could a single action set off both?
    pub fn compatible(&self, o: &Trigger) -> bool {
        self.event == o.event && self.changes.overlaps(&o.changes)
    }

    /// Does performing this action certainly set off an expectation triggered by `o`?
    pub fn fires(&self, o: &Trigger) -> bool {
        !o.is_none() && self.event == o.event && self.changes.implies(&o.changes)
    }

    /// Might performing this action set off `o`, depending on which value it picks? Only if
    /// it changes every state `o` is set off by.
    pub fn may_fire(&self, o: &Trigger) -> bool {
        !o.is_none()
            && self.compatible(o)
            && o.changes.vars().all(|v| self.changes.get(v).is_some())
    }
}

/// Given some state, when something happens, then the system ends up in some state.
#[derive(Clone, Debug)]
pub struct Expectation {
    pub id: ExpId,
    pub feature: FeatureId,
    pub name: String,
    pub slug: String,
    pub description: Vec<String>,
    pub span: Span,
    pub given: Condition,
    pub trigger: Trigger,
    pub then: Condition,
    /// Relative Thens, applied to the state before.
    pub shifts: Vec<(VarId, Shift)>,
    /// Expectations this one is an exception to: where both apply, this one wins.
    pub overrides: Vec<ExpId>,
    /// `Hands over to:` a setup: afterwards the program under test is in that state (the launcher
    /// has started the sim). The state map goes on from that setup alone, as the launcher's
    /// buttons say nothing about the sim. Not something a test checks: it is how the next
    /// section's setup is reached.
    pub hands_over: Option<Condition>,
    pub steps: Vec<StepText>,
    /// `Docs: hidden`: tested, but left out of the reading pages (it's only in the test report).
    pub hidden: bool,
    /// `Status: pending`: written ahead of the behaviour. It stays in the model (states,
    /// reachability, conflicts), but a test that depends on it is reported as pending, not run.
    pub pending: bool,
    /// `Approval:` under it, or under its feature.
    pub approval: Option<Approval>,
    /// `Tags:` written on it (not those it has from where it is: see [`Suite::tags_of`]).
    pub tags: Vec<String>,
    /// `Id:` under it: a name that stays when the title changes or it moves. Its tests'
    /// results are kept under it, and tools that track it elsewhere (a ticket) match on it.
    pub stable_id: Option<String>,
    /// The `Examples:` row it is a copy for.
    pub row: Option<Row>,
}

/// One row of an `Examples:` table: which table (in [`Suite::tables`]), and its values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub table: usize,
    pub values: Vec<String>,
}

/// An expectation written with `Examples:`, as written: the docs show its copies as one table.
#[derive(Clone, Debug)]
pub struct ExampleTable {
    /// The `Examples:` line.
    pub span: Span,
    /// The title, its `<column>`s not filled in.
    pub title: String,
    pub description: Vec<String>,
    pub steps: Vec<StepText>,
    pub columns: Vec<String>,
}

impl Expectation {
    pub fn is_invariant(&self) -> bool {
        self.trigger.is_none()
    }

    /// What its Then says the states it mentions become, from the state `before`.
    pub fn effect(&self, vocab: &Vocabulary, before: &Condition) -> Condition {
        let mut out = self.then.clone();
        for &(v, shift) in &self.shifts {
            let var = vocab.var(v);
            out.set(var, shift.apply(var, before.get(v)));
        }
        out
    }

    /// The most general state it leaves the system in: its Given, with the trigger's changes
    /// and then its Then written over the top. For an invariant, its Given and Then together.
    pub fn outcome(&self, vocab: &Vocabulary) -> Condition {
        if self.is_invariant() {
            self.given.and(&self.then)
        } else {
            let before = self.given.overlay(&self.trigger.changes);
            before.overlay(&self.effect(vocab, &before))
        }
    }

    /// The states its Then mentions.
    pub fn sets(&self) -> impl Iterator<Item = VarId> + '_ {
        self.then.vars().chain(self.shifts.iter().map(|(v, _)| *v))
    }

    pub fn when_steps(&self) -> impl Iterator<Item = &StepText> {
        let mut section = Keyword::Given;
        self.steps.iter().filter(move |s| {
            if !matches!(s.keyword, Keyword::And | Keyword::But) {
                section = s.keyword;
            }
            section == Keyword::When
        })
    }
}

/// A group of features and stories that share a setup, nested like a book's chapters: one per
/// directory of the suite. Everything in a section starts from its `start`.
#[derive(Clone, Debug)]
pub struct Section {
    pub id: SectionId,
    pub parent: Option<SectionId>,
    pub name: String,
    /// Unique in the suite: its ancestors' slugs and its own, joined by "--". Empty for the root.
    pub slug: String,
    /// Its directory, relative to the suite's. Empty for the root.
    pub path: String,
    pub description: Vec<String>,
    /// What its Background adds to its parent's.
    pub setup: Condition,
    pub setup_steps: Vec<StepText>,
    /// `Follows:` under its Background: the setup that its own is reached from. Where the
    /// expectations get from there to its `start`, that route is how; otherwise it's what the
    /// Background's steps say. Either way it is not a start of the state map.
    pub follows: Option<Condition>,
    /// The `Follows:` lines as written.
    pub follows_steps: Vec<StepText>,
    /// `Launch:`: how to start the program under test, if this section says (its sub-sections
    /// inherit it; see [`Suite::launch_of`]).
    pub launch: Option<String>,
    /// The `Platform:`s declared in this section's own files, if it says: the platforms it runs
    /// on, the first the one its results are shown for (see [`Suite::shown_platform`]).
    pub platforms: Vec<String>,
    /// The state everything in it starts from: its parent's start with `setup` written over it.
    pub start: Condition,
    pub span: Option<Span>,
    pub children: Vec<SectionId>,
    pub features: Vec<FeatureId>,
    pub stories: Vec<StoryId>,
    /// `Tags:` written on it (not those it has from where it is: see [`Suite::tags_of`]).
    pub tags: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Feature {
    pub id: FeatureId,
    pub section: SectionId,
    pub name: String,
    pub slug: String,
    pub description: Vec<String>,
    pub span: Span,
    pub expectations: Vec<ExpId>,
    /// `Approval:` under the feature itself (its expectations may say otherwise).
    pub approval: Option<Approval>,
    /// `Tags:` written on it (not those it has from where it is: see [`Suite::tags_of`]).
    pub tags: Vec<String>,
    /// `Id:` under it: see [`Expectation::stable_id`].
    pub stable_id: Option<String>,
}

/// "As a tea drinker, I want …, so that …", told through one or more scenarios.
#[derive(Clone, Debug)]
pub struct Story {
    pub id: StoryId,
    pub section: SectionId,
    pub name: String,
    pub slug: String,
    /// The user story: its "As a …", "I want …" and "So that …" lines.
    pub narrative: Vec<String>,
    /// The rest of the story's text: its introduction in the docs.
    pub description: Vec<String>,
    pub span: Span,
    pub scenarios: Vec<Scenario>,
    pub approval: Option<Approval>,
    /// `Tags:` written on it (not those it has from where it is: see [`Suite::tags_of`]).
    pub tags: Vec<String>,
    /// `Id:` under it: see [`Expectation::stable_id`].
    pub stable_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    pub slug: String,
    pub description: Vec<String>,
    pub span: Span,
    /// Arranged on top of the Background before the first step.
    pub given: Condition,
    pub given_steps: Vec<StepText>,
    pub steps: Vec<StoryStep>,
}

/// One "When …" of a story and the "Then …"s the story checks after it.
#[derive(Clone, Debug)]
pub struct StoryStep {
    pub action: Trigger,
    pub checks: Vec<Fact>,
    pub steps: Vec<StepText>,
    pub span: Span,
    /// Which written step it came from: a phrase of several actions makes several steps of
    /// one group, which docs show as one step.
    pub group: usize,
    /// The group's lines as written (When, And, Then), on its first step only. `steps` has
    /// what each step does, phrases spelt out, for the test report.
    pub written: Vec<StepText>,
}

/// A whole suite: the vocabulary, its sections (the first is the root), and the expectations
/// and stories written against them.
#[derive(Clone, Debug, Default)]
pub struct Suite {
    pub name: String,
    pub vocabulary: Vocabulary,
    /// The root section's start, which every section builds on.
    pub background: Condition,
    pub background_steps: Vec<StepText>,
    pub sections: Vec<Section>,
    pub features: Vec<Feature>,
    pub expectations: Vec<Expectation>,
    pub stories: Vec<Story>,
    /// `Term:`s: the glossary's definitions.
    pub glossary: Vec<Term>,
    pub sources: Sources,
    /// `Platform:`s the suite is run on; the first is the default, which untagged lines are about.
    pub platforms: Vec<String>,
    /// The platform this suite was read for (a lens on one platform's variants), if the
    /// suite declares platforms.
    pub platform: Option<String>,
    /// `About:` under a `Platform:`: what each platform is, for the docs' version menu.
    pub platform_about: Vec<(String, String)>,
    /// `Allow:` lines: warnings a part of the suite has decided to live with.
    pub allows: Vec<Allow>,
    /// `Owner:` lines: who looks after each part.
    pub owners: Vec<Owner>,
    /// The expectations written with `Examples:`, as written (see [`Expectation::row`]).
    pub tables: Vec<ExampleTable>,
    /// The invariants' ids, worked out the first time [`Suite::invariants`] is asked: it is asked
    /// at every step of every test. A suite's expectations don't change once it is loaded.
    #[doc(hidden)]
    pub invariant_ids: std::sync::OnceLock<Vec<ExpId>>,
    /// Per state, the transitions that set it, worked out the first time
    /// [`Suite::setters_of`] is asked.
    #[doc(hidden)]
    pub setter_ids: std::sync::OnceLock<Vec<Vec<ExpId>>>,
}

/// `Allow: untested, big-feature`: warnings with these codes aren't reported where it applies.
/// Errors always are.
#[derive(Clone, Debug)]
pub struct Allow {
    pub codes: Vec<String>,
    /// Where the line is.
    pub span: Span,
    pub reach: Reach,
}

/// Where an [`Allow`] applies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Under a `Suite:` or `Section:` line: every file in that directory and those under it
    /// (`""` is the whole suite).
    Directory(String),
    /// Under a `Feature:`, `Expectation:` or `Story:` line: those lines of one file, the item
    /// and what is in it.
    Lines { file: String, from: u32, to: u32 },
}

impl Allow {
    /// Does this line let `d` go unreported? Only a warning at a place it reaches.
    pub fn covers(&self, d: &crate::Diagnostic) -> bool {
        if d.severity != crate::Severity::Warning || !self.codes.iter().any(|c| c == d.code) {
            return false;
        }
        d.labels.first().is_some_and(|l| self.reach.covers(&l.span))
    }
}

impl Reach {
    /// Is `at` a place this reaches?
    pub fn covers(&self, at: &Span) -> bool {
        match self {
            Reach::Directory(dir) => {
                dir.is_empty()
                    || at
                        .file
                        .strip_prefix(dir.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            }
            Reach::Lines { file, from, to } => {
                &*at.file == file.as_str() && (*from..=*to).contains(&at.line)
            }
        }
    }

    /// Whether this is nearer what it reaches than `other`, where both reach a place: lines
    /// nearer than a directory, fewer lines nearer than more, a deeper directory nearer than
    /// the one it is in.
    fn nearer_than(&self, other: &Reach) -> bool {
        match (self, other) {
            (Reach::Lines { from, to, .. }, Reach::Lines { from: f, to: t, .. }) => {
                to - from < t - f
            }
            (Reach::Lines { .. }, Reach::Directory(_)) => true,
            (Reach::Directory(_), Reach::Lines { .. }) => false,
            (Reach::Directory(a), Reach::Directory(b)) => a.len() > b.len(),
        }
    }
}

/// `Owner: @checkout-team`: who looks after a part of the suite. The nearest one owns what is
/// under it: an expectation's own over its feature's, a feature's over its section's.
#[derive(Clone, Debug)]
pub struct Owner {
    /// As written, one or more: `@checkout, @payments`.
    pub names: Vec<String>,
    pub span: Span,
    pub reach: Reach,
}

impl Owner {
    /// Is `name` one of these (an `@` before either is ignored, as is case)?
    pub fn is(&self, name: &str) -> bool {
        let norm = |n: &str| n.trim().trim_start_matches('@').to_lowercase();
        self.names.iter().any(|n| norm(n) == norm(name))
    }
}

/// `Term: <name>` and the text under it: a definition for the glossary.
#[derive(Clone, Debug)]
pub struct Term {
    pub name: String,
    pub slug: String,
    pub description: Vec<String>,
    /// `Reference:` under the term: where an outside document explains the same thing.
    pub reference: Option<Reference>,
    pub span: Span,
}

/// A link from a glossary term to documentation outside the suite (an API reference, say).
/// Documentation metadata only: it takes no part in the vocabulary, the graph or the tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// An `http` or `https` URL with no spaces, quotes, angle brackets or control characters.
    pub url: String,
    /// What the link says; the URL stands in when none was written.
    pub label: Option<String>,
}

impl Reference {
    /// Reads `<url>` or `<label> | <url>`. The error says what is wrong with the URL.
    pub fn parse(text: &str) -> Result<Reference, String> {
        let (label, url) = match text.split_once('|') {
            Some((l, u)) => (Some(l.trim()).filter(|l| !l.is_empty()), u.trim()),
            None => (None, text.trim()),
        };
        let lower = url.to_ascii_lowercase();
        let host = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"));
        match host {
            Some(h) if !h.is_empty() && !h.starts_with('/') => {}
            _ => return Err(format!("«{url}» isn't an http or https URL")),
        }
        if url.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '`')
        }) {
            return Err(format!(
                "«{url}» has a space, quote, angle bracket or other character a URL can't hold; \
                 write it percent-encoded"
            ));
        }
        Ok(Reference {
            url: url.to_string(),
            label: label.map(str::to_string),
        })
    }

    /// The text of the link.
    pub fn text(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.url)
    }
}

/// Something a test comes from, for its tags: see [`Suite::tags_of`].
#[derive(Clone, Copy, Debug)]
pub enum Tagged {
    Section(SectionId),
    Expectation(ExpId),
    Story(StoryId),
}

impl Suite {
    /// The sections a `--section` value names: a section's directory (`02-billing/invoices`), its
    /// slug, or its name, ignoring case. A name two sections share is an error that lists them.
    pub fn find_section(&self, wanted: &str) -> Result<SectionId, String> {
        let suite = self;
        let w = wanted.trim().trim_matches('/');
        let lower = w.to_lowercase();
        let by_path: Vec<_> = suite.sections.iter().filter(|s| s.path == w).collect();
        if let [s] = by_path.as_slice() {
            return Ok(s.id);
        }
        if let Some(s) = suite.sections.iter().find(|s| !w.is_empty() && s.slug == w) {
            return Ok(s.id);
        }
        let by_name: Vec<_> = suite
            .sections
            .iter()
            .filter(|s| s.name.to_lowercase() == lower)
            .collect();
        match by_name.as_slice() {
            [s] => Ok(s.id),
            [] => {
                let some: Vec<String> = suite
                    .sections
                    .iter()
                    .filter(|s| s.parent.is_some())
                    .take(8)
                    .map(|s| format!("{} ({})", s.name, s.path))
                    .collect();
                Err(format!(
                    "no section {wanted}: give a section's name, slug or directory, such as {}",
                    some.join(", ")
                ))
            }
            many => Err(format!(
                "{wanted} names {} sections; give its directory: {}",
                many.len(),
                many.iter()
                    .map(|s| s.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    /// The tags of a section, expectation or story: its own, and those of its feature and of
    /// every section it is in. Lowercase, each once, in that order.
    pub fn tags_of(&self, what: Tagged) -> Vec<String> {
        let (section, own): (SectionId, Vec<&Vec<String>>) = match what {
            Tagged::Section(s) => (s, vec![]),
            Tagged::Expectation(e) => {
                let x = self.exp(e);
                let f = self.feature(x.feature);
                (f.section, vec![&x.tags, &f.tags])
            }
            Tagged::Story(s) => {
                let st = &self.stories[s.0 as usize];
                (st.section, vec![&st.tags])
            }
        };
        let chain = self.chain(section);
        let mut out: Vec<String> = vec![];
        for t in own
            .into_iter()
            .chain(chain.iter().rev().map(|s| &s.tags))
            .flatten()
        {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
        out
    }

    /// The diagnostics without the warnings an `Allow:` line lets go, and how many each code of
    /// each `Allow:` let go (in the order of [`Suite::allows`], then of its codes).
    pub fn allowed(
        &self,
        diagnostics: Vec<crate::Diagnostic>,
    ) -> (Vec<crate::Diagnostic>, Vec<Vec<usize>>) {
        let mut used: Vec<Vec<usize>> =
            self.allows.iter().map(|a| vec![0; a.codes.len()]).collect();
        let kept = diagnostics
            .into_iter()
            .filter(|d| {
                let mut hit = false;
                for (i, a) in self.allows.iter().enumerate() {
                    if a.covers(d) {
                        if let Some(c) = a.codes.iter().position(|c| c == d.code) {
                            used[i][c] += 1;
                        }
                        hit = true;
                    }
                }
                !hit
            })
            .collect();
        (kept, used)
    }

    /// Who owns the place `at`: the nearest `Owner:` that reaches it.
    pub fn owner_at(&self, at: &Span) -> Option<&Owner> {
        let mut best: Option<&Owner> = None;
        for o in self.owners.iter().filter(|o| o.reach.covers(at)) {
            if best.is_none_or(|b| o.reach.nearer_than(&b.reach)) {
                best = Some(o);
            }
        }
        best
    }

    /// Every owner named anywhere, as written, in order of first appearance.
    pub fn all_owners(&self) -> Vec<&str> {
        let mut out: Vec<&str> = vec![];
        for n in self.owners.iter().flat_map(|o| &o.names) {
            if !out.contains(&n.as_str()) {
                out.push(n);
            }
        }
        out
    }

    pub fn exp(&self, id: ExpId) -> &Expectation {
        &self.expectations[id.0 as usize]
    }

    pub fn feature(&self, id: FeatureId) -> &Feature {
        &self.features[id.0 as usize]
    }

    pub fn story(&self, id: StoryId) -> &Story {
        &self.stories[id.0 as usize]
    }

    /// How to start the program under test for `id`: its own `Launch:`, else the nearest
    /// ancestor's.
    pub fn launch_of(&self, id: SectionId) -> Option<&str> {
        let mut at = Some(id);
        while let Some(i) = at {
            let s = self.section(i);
            if let Some(l) = &s.launch {
                return Some(l);
            }
            at = s.parent;
        }
        None
    }

    /// The platform whose results stand for section `id` in the default platform's manual: the
    /// first platform of the nearest section (itself or an ancestor) that declares any, when
    /// the default isn't among them. `None` if it runs on the default platform, or says nothing.
    pub fn shown_platform(&self, id: SectionId) -> Option<&str> {
        let default = self.platforms.first()?;
        let own = self
            .chain(id)
            .into_iter()
            .rev()
            .map(|s| &s.platforms)
            .find(|p| !p.is_empty())?;
        (!own.contains(default)).then(|| own[0].as_str())
    }

    pub fn section(&self, id: SectionId) -> &Section {
        &self.sections[id.0 as usize]
    }

    /// The root first, down to `id`.
    pub fn chain(&self, id: SectionId) -> Vec<&Section> {
        let mut out = vec![self.section(id)];
        while let Some(p) = out.last().unwrap().parent {
            out.push(self.section(p));
        }
        out.reverse();
        out
    }

    /// The top-level section `id` is in (itself, if it is one), or the root for the root: a
    /// system of its own, whose stories and flow use only its own expectations.
    pub fn top_of(&self, id: SectionId) -> SectionId {
        let chain = self.chain(id);
        chain.get(1).unwrap_or(&chain[0]).id
    }

    /// The section an expectation belongs to (its feature's).
    pub fn section_of(&self, e: ExpId) -> &Section {
        self.section(self.feature(self.exp(e).feature).section)
    }

    /// `id` and every section below it.
    pub fn subtree(&self, id: SectionId) -> Vec<SectionId> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            out.extend(self.section(out[i]).children.iter().copied());
            i += 1;
        }
        out
    }

    pub fn describe(&self, c: &Condition) -> String {
        self.vocabulary.describe(c)
    }

    /// "the user presses reset", "the dial is above 55 %", or both.
    pub fn describe_trigger(&self, t: &Trigger) -> String {
        let mut parts = vec![];
        if !t.changes.is_unconstrained() {
            parts.push(self.vocabulary.describe(&t.changes));
        }
        if let Some(e) = t.event {
            parts.push(self.vocabulary.event(e).text.clone());
        }
        if parts.is_empty() {
            "always".into()
        } else {
            parts.join(" and ")
        }
    }

    /// Transitions (expectations with a trigger), in declaration order.
    pub fn transitions(&self) -> impl Iterator<Item = &Expectation> {
        self.expectations.iter().filter(|e| !e.is_invariant())
    }

    /// The transitions that set `var` (in their Then or as a shift), in declaration order.
    pub fn setters_of(&self, var: VarId) -> &[ExpId] {
        let all = self.setter_ids.get_or_init(|| {
            let mut by: Vec<Vec<ExpId>> = vec![vec![]; self.vocabulary.variables.len()];
            for e in self.transitions() {
                let mut vars: Vec<VarId> = e.sets().collect();
                vars.sort_unstable();
                vars.dedup();
                for v in vars {
                    if let Some(list) = by.get_mut(v.0 as usize) {
                        list.push(e.id);
                    }
                }
            }
            by
        });
        all.get(var.0 as usize).map_or(&[], Vec::as_slice)
    }

    pub fn invariants(&self) -> impl Iterator<Item = &Expectation> {
        self.invariant_ids
            .get_or_init(|| {
                self.expectations
                    .iter()
                    .filter(|e| e.is_invariant())
                    .map(|e| e.id)
                    .collect()
            })
            .iter()
            .map(|&id| self.exp(id))
    }
}
