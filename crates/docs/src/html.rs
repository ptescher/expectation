//! The HTML site: nested navigation that follows the suite's sections, and pages that read
//! like a manual. A section page starts with what it assumes ("Before you begin": its setup,
//! and the expectations that lead there from its parent), then its features and stories. A
//! feature page shows each behaviour with a screenshot of it being tested. A test page walks
//! through the steps. Plain HTML and CSS; the state map adds a small script for panning and
//! zooming, and works without it.

use crate::{
    Docs, Facts, NO_SCREENSHOT, NOT_SUPPORTED, Page, action_heading, feature_slug, missing_shot,
    narrative, status_label, values, verdict_label,
};
use crate::{manual, voice};
use expectation_graph::Node;
use expectation_model::text::paragraphs;
use expectation_model::{ExpId, FeatureId, Keyword, PhraseBody, SectionId, StepText, Suite};
use expectation_story::{
    Attribution, Basis, Because, CaptureState, Check, CheckResult, Completeness, Credit, Exchange,
    Origin, Role, Source, State, Status, StepResult, Verdict, exchange,
};
use std::collections::HashMap;
use std::fmt::Write;

/// "2 lines, 1 branch, 0 functions".
pub(crate) fn counted(l: u64, b: u64, f: u64) -> String {
    let pl = |n: u64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    format!(
        "{}, {}, {}",
        pl(l, "line", "lines"),
        pl(b, "branch", "branches"),
        pl(f, "function", "functions")
    )
}

/// What a capture's "new" numbers say, in words.
fn new_since(c: &expectation_story::Capture) -> String {
    let Some([l, b, f]) = c.new else {
        return match c.basis {
            Basis::Baseline => "the first capture: what ran before the test".into(),
            Basis::Restart => "the program restarted, so nothing is attributed".into(),
            _ => "can't be told".into(),
        };
    };
    let what = counted(l, b, f);
    match c.basis {
        Basis::Step => what,
        Basis::Since(from) => {
            format!("{what}, since step {from} (the captures between are missing)")
        }
        _ => what,
    }
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Here {
    Section(SectionId),
    Feature(FeatureId),
    /// A hand-written page of the outline.
    Page(usize),
    /// A written story, as a tutorial.
    Tutorial(usize),
    /// Any test's report (stories and generated ones).
    Test(usize),
    Tests,
    /// The tests of one section, when the test report is split.
    TestsIn(SectionId),
    /// The program's controls and which tests used them.
    Interactions,
    /// A contract's coverage, by its index in `Docs::contracts`.
    Contract(usize),
    Map,
    /// The map of one section, when the map is split.
    MapIn(SectionId),
    /// The app's states and the moves between them.
    States,
    /// The states from one section's setup, when the state map is split.
    StatesIn(SectionId),
    /// The definitions of the suite's terms.
    Glossary,
    /// The states, events and phrases the tests are written in.
    Vocabulary,
    Theme,
}

/// Above this many tests (or expectations, for the maps), the test report, the map and the state
/// map are an index of one page per section, so no page grows with the whole suite.
pub(crate) const SPLIT_OVER: usize = 300;

/// More subsections than this under a section are folded in the navigation of a page that isn't in them.
const NAV_SIBLINGS: usize = 30;

struct Site<'a> {
    d: &'a Docs<'a>,
    f: &'a Facts,
    /// The pages in reading order, and where each is, for previous/next links.
    order: Vec<Here>,
    position: HashMap<Here, usize>,
    /// Each section's tutorials (plans that are stories), by section.
    stories: Vec<Vec<usize>>,
    /// The state map, searched once for its page or the pages it is split into.
    state_map: std::cell::OnceCell<expectation_graph::states::StateMap>,
}

impl<'a> Site<'a> {
    fn new(d: &'a Docs<'a>, f: &'a Facts) -> Self {
        let tutorials_only = d.outline.is_some_and(|o| o.next_tutorials);
        let mut order: Vec<Here> = manual::reading_order(d)
            .into_iter()
            .filter(|r| !(tutorials_only && matches!(r, manual::Reading::Feature(_))))
            .map(|r| match r {
                manual::Reading::Section(id) => Here::Section(id),
                manual::Reading::Tutorial(i) => Here::Tutorial(i),
                manual::Reading::Feature(f) => Here::Feature(f),
                manual::Reading::Page(i) => Here::Page(i),
            })
            .collect();
        // With an outline the glossary is the last page of the chain, so Next reaches it.
        if d.outline.is_some() {
            order.push(Here::Glossary);
        }
        let position = order.iter().enumerate().map(|(i, h)| (*h, i)).collect();
        let mut stories = vec![vec![]; d.suite.sections.len()];
        for (i, plan) in d.plans.iter().enumerate() {
            if matches!(plan.origin, Origin::Story { .. }) {
                stories[plan.section.0 as usize].push(i);
            }
        }
        Site {
            d,
            f,
            order,
            position,
            stories,
            state_map: Default::default(),
        }
    }
}

pub fn pages(d: &Docs, f: &Facts) -> Vec<Page> {
    let site = Site::new(d, f);
    let s = d.suite;
    let mut pages = vec![];
    // A partial build writes only its sections' pages, and none of those about the whole suite.
    let whole = d.partial.is_none();
    for section in s.sections.iter().filter(|x| d.includes(x.id)) {
        pages.push(Page {
            path: format!("site/{}", site.section_url(section.id)),
            content: site.section_page(section.id),
        });
    }
    for i in 0..d.outline.filter(|_| whole).map_or(0, |o| o.pages.len()) {
        pages.push(Page {
            path: format!("site/{}", site.page_url(i)),
            content: site.authored_page(i),
        });
    }
    for feature in s.features.iter().filter(|x| d.includes(x.section)) {
        pages.push(Page {
            path: format!("site/{}", site.feature_url(feature.id)),
            content: site.feature_page(feature.id),
        });
    }
    for i in (0..d.plans.len()).filter(|&i| d.includes(d.plans[i].section)) {
        pages.push(Page {
            path: format!("site/{}", site.test_url(i)),
            content: site.test_page(i),
        });
        if matches!(d.plans[i].origin, Origin::Story { .. }) {
            pages.push(Page {
                path: format!("site/{}", site.tutorial_url(i)),
                content: site.tutorial_page(i),
            });
        }
    }
    if whole {
        pages.push(Page {
            path: "site/tests.html".into(),
            content: site.tests_page(),
        });
    }
    if site.split_tests() {
        for (n, tests) in site.tests_by_section().iter().enumerate() {
            if !tests.is_empty() && d.includes(SectionId(n as u32)) {
                let id = SectionId(n as u32);
                pages.push(Page {
                    path: format!("site/{}", site.tests_url(id)),
                    content: site.section_tests_page(id, tests),
                });
            }
        }
    }
    if site.split_map() {
        for id in site.state_roots().into_iter().filter(|&x| d.includes(x)) {
            pages.push(Page {
                path: format!("site/{}", site.states_url(id)),
                content: site.section_states_page(id),
            });
        }
        for section in s.sections.iter().filter(|x| d.includes(x.id)) {
            let own = site.exps_of(section.id);
            if !own.is_empty() {
                pages.push(Page {
                    path: format!("site/{}", site.map_url(section.id)),
                    content: site.section_map_page(section.id, &own),
                });
            }
        }
    }
    let controls = if whole { d.control_rows() } else { vec![] };
    if !controls.is_empty() {
        pages.push(Page {
            path: "site/interactions.html".into(),
            content: site.interactions_page(&controls),
        });
    }
    for i in (0..d.contracts.len()).filter(|_| whole) {
        pages.push(Page {
            path: format!("site/{}", site.contract_url(i)),
            content: site.contract_page(i),
        });
    }
    if whole {
        pages.push(Page {
            path: "site/map.html".into(),
            content: site.map_page(),
        });
        pages.push(Page {
            path: "site/states.html".into(),
            content: site.states_page(),
        });
        pages.push(Page {
            path: "site/vocabulary.html".into(),
            content: site.vocabulary_page(),
        });
        pages.push(Page {
            path: "site/glossary.html".into(),
            content: site.glossary_page(),
        });
    }
    pages.push(Page {
        path: "site/assets/theme.css".into(),
        content: expectation_theme::css::stylesheet(),
    });
    // The navigation is the whole tree; in a partial build its links to pages not written go
    // to the full manual, or read as text.
    let theme_page = if whole {
        Some(Page {
            path: "site/theme.html".into(),
            content: site.theme_page(),
        })
    } else {
        None
    };
    let mut built: std::collections::HashSet<String> =
        pages.iter().map(|p| p.path.clone()).collect();
    built.extend(theme_page.iter().map(|p| p.path.clone()));
    pages.push(Page {
        path: "site/assets/nav.js".into(),
        content: site.nav_script(d.partial.map(|p| (&built, p.base_url.as_deref()))),
    });
    pages.push(Page {
        path: "site/assets/style.css".into(),
        content: STYLE.into(),
    });
    if let Some(css) = d.look.stylesheet {
        pages.push(Page {
            path: crate::CUSTOM_CSS.into(),
            content: css.into(),
        });
    }
    pages.extend(theme_page);
    pages.push(Page {
        path: NOT_SUPPORTED.into(),
        content: placeholder(
            "Not supported yet",
            "The test driver cannot do this step yet",
        ),
    });
    pages.push(Page {
        path: NO_SCREENSHOT.into(),
        content: placeholder(
            "No screenshot",
            "This step did not run, or it took no picture",
        ),
    });
    pages
}

impl Site<'_> {
    fn suite(&self) -> &Suite {
        self.d.suite
    }

    fn section_url(&self, id: SectionId) -> String {
        let s = self.suite().section(id);
        if s.parent.is_none() {
            "index.html".into()
        } else {
            format!("section-{}.html", s.slug)
        }
    }

    fn feature_url(&self, id: FeatureId) -> String {
        format!(
            "feature-{}.html",
            feature_slug(self.suite(), self.suite().feature(id))
        )
    }

    fn exp_url(&self, e: ExpId) -> String {
        let x = self.suite().exp(e);
        if x.hidden {
            // It has no entry on its topic page: the report of a test that covers it is where it is read.
            return match self.f.first_test(e) {
                Some(i) => self.test_url(i),
                None => "tests.html".into(),
            };
        }
        format!("{}#{}", self.feature_url(x.feature), x.slug)
    }

    fn contract_url(&self, i: usize) -> String {
        format!("contract-{}.html", self.d.contract_slugs()[i])
    }

    fn test_url(&self, i: usize) -> String {
        format!("test-{}.html", self.d.plans[i].slug)
    }

    fn tutorial_url(&self, i: usize) -> String {
        format!("tutorial-{}.html", self.d.plans[i].slug)
    }

    fn tutorial_link(&self, i: usize) -> String {
        format!(
            r#"<a href="{}">{}</a>"#,
            esc(&self.tutorial_url(i)),
            esc(&self.short_title(i))
        )
    }

    /// Where a test is read about: its tutorial for a story, its report otherwise.
    fn read_url(&self, i: usize) -> String {
        match self.d.plans[i].origin {
            Origin::Story { .. } => self.tutorial_url(i),
            Origin::Coverage { .. } | Origin::Reaching { .. } => self.test_url(i),
        }
    }

    fn exp_link(&self, e: ExpId) -> String {
        format!(
            r#"<a href="{}">{}</a>"#,
            esc(&self.exp_url(e)),
            esc(&self.suite().exp(e).name)
        )
    }

    fn test_link(&self, i: usize) -> String {
        format!(
            r#"<a href="{}">{}</a>"#,
            esc(&self.test_url(i)),
            esc(&self.d.plans[i].title)
        )
    }

    /// A section's own test report, when the test report is split.
    fn tests_url(&self, id: SectionId) -> String {
        format!("tests-{}.html", self.section_key(id))
    }

    /// A section's own map, when the map is split.
    fn map_url(&self, id: SectionId) -> String {
        format!("map-{}.html", self.section_key(id))
    }

    /// The states from a section's setup, when the state map is split.
    fn states_url(&self, id: SectionId) -> String {
        format!("states-{}.html", self.section_key(id))
    }

    /// The sections the state map starts from: those with a setup of their own, in order.
    fn state_roots(&self) -> Vec<SectionId> {
        let mut out: Vec<SectionId> = expectation_graph::roots(self.suite())
            .into_iter()
            .map(|(_, s)| s)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    fn section_key(&self, id: SectionId) -> String {
        match self.suite().section(id) {
            x if x.parent.is_none() || x.slug.is_empty() => "suite".into(),
            x => x.slug.clone(),
        }
    }

    /// "Billing › Invoices": a section with the sections it is in.
    fn chain_name(&self, id: SectionId) -> String {
        let chain: Vec<String> = self
            .suite()
            .chain(id)
            .iter()
            .map(|x| x.name.clone())
            .collect();
        chain.join(" › ")
    }

    /// The tests of each section, by section id.
    fn tests_by_section(&self) -> Vec<Vec<usize>> {
        let mut by = vec![vec![]; self.suite().sections.len()];
        for (i, p) in self.d.plans.iter().enumerate() {
            by[p.section.0 as usize].push(i);
        }
        by
    }

    /// A section's own expectations: those of its features.
    fn exps_of(&self, id: SectionId) -> Vec<ExpId> {
        let s = self.suite();
        s.section(id)
            .features
            .iter()
            .flat_map(|&f| s.feature(f).expectations.clone())
            .collect()
    }

    pub(crate) fn split_tests(&self) -> bool {
        self.d.plans.len() > SPLIT_OVER
    }

    pub(crate) fn split_map(&self) -> bool {
        self.suite().expectations.len() > SPLIT_OVER
    }

    fn page_url(&self, i: usize) -> String {
        format!("page-{}.html", self.outline().pages[i].slug)
    }

    /// The outline; only called when there are hand-written pages to link to.
    fn outline(&self) -> &crate::outline::Outline {
        self.d
            .outline
            .expect("hand-written pages come from the outline")
    }

    fn section_link(&self, id: SectionId) -> String {
        format!(
            r#"<a href="{}">{}</a>"#,
            esc(&self.section_url(id)),
            esc(&self.suite().section(id).name)
        )
    }

    fn verdict_badge(&self, e: ExpId) -> String {
        let v = self.f.verdict(e);
        let class = match v {
            Some(Verdict::Verified) => "ok",
            Some(Verdict::Failed) => "bad",
            Some(Verdict::Unsupported) => "warn",
            Some(Verdict::Pending) => "pending",
            _ => "idle",
        };
        format!(r#"<span class="badge {class}">{}</span>"#, verdict_label(v))
    }

    fn status_badge(&self, s: Status) -> String {
        let class = match s {
            Status::Passed => "ok",
            Status::Failed => "bad",
            Status::Unsupported => "warn",
            Status::Pending => "pending",
            _ => "idle",
        };
        format!(r#"<span class="badge {class}">{}</span>"#, status_label(s))
    }

    /// Prose with its `code` and `[[links]]`.
    fn prose(&self, text: &str) -> String {
        let mut o = String::new();
        for part in manual::inline(text) {
            match part {
                manual::Inline::Text(t) => o.push_str(&esc(t)),
                manual::Inline::Code(c) => {
                    let _ = write!(o, "<code>{}</code>", esc(c));
                }
                manual::Inline::Link(name) => match manual::find(self.d, name) {
                    Some(r) => {
                        let _ = write!(
                            o,
                            r#"<a href="{}">{}</a>"#,
                            esc(&self.ref_url(r)),
                            esc(name)
                        );
                    }
                    None => o.push_str(&esc(name)),
                },
            }
        }
        o
    }

    fn ref_url(&self, r: manual::Ref) -> String {
        match r {
            manual::Ref::Section(id) => self.section_url(id),
            manual::Ref::Feature(f) => self.feature_url(f),
            manual::Ref::Exp(e) => self.exp_url(e),
            manual::Ref::Tutorial(i) => self.tutorial_url(i),
            manual::Ref::Term(t) => format!("glossary.html#{}", self.suite().glossary[t].slug),
            manual::Ref::Page(i) => self.page_url(i),
        }
    }

    /// The written stories' tests in a section (not the generated ones).
    fn stories_in(&self, id: SectionId) -> &[usize] {
        &self.stories[id.0 as usize]
    }

    fn short_title(&self, i: usize) -> String {
        manual::short_title(self.suite(), &self.d.plans[i])
    }

    fn here_link(&self, h: Here) -> (String, String) {
        match h {
            Here::Section(id) => (self.section_url(id), self.suite().section(id).name.clone()),
            Here::Feature(id) => (self.feature_url(id), self.suite().feature(id).name.clone()),
            Here::Page(i) => (self.page_url(i), self.outline().pages[i].title.clone()),
            Here::Tutorial(i) => (self.tutorial_url(i), self.short_title(i)),
            Here::Test(i) => (self.test_url(i), self.d.plans[i].title.clone()),
            Here::Tests => ("tests.html".into(), "Test report".into()),
            Here::TestsIn(id) => (
                self.tests_url(id),
                format!("Tests: {}", self.chain_name(id)),
            ),
            Here::MapIn(id) => (self.map_url(id), format!("Map: {}", self.chain_name(id))),
            Here::StatesIn(id) => (
                self.states_url(id),
                format!("State map: {}", self.chain_name(id)),
            ),
            Here::Interactions => ("interactions.html".into(), "Interactions".into()),
            Here::Contract(i) => (
                self.contract_url(i),
                self.d.contracts[i].contract.name.clone(),
            ),
            Here::Map => ("map.html".into(), "Map".into()),
            Here::States => ("states.html".into(), "State map".into()),
            Here::Glossary => ("glossary.html".into(), "Glossary".into()),
            Here::Vocabulary => ("vocabulary.html".into(), "Test vocabulary".into()),
            Here::Theme => ("theme.html".into(), "Theme".into()),
        }
    }

    /// The section a page sits in, for breadcrumbs and for opening the navigation.
    fn section_of(&self, h: Here) -> Option<SectionId> {
        match h {
            Here::Section(id) => Some(id),
            Here::Feature(f) => Some(self.suite().feature(f).section),
            Here::Test(i) | Here::Tutorial(i) => Some(self.d.plans[i].section),
            _ => None,
        }
    }

    /// The platform whose results a page shows, when it isn't the manual's own: the page is in a
    /// section that runs on other platforms than the default, and this is the default's manual.
    fn shown_for(&self, here: Here) -> Option<&str> {
        let s = self.suite();
        if s.platform.as_deref() != s.platforms.first().map(String::as_str) {
            return None;
        }
        s.shown_platform(self.section_of(here)?)
    }

    /// "Shown for sim: …", on a page whose results are another platform's.
    fn shown_note(&self, here: Here) -> String {
        let Some(p) = self.shown_for(here) else {
            return String::new();
        };
        let s = self.suite();
        let default = s.platforms.first().map_or("", String::as_str);
        let about = s
            .platform_about
            .iter()
            .find(|(n, _)| n == p)
            .map_or(String::new(), |(_, t)| format!(": {}", esc(t)));
        format!(
            r#"<p class="shown-for">Shown for <strong>{}</strong>{about}. This part isn't run on {}; the version menu has the others.</p>"#,
            esc(p),
            esc(default)
        )
    }

    fn nav(&self, here: Here) -> String {
        let open: Vec<SectionId> = self
            .section_of(here)
            .map(|s| self.suite().chain(s).iter().map(|x| x.id).collect())
            .unwrap_or_default();
        let mut o = String::from(r#"<nav class="side" aria-label="Contents"><ul class="tree">"#);
        self.nav_section(&mut o, SectionId(0), &open, here);
        o.push_str("</ul>");
        if self.d.outline.is_none() {
            o.push_str("<ul class=\"tree extra\"><li class=\"label\">Reference</li>");
            // The test report, the map and the theme are for the people who write the specs, not the reader.
            o.push_str(&self.glossary_link(here));
            o.push_str("</ul>");
        }
        if self.d.reader() {
            // The test report, with the map and the vocabulary behind it, is for developers: one entry.
            o.push_str(&format!(
                "<ul class=\"tree extra\"><li class=\"label\">For developers</li><li><a href=\"tests.html\"{}>Test report</a></li></ul>",
                if here == Here::Tests { r#" class="current""# } else { "" }
            ));
        }
        o.push_str("</nav>");
        o
    }

    /// A section in the navigation. Only the sections on the way to this page are written out;
    /// the others are a link with nothing under it, which `assets/nav.js` fills in when it is
    /// opened. A page's size then depends on its own surroundings, not on the size of the manual.
    fn nav_section(&self, o: &mut String, id: SectionId, open: &[SectionId], here: Here) {
        let s = self.suite().section(id);
        let cur = |h: Here| if h == here { r#" class="current""# } else { "" };
        let title = format!(
            r#"<a href="{}"{}>{}</a>"#,
            esc(&self.section_url(id)),
            cur(Here::Section(id)),
            esc(&s.name)
        );
        if s.parent.is_none() {
            let inner = if self.d.outline.is_some() {
                self.nav_parts(open, here)
            } else {
                self.nav_inner(id, open, here)
            };
            let _ = write!(o, r#"<li class="root">{title}<ul>{inner}</ul></li>"#);
        } else if open.contains(&id) {
            let inner = self.nav_inner(id, open, here);
            let _ = write!(
                o,
                r#"<li class="section"><details open><summary>{title}</summary><ul>{inner}</ul></details></li>"#
            );
        } else {
            let _ = write!(
                o,
                r#"<li class="section"><details data-nav="{}"><summary>{title}</summary><ul></ul></details></li>"#,
                esc(&self.section_url(id))
            );
        }
    }

    /// What is under a section: its tutorials, its topics and its subsections.
    fn nav_inner(&self, id: SectionId, open: &[SectionId], here: Here) -> String {
        let s = self.suite().section(id);
        let cur = |h: Here| if h == here { r#" class="current""# } else { "" };
        let mut inner = String::new();
        let stories = self.stories_in(id);
        if !stories.is_empty() {
            inner.push_str(r#"<li class="label">Tutorials</li>"#);
            for &i in stories {
                let _ = write!(
                    inner,
                    r#"<li><a href="{}"{}>{}</a></li>"#,
                    esc(&self.tutorial_url(i)),
                    cur(Here::Tutorial(i)),
                    esc(&self.short_title(i))
                );
            }
            if !s.features.is_empty() {
                inner.push_str(r#"<li class="label">Topics</li>"#);
            }
        }
        for &f in &s.features {
            let _ = write!(
                inner,
                r#"<li><a href="{}"{}>{}</a></li>"#,
                esc(&self.feature_url(f)),
                cur(Here::Feature(f)),
                esc(&self.suite().feature(f).name)
            );
        }
        let kids = self.nav_children(id);
        // Beside a section with very many subsections, the page lists only those on the way to
        // it; the rest come with the script, so a page doesn't carry a list as long as the manual.
        if kids.len() > NAV_SIBLINGS {
            let (now, later): (Vec<_>, Vec<_>) = kids.iter().partition(|c| open.contains(c));
            for &c in now {
                self.nav_section(&mut inner, c, open, here);
            }
            if !later.is_empty() {
                let _ = write!(
                    inner,
                    r#"<li class="section"><details data-nav="{}"><summary>{} more sections</summary><ul></ul></details></li>"#,
                    esc(&self.nav_more(id)),
                    later.len()
                );
            }
        } else {
            for c in kids {
                self.nav_section(&mut inner, c, open, here);
            }
        }
        inner
    }

    /// A section's subsections that the navigation lists under it.
    fn nav_children(&self, id: SectionId) -> Vec<SectionId> {
        self.suite()
            .section(id)
            .children
            .iter()
            .copied()
            .filter(|&c| !self.d.outline.is_some_and(|o| o.listed(c)))
            .collect()
    }

    /// The key in `assets/nav.js` of the subsections a page leaves out.
    fn nav_more(&self, id: SectionId) -> String {
        format!("{}#sections", self.section_url(id))
    }

    /// `assets/nav.js`: what is under each section, written once for the whole site, and the
    /// few lines that put it in when a section is opened.
    fn nav_script(
        &self,
        partial: Option<(&std::collections::HashSet<String>, Option<&str>)>,
    ) -> String {
        let mut o = String::from("window.EXPECTATION_NAV = {");
        let mut first = true;
        let mut entry = |o: &mut String, key: String, html: String| {
            if !first {
                o.push(',');
            }
            first = false;
            let html = match partial {
                Some((built, base)) => crate::partial::html(&html, "site", built, base),
                None => html,
            };
            let _ = write!(o, "\n{}: {}", js_string(&key), js_string(&html));
        };
        for s in &self.suite().sections {
            if s.parent.is_some() {
                let html = self.nav_inner(s.id, &[], Here::Tests);
                entry(&mut o, self.section_url(s.id), html);
            }
            let kids = self.nav_children(s.id);
            if kids.len() > NAV_SIBLINGS && !(s.parent.is_none() && self.d.outline.is_some()) {
                let mut html = String::new();
                for c in kids {
                    self.nav_section(&mut html, c, &[], Here::Tests);
                }
                entry(&mut o, self.nav_more(s.id), html);
            }
        }
        o.push_str(
            "\n};\ndocument.addEventListener('toggle', function (e) {\n  var d = e.target;\n  \
             if (!d.open || !d.dataset || !d.dataset.nav) return;\n  var ul = d.querySelector(':scope > ul');\n  \
             var html = window.EXPECTATION_NAV[d.dataset.nav];\n  if (ul && !ul.firstChild && html) ul.innerHTML = html;\n}, true);\n",
        );
        o
    }

    fn glossary_link(&self, here: Here) -> String {
        let (url, name) = self.here_link(Here::Glossary);
        let cur = if here == Here::Glossary {
            r#" class="current""#
        } else {
            ""
        };
        format!(r#"<li><a href="{url}"{cur}>{name}</a></li>"#)
    }

    /// The outline's parts in the navigation: a label for each, then its chapters and pages.
    fn nav_parts(&self, open: &[SectionId], here: Here) -> String {
        let outline = self.outline();
        let mut o = String::new();
        for part in &outline.parts {
            let _ = write!(o, r#"<li class="label">{}</li>"#, esc(&part.name));
            for item in &part.items {
                match *item {
                    crate::outline::Item::Section(id) => self.nav_section(&mut o, id, open, here),
                    crate::outline::Item::Page(i) => {
                        let cur = if here == Here::Page(i) {
                            r#" class="current""#
                        } else {
                            ""
                        };
                        let _ = write!(
                            o,
                            r#"<li><a href="{}"{cur}>{}</a></li>"#,
                            esc(&self.page_url(i)),
                            esc(&outline.pages[i].title)
                        );
                    }
                }
            }
            if part.name == "Reference" {
                o.push_str(&self.glossary_link(here));
            }
        }
        o
    }

    fn crumbs(&self, here: Here) -> String {
        let mut parts: Vec<String> = vec![];
        if let (Here::Page(i), Some(o)) = (here, self.d.outline) {
            let part = &o.parts[o.pages[i].part];
            return format!(
                r#"<p class="crumbs">{} <span>›</span> {}</p>"#,
                self.section_link(SectionId(0)),
                esc(&part.name)
            );
        }
        if let Some(sec) = self.section_of(here) {
            let anchor = self
                .d
                .outline
                .and_then(|o| o.anchor(self.suite(), sec).map(|a| (o, a)));
            let chain = self.suite().chain(sec);
            // With an outline, the way back starts at the part and the chapter the section is
            // placed in, not at the parent it has in the specs.
            let from = anchor.map_or(0, |(_, (_, top))| {
                chain.iter().position(|s| s.id == top).unwrap_or(0)
            });
            if let Some((o, (part, _))) = anchor {
                parts.push(self.section_link(SectionId(0)));
                parts.push(esc(&o.parts[part].name));
            }
            for s in &chain[from..] {
                if here != Here::Section(s.id) {
                    parts.push(self.section_link(s.id));
                }
            }
        } else {
            parts.push(self.section_link(SectionId(0)));
        }
        if parts.is_empty() {
            return String::new();
        }
        format!(
            r#"<p class="crumbs">{}</p>"#,
            parts.join(r#" <span>›</span> "#)
        )
    }

    fn summary(&self) -> String {
        let Some(r) = self.d.report else {
            return "Tests not run".into();
        };
        let mut parts = vec![format!("{} passed", r.count(Status::Passed))];
        if r.count(Status::Failed) > 0 {
            parts.push(format!("{} failed", r.count(Status::Failed)));
        }
        if r.count(Status::Unsupported) > 0 {
            parts.push(format!(
                "{} not supported yet",
                r.count(Status::Unsupported)
            ));
        }
        if r.count(Status::Pending) > 0 {
            parts.push(format!("{} pending", r.count(Status::Pending)));
        }
        if r.count(Status::NotRun) > 0 {
            parts.push(format!("{} not run", r.count(Status::NotRun)));
        }
        format!("{} tests: {}", r.results.len(), parts.join(" · "))
    }

    /// The dropdown that moves to the same page of another platform's manual (or its first
    /// page, if it has none like it). Nothing when the suite has one platform.
    fn platform_picker(&self, file: &str, shown: Option<&str>) -> String {
        let s = self.suite();
        let Some(current) = s.platform.as_deref().filter(|_| s.platforms.len() > 1) else {
            return String::new();
        };
        let root = |p: &str| {
            if s.platforms[0] == p {
                String::new()
            } else {
                format!("platforms/{}/", expectation_model::text::slug(p))
            }
        };
        // From site/ up to the docs directory.
        let up = "../".repeat(root(current).matches('/').count() + 1);
        let mut o = String::from(
            r#"<label class="platform">Version of this manual <select aria-label="Version of this manual" onchange="location.href=this.value">"#,
        );
        for p in &s.platforms {
            let target = format!("site/{file}");
            let page = if p == current
                || self
                    .d
                    .siblings
                    .iter()
                    .find(|x| x.platform == *p)
                    .is_some_and(|x| x.pages.contains(&target))
            {
                file
            } else {
                "index.html"
            };
            let href = if p == current {
                file.to_string()
            } else {
                format!("{up}{}site/{page}", root(p))
            };
            let title = s
                .platform_about
                .iter()
                .find(|(name, _)| name == p)
                .map_or(String::new(), |(_, text)| {
                    format!(r#" title="{}""#, esc(text))
                });
            let _ = write!(
                o,
                r#"<option value="{}"{title}{}>{}</option>"#,
                esc(&href),
                if p == shown.unwrap_or(current) {
                    " selected"
                } else {
                    ""
                },
                esc(p)
            );
        }
        o.push_str("</select></label>");
        o
    }

    fn page(&self, here: Here, title: &str, body: &str) -> String {
        let order = &self.order;
        let pos = self.position.get(&here).copied();
        let mut pager = String::new();
        if let Some(p) = pos {
            pager.push_str(r#"<nav class="pager">"#);
            if let Some(prev) = p.checked_sub(1).map(|i| order[i]) {
                let (url, name) = self.here_link(prev);
                let _ = write!(
                    pager,
                    r#"<a class="prev" href="{}"><small>Previous</small>{}</a>"#,
                    esc(&url),
                    esc(&name)
                );
            }
            if let Some(&next) = order.get(p + 1) {
                let (url, name) = self.here_link(next);
                let _ = write!(
                    pager,
                    r#"<a class="next" href="{}"><small>Next</small>{}</a>"#,
                    esc(&url),
                    esc(&name)
                );
            }
            pager.push_str("</nav>");
        }
        let footer = String::new();
        let custom = if self.d.look.stylesheet.is_some() {
            "<link rel=\"stylesheet\" href=\"assets/custom.css\">\n"
        } else {
            ""
        };
        let platforms = self.platform_picker(&self.here_link(here).0, self.shown_for(here));
        let shown_note = self.shown_note(here);
        let suite = esc(&self.suite().name);
        let full = if title == self.suite().name {
            suite.clone()
        } else {
            format!("{} · {suite}", esc(title))
        };
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{full}</title>
<link rel="stylesheet" href="assets/theme.css">
<link rel="stylesheet" href="assets/style.css">
{custom}<script src="assets/nav.js" defer></script>
</head>
<body>
<header class="top"><a class="brand" href="index.html">{suite}</a>{platforms}</header>
<div class="layout">
{}
<main>
{}
{shown_note}
{body}
{pager}
{footer}
</main>
</div>
</body>
</html>
"#,
            self.nav(here),
            self.crumbs(here)
        )
    }

    fn gherkin(&self, steps: &[StepText]) -> String {
        let mut o = String::from(r#"<pre class="gherkin">"#);
        for t in steps {
            let and = matches!(t.keyword, Keyword::And | Keyword::But);
            let _ = writeln!(
                o,
                r#"{}<span class="kw">{}</span> {}"#,
                if and { "  " } else { "" },
                t.keyword.as_str(),
                esc(&t.text)
            );
        }
        o.push_str("</pre>");
        o
    }

    /// Facts as Gherkin lines: "Given …", "  And …".
    fn given_lines(&self, facts: &[String]) -> String {
        let mut o = String::from(r#"<pre class="gherkin">"#);
        for (i, f) in facts.iter().enumerate() {
            let kw = if i == 0 { "Given" } else { "  And" };
            let _ = writeln!(o, r#"<span class="kw">{kw}</span> {}"#, esc(f));
        }
        o.push_str("</pre>");
        o
    }

    /// A screenshot, or a placeholder saying why there isn't one: briefly on reading pages
    /// (`detail` false), with the test's reason on the report.
    /// `alt` says what the picture shows, for readers who can't see it: the step's outcome.
    fn figure(
        &self,
        shot: Option<&str>,
        status: Status,
        stale: bool,
        detail: bool,
        alt: &str,
    ) -> String {
        let alt = manual::plain(alt);
        let alt = if alt.is_empty() {
            "Screenshot".to_string()
        } else {
            alt
        };
        match shot {
            Some(shot) => format!(
                r#"<figure><a href="{0}"><img src="{0}" alt="{1}" loading="lazy"></a>{2}</figure>"#,
                esc(&self.d.look.screenshots.src(&self.d.look.up(), shot)),
                esc(&alt),
                if stale {
                    "<figcaption>From before this page changed.</figcaption>"
                } else if status == Status::Failed {
                    // Evidence of what went wrong, not a picture of what should be there.
                    "<figcaption>What it looked like when this failed.</figcaption>"
                } else {
                    ""
                }
            ),
            // A reader doesn't need to be told a picture is missing.
            None if self.d.reader() && !detail => String::new(),
            None => {
                let img = if status == Status::Unsupported {
                    NOT_SUPPORTED
                } else {
                    NO_SCREENSHOT
                };
                let note = if detail {
                    missing_shot(status, stale)
                } else {
                    manual::missing(status, stale)
                };
                format!(
                    r#"<figure class="placeholder"><img src="../{}" alt="{}" loading="lazy"><figcaption>{}</figcaption></figure>"#,
                    esc(img),
                    esc(note),
                    esc(note)
                )
            }
        }
    }

    /// Requests, each as a `curl` command with the response it got, where a screenshot would
    /// be. The same request sent again in a row (a check that polled) is shown once.
    fn exchanges(&self, xs: &[&Exchange], stale: bool, failed: bool) -> String {
        let mut o = String::new();
        for (x, times) in crate::collapse(xs) {
            let response = exchange::response(x);
            let (status_line, rest) = response.split_once('\n').unwrap_or((&response, ""));
            let class = match x.status {
                0 | 500.. => "s5",
                400..=499 => "s4",
                _ => "s2",
            };
            let mut notes = vec![];
            if times > 1 {
                notes.push(format!("Sent {times} times."));
            }
            if stale {
                notes.push("From before this page changed.".into());
            } else if failed {
                notes.push("What came back when this failed.".into());
            }
            let caption = if notes.is_empty() {
                String::new()
            } else {
                format!("<figcaption>{}</figcaption>", esc(&notes.join(" ")))
            };
            let _ = write!(
                o,
                r#"<figure class="exchange"><pre class="http request" aria-label="Request"><code>{}</code></pre><pre class="http response {class}" aria-label="Response"><code><span class="status">{}</span>{}{}</code></pre>{caption}</figure>"#,
                esc(&exchange::curl(x)),
                esc(status_line),
                if rest.is_empty() { "" } else { "\n" },
                esc(rest),
            );
        }
        o
    }

    /// Verdict counts for a set of expectations: "12 verified · 3 not supported yet".
    fn tally(&self, exps: &[ExpId]) -> String {
        let mut counts: Vec<(&str, &str, usize)> = vec![];
        for (v, class) in [
            (Some(Verdict::Verified), "ok"),
            (Some(Verdict::Failed), "bad"),
            (Some(Verdict::Unsupported), "warn"),
            (Some(Verdict::Pending), "pending"),
            (Some(Verdict::Untested), "idle"),
            (Some(Verdict::NotRun), "idle"),
            (None, "idle"),
        ] {
            let n = exps.iter().filter(|&&e| self.f.verdict(e) == v).count();
            if n > 0 {
                counts.push((verdict_label(v), class, n));
            }
        }
        counts
            .iter()
            .map(|(l, c, n)| format!(r#"<span class="badge {c}">{n} {l}</span>"#))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A test's first screenshot, for a thumbnail.
    fn thumbnail(&self, i: usize) -> (Option<String>, Status) {
        let status = self.f.status[i];
        let shot = self.d.report.and_then(|r| r.results.get(i)).and_then(|r| {
            r.steps
                .iter()
                .rev()
                .chain(std::iter::once(&r.start))
                .find_map(|s| s.screenshot.clone())
        });
        (shot, status)
    }

    fn story_card(&self, i: usize) -> String {
        let plan = &self.d.plans[i];
        let (shot, status) = self.thumbnail(i);
        let img = match &shot {
            Some(s) => self
                .d
                .look
                .screenshots
                .thumb(&self.d.look.up(), &self.f.thumbs, s),
            None if self.d.reader() => String::new(),
            None if status == Status::Unsupported => format!("../{NOT_SUPPORTED}"),
            None => format!("../{NO_SCREENSHOT}"),
        };
        let about = match plan.origin {
            Origin::Story { story, .. } => {
                let st = self.suite().story(story);
                match paragraphs(&st.description).into_iter().next() {
                    Some(p) => p,
                    None if !st.narrative.is_empty() => narrative(&st.narrative),
                    None => String::new(),
                }
            }
            Origin::Coverage { target } => {
                format!("Generated to reach «{}».", self.suite().exp(target).name)
            }
            Origin::Reaching { section } => format!(
                "Generated to walk into «{}».",
                self.suite().section(section).name
            ),
        };
        let _ = status;
        let img = if img.is_empty() {
            String::new()
        } else {
            format!(r#"<img src="{}" alt="" loading="lazy">"#, esc(&img))
        };
        format!(
            r#"<a class="card story" href="{}">{img}<span class="body"><strong>{}</strong><span>{}</span></span></a>"#,
            esc(&self.read_url(i)),
            esc(&self.short_title(i)),
            esc(&manual::plain(&about))
        )
    }

    fn list(&self, class: &str, ordered: bool, items: &[String]) -> String {
        let tag = if ordered { "ol" } else { "ul" };
        let mut o = format!(r#"<{tag} class="{class}">"#);
        for item in items {
            let _ = write!(o, "<li>{}</li>", self.prose(item));
        }
        let _ = write!(o, "</{tag}>");
        o
    }

    fn section_page(&self, id: SectionId) -> String {
        let s = self.suite();
        let section = s.section(id);
        if section.parent.is_none() && self.d.outline.is_some() {
            return self.home_page();
        }
        let mut o = format!("<h1>{}</h1>", esc(&section.name));
        for p in &paragraphs(&section.description) {
            let _ = write!(o, "<p class=\"lede\">{}</p>", self.prose(p));
        }
        if section.parent.is_none() {
            o.push_str(&self.platform_note());
        }

        if let Some(before) = manual::before(self.d, id) {
            o.push_str(r#"<aside class="setup" id="before-you-begin"><h2>Before you begin</h2>"#);
            if let Some(parent) = before.parent {
                let then = if before.route.is_empty() || before.route_is_detail {
                    ""
                } else {
                    " Then:"
                };
                let _ = write!(
                    o,
                    "<p>Start from the setup in {}.{then}</p>",
                    self.section_link(parent)
                );
            }
            let items: Vec<String> = before.launch.iter().chain(&before.items).cloned().collect();
            if !items.is_empty() {
                o.push_str(&self.list("before", false, &items));
            }
            if !before.route.is_empty() {
                let route = self.list("route", true, &before.route);
                if before.route_is_detail {
                    let _ = write!(
                        o,
                        r#"<details class="route"><summary>Step by step</summary>{route}</details>"#
                    );
                } else {
                    o.push_str(&route);
                }
            }
            o.push_str("</aside>");
        }

        let children: Vec<SectionId> = section
            .children
            .iter()
            .copied()
            .filter(|&c| !self.d.outline.is_some_and(|o| o.listed(c)))
            .collect();
        if !children.is_empty() {
            o.push_str(r#"<div class="cards">"#);
            for &c in &children {
                let child = s.section(c);
                let about = paragraphs(&child.description)
                    .into_iter()
                    .next()
                    .unwrap_or_default();
                let _ = write!(
                    o,
                    r#"<a class="card" href="{}"><strong>{}</strong><span>{}</span></a>"#,
                    esc(&self.section_url(c)),
                    esc(&child.name),
                    esc(&manual::plain(&about))
                );
            }
            o.push_str("</div>");
        }

        // Tutorials anywhere beneath it, in reading order.
        // The section's own first, then those of its subsections.
        let under = s.subtree(id);
        let (own, rest): (Vec<usize>, Vec<usize>) = manual::tutorials(self.d)
            .into_iter()
            .filter(|&i| under.contains(&self.d.plans[i].section))
            .partition(|&i| self.d.plans[i].section == id);
        let tutorials: Vec<usize> = own.into_iter().chain(rest).collect();
        if !tutorials.is_empty() {
            o.push_str(r#"<h2>Tutorials</h2><div class="cards stories">"#);
            for i in tutorials {
                o.push_str(&self.story_card(i));
            }
            o.push_str("</div>");
        }
        if !section.features.is_empty() {
            o.push_str("<h2>Topics</h2><dl class=\"topics\">");
            for &f in &section.features {
                let feature = s.feature(f);
                let about = paragraphs(&feature.description)
                    .into_iter()
                    .next()
                    .unwrap_or_default();
                let _ = write!(
                    o,
                    r#"<dt><a href="{}">{}</a></dt><dd>{}</dd>"#,
                    esc(&self.feature_url(f)),
                    esc(&feature.name),
                    self.prose(&about)
                );
            }
            o.push_str("</dl>");
        }

        self.page(Here::Section(id), &section.name, &o)
    }

    /// Where an expectation stands among the others: what it follows, what it leads to, and
    /// what it overrides. For the "How this is tested" block.
    fn relations(&self, e: ExpId) -> Vec<(&'static str, String)> {
        let s = self.suite();
        let mut meta = vec![];
        let parents: Vec<String> = self
            .d
            .analysis
            .flow
            .parents(e)
            .map(|p| match p {
                Node::Start => "the section's setup".to_string(),
                Node::Exp(p) => self.exp_link(p),
            })
            .collect();
        match self.d.analysis.flow.level[e.0 as usize] {
            Some(_) => meta.push(("Follows", parents.join(", "))),
            None if self.d.analysis.flow.cut_for(self.d.suite, e) => meta.push((
                "Follows",
                "nothing the search found within its limits".into(),
            )),
            None => meta.push((
                "Unreachable",
                "nothing leads to a state where it applies".into(),
            )),
        }
        let children: Vec<String> = self
            .d
            .analysis
            .flow
            .children(Node::Exp(e))
            .map(|c| self.exp_link(c))
            .collect();
        if !children.is_empty() {
            meta.push(("Leads to", children.join(", ")));
        }
        for c in self.d.analysis.exceptions() {
            let when = esc(&s.describe(&c.situation));
            if c.winner == Some(e) {
                meta.push((
                    "Overrides",
                    format!("{} when {when}", self.exp_link(c.loser().unwrap())),
                ));
            } else if c.loser() == Some(e) {
                meta.push((
                    "Overridden by",
                    format!("{} when {when}", self.exp_link(c.winner.unwrap())),
                ));
            }
        }
        let all = self.f.tested_by(e);
        let mut by: Vec<String> = all
            .iter()
            .take(5)
            .map(|&p| {
                format!(
                    "{} {}",
                    self.test_link(p),
                    self.status_badge(self.f.status[p])
                )
            })
            .collect();
        if all.len() > 5 {
            by.push(format!(
                r#"<a href="tests.html">{} more</a>"#,
                all.len() - 5
            ));
        }
        meta.push((
            "Tested by",
            if by.is_empty() {
                "nothing yet".into()
            } else {
                by.join(", ")
            },
        ));
        meta
    }

    fn exception_notes(&self, e: ExpId) -> String {
        let mut o = String::new();
        for note in manual::notes(self.d, e) {
            let text = match note {
                manual::Note::Except { when, see } if when.is_empty() => {
                    format!("<strong>Exception:</strong> see {}.", self.exp_link(see))
                }
                manual::Note::Except { when, see } => {
                    format!(
                        "<strong>Except</strong> when {}: see {}.",
                        esc(&when),
                        self.exp_link(see)
                    )
                }
                manual::Note::ExceptionTo(other) => {
                    format!("An exception to {}.", self.exp_link(other))
                }
                manual::Note::CanLeave { by, what } => {
                    format!(
                        "<strong>Exception:</strong> {} can leave {}.",
                        self.exp_link(by),
                        esc(&what)
                    )
                }
            };
            let _ = write!(o, r#"<p class="note">{text}</p>"#);
        }
        o
    }

    fn feature_page(&self, id: FeatureId) -> String {
        let s = self.suite();
        let feature = s.feature(id);
        let mut o = format!("<h1>{}</h1>", esc(&feature.name));
        for p in &paragraphs(&feature.description) {
            let _ = write!(o, "<p class=\"lede\">{}</p>", self.prose(p));
        }
        // Expectations marked `Docs: hidden` are only in the test report; a table's copies are
        // shown as one table.
        let entries = manual::entries(s, id);
        if entries.len() > 2 {
            o.push_str(r#"<nav class="toc"><strong>On this page</strong><ul>"#);
            for entry in &entries {
                let (anchor, title) = match entry {
                    manual::Entry::One(e) => (s.exp(*e).slug.clone(), esc(&s.exp(*e).name)),
                    manual::Entry::Table { table, .. } => {
                        let t = &s.tables[*table];
                        (manual::table_anchor(t), self.template(&t.title, &t.columns))
                    }
                };
                let _ = write!(o, r##"<li><a href="#{}">{title}</a></li>"##, esc(&anchor));
            }
            o.push_str("</ul></nav>");
        }
        for entry in &entries {
            match entry {
                manual::Entry::One(e) => o.push_str(&self.expectation_entry(*e)),
                manual::Entry::Table { table, rows } => o.push_str(&self.table_entry(*table, rows)),
            }
        }
        self.page(Here::Feature(id), &feature.name, &o)
    }

    /// One expectation on its topic page: what happens, a screenshot of it, and how it is tested.
    fn expectation_entry(&self, e: ExpId) -> String {
        let s = self.suite();
        let mut o = String::new();
        let x = s.exp(e);
        let _ = write!(
            o,
            r#"<section class="exp" id="{}"><h2>{}</h2>"#,
            esc(&x.slug),
            esc(&x.name)
        );
        for p in &paragraphs(&x.description) {
            let _ = write!(o, "<p>{}</p>", self.prose(p));
        }
        let how = voice::how(s, &x.steps);
        let _ = write!(o, r#"<p class="how">{}</p>"#, self.prose(&how));
        o.push_str(&self.exception_notes(e));
        match self.f.shot_of(self.d, e) {
            Some((p, step, shot)) => {
                if let Some(shot) = &shot {
                    o.push_str(&self.figure(Some(shot), Status::Passed, false, false, &how));
                }
                let r = crate::step_result(self.d, p, step);
                let xs = r.map(|r| crate::actions(&r.exchanges)).unwrap_or_default();
                o.push_str(&self.exchanges(&xs, false, false));
            }
            None => {
                let status = self
                    .f
                    .tested_by(e)
                    .first()
                    .map_or(Status::NotRun, |&p| self.f.status[p]);
                o.push_str(&self.figure(None, status, false, false, ""));
            }
        }
        let tutorials: Vec<String> = manual::shown_in(self.d, self.f, e)
            .into_iter()
            .map(|p| self.tutorial_link(p))
            .collect();
        if !tutorials.is_empty() {
            let _ = write!(
                o,
                r#"<p class="see-also">See it in {}.</p>"#,
                tutorials.join(", ")
            );
        }
        if !self.d.reader() {
            let _ = write!(
                o,
                r#"<details class="tested"><summary>How this is tested {}</summary>{}<dl class="meta">"#,
                self.verdict_badge(e),
                self.gherkin(&x.steps)
            );
            for (k, v) in self.relations(e) {
                let _ = write!(o, "<dt>{k}</dt><dd>{v}</dd>");
            }
            o.push_str("</dl></details>");
        }
        o.push_str("</section>");
        o
    }

    /// The copies of an `Examples:` table on their topic page: the title as written, then a
    /// row for each copy with what happens in it. Each row has the copy's anchor, so a link to
    /// one of them lands on its row.
    fn table_entry(&self, table: usize, rows: &[ExpId]) -> String {
        let s = self.suite();
        let t = &s.tables[table];
        let mut o = format!(
            r#"<section class="exp examples" id="{}"><h2>{}</h2>"#,
            esc(&manual::table_anchor(t)),
            self.template(&t.title, &t.columns)
        );
        for p in &paragraphs(&t.description) {
            let _ = write!(o, "<p>{}</p>", self.prose(&manual::unfilled(p, &t.columns)));
        }
        o.push_str(r#"<table class="examples"><thead><tr>"#);
        for c in &t.columns {
            let _ = write!(o, "<th>{}</th>", esc(c));
        }
        o.push_str("<th>What happens</th>");
        if !self.d.reader() {
            o.push_str("<th>Tests</th>");
        }
        o.push_str("</tr></thead><tbody>");
        for &e in rows {
            let x = s.exp(e);
            let _ = write!(o, r#"<tr id="{}">"#, esc(&x.slug));
            for v in x.row.iter().flat_map(|r| &r.values) {
                let _ = write!(o, "<td>{}</td>", esc(v));
            }
            let _ = write!(o, "<td>{}</td>", self.prose(&voice::how(s, &x.steps)));
            if !self.d.reader() {
                let _ = write!(o, "<td>{}</td>", self.verdict_badge(e));
            }
            o.push_str("</tr>");
        }
        o.push_str("</tbody></table>");
        if !self.d.reader() {
            o.push_str(r#"<details class="tested"><summary>How this is tested</summary>"#);
            o.push_str(&self.gherkin(&t.steps));
            let _ = write!(
                o,
                r#"<pre class="gherkin">{}</pre>"#,
                esc(&manual::examples_table(t, rows.iter().map(|&e| s.exp(e))))
            );
            let tested: Vec<String> = rows
                .iter()
                .flat_map(|&e| self.f.tested_by(e))
                .take(5)
                .map(|p| self.test_link(p))
                .collect();
            if !tested.is_empty() {
                let _ = write!(
                    o,
                    r#"<dl class="meta"><dt>Tested by</dt><dd>{}</dd></dl>"#,
                    tested.join(", ")
                );
            }
            o.push_str("</details>");
        }
        o.push_str("</section>");
        o
    }

    /// A table's title, each `<column>` set as one.
    fn template(&self, title: &str, columns: &[String]) -> String {
        manual::template(title, columns)
            .into_iter()
            .map(|(t, col)| {
                if col {
                    format!("<var>{}</var>", esc(&t))
                } else {
                    esc(&t)
                }
            })
            .collect()
    }

    fn tutorial_page(&self, i: usize) -> String {
        let s = self.suite();
        let plan = &self.d.plans[i];
        let t = manual::tutorial(self.d, self.f, i).expect("tutorials are stories");
        let mut o = String::new();
        if let Some(k) = &t.kicker {
            let _ = write!(o, r#"<p class="kicker">{}</p>"#, esc(k));
        }
        let _ = write!(o, "<h1>{}</h1>", esc(&t.title));
        for p in &t.intro {
            let _ = write!(o, "<p class=\"lede\">{}</p>", self.prose(p));
        }
        if !t.before.is_empty() {
            o.push_str(r#"<aside class="setup"><h2>Before you begin</h2>"#);
            o.push_str(&self.list("before", false, &t.before));
            if let Some(d) = t.details {
                let _ = write!(
                    o,
                    r##"<p class="muted">{} has <a href="{}#before-you-begin">the setup step by step</a>.</p>"##,
                    esc(&s.section(d).name),
                    esc(&self.section_url(d))
                );
            }
            o.push_str("</aside>");
        }
        let _ = plan;
        o.push_str(r#"<ol class="steps">"#);
        for step in &t.steps {
            let _ = write!(o, r#"<li><p class="do">{}</p>"#, self.prose(&step.doing));
            if !step.seen.is_empty() {
                let _ = write!(o, r#"<p class="see">{}</p>"#, self.prose(&step.seen));
            }
            let alt = if step.seen.is_empty() {
                &step.doing
            } else {
                &step.seen
            };
            if step.shot.is_some() || step.exchanges.is_empty() {
                o.push_str(&self.figure(step.shot.as_deref(), step.status, step.stale, false, alt));
            }
            let xs: Vec<&Exchange> = step.exchanges.iter().collect();
            o.push_str(&self.exchanges(&xs, step.stale, step.status == Status::Failed));
            o.push_str("</li>");
        }
        o.push_str("</ol>");
        if !t.related.is_empty() {
            o.push_str(r#"<h2>Learn more</h2><ul class="related">"#);
            for &f in &t.related {
                let _ = write!(
                    o,
                    r#"<li><a href="{}">{}</a></li>"#,
                    esc(&self.feature_url(f)),
                    esc(&s.feature(f).name)
                );
            }
            o.push_str("</ul>");
        }
        if self.d.reader() {
            if let Some(n) = &t.narrative {
                let _ = write!(o, "<p>The user story: {}</p>", esc(n));
            }
            return self.page(Here::Tutorial(i), &t.title, &o);
        }
        let _ = write!(
            o,
            r#"<details class="tested"><summary>How this is tested {}</summary><p>This tutorial is also an acceptance test. <a href="{}">Its report</a> has every step, check and screenshot from the last run.</p>"#,
            self.status_badge(self.f.status[i]),
            esc(&self.test_url(i))
        );
        if let Some(n) = &t.narrative {
            let _ = write!(o, "<p>The user story: {}</p>", esc(n));
        }
        o.push_str(&self.gherkin(&t.written));
        o.push_str("</details>");
        self.page(Here::Tutorial(i), &t.title, &o)
    }

    /// Every test and what the last run found.
    fn tests_page(&self) -> String {
        let s = self.suite();
        let mut o = String::from(
            "<h1>Test report</h1><p class=\"lede\">Every tutorial is also an acceptance test, and generated tests \
             reach the behaviour no tutorial does. This is what the last run found.</p>",
        );
        let all: Vec<ExpId> = s.expectations.iter().map(|x| x.id).collect();
        let _ = write!(
            o,
            r#"<p class="tally">{} · expectations: {}</p>"#,
            esc(&self.summary()),
            self.tally(&all)
        );
        if let Some(text) = self.d.against_summary() {
            let _ = write!(o, r#"<p class="note against">{}</p>"#, esc(&text));
        }
        o.push_str(r#"<p>The tests use the states, actions and shorthand of the <a href="vocabulary.html">test vocabulary</a>. <a href="map.html">The map</a> shows which behaviour leads to which, <a href="states.html">the state map</a> shows the states the app gets into and how to get between them, and <a href="theme.html">the theme</a> shows the colours and type the docs are drawn in.</p>"#);
        let controls = self.d.control_rows();
        if !controls.is_empty() {
            let _ = write!(
                o,
                r#"<p>The tests found {} controls, and {} of them were never used: see the <a href="interactions.html">interactions</a>.</p>"#,
                controls.len(),
                controls.iter().filter(|r| !r.used()).count()
            );
        }
        for (i, c) in self.d.contracts.iter().enumerate() {
            let _ = write!(
                o,
                r#"<p>{}: <a href="{}">{}</a>: {} observed, {} not observed, {} unknown.</p>"#,
                esc(&c.contract.kind_or_default()),
                esc(&self.contract_url(i)),
                esc(&c.contract.name),
                c.count(State::Observed),
                c.count(State::NotObserved),
                c.count(State::Unknown)
            );
        }
        let by = self.tests_by_section();
        if self.split_tests() {
            o.push_str(
                "<h2>By section</h2><table class=\"tests\"><thead><tr><th>Section</th><th>Tests</th><th>Results</th></tr></thead><tbody>",
            );
            for section in &s.sections {
                let tests = &by[section.id.0 as usize];
                if tests.is_empty() {
                    continue;
                }
                let _ = write!(
                    o,
                    r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td></tr>"#,
                    esc(&self.tests_url(section.id)),
                    esc(&self.chain_name(section.id)),
                    tests.len(),
                    self.status_counts(tests)
                );
            }
            o.push_str("</tbody></table>");
            let open = all
                .iter()
                .filter(|&&e| self.f.verdict(e).is_some_and(|v| v != Verdict::Verified))
                .count();
            if open > 0 {
                let _ = write!(
                    o,
                    "<p>{open} expectations aren't verified yet; each section's page lists its own.</p>"
                );
            }
        } else {
            for section in &s.sections {
                let tests = &by[section.id.0 as usize];
                if tests.is_empty() {
                    continue;
                }
                let _ = write!(o, "<h2>{}</h2>", esc(&self.chain_name(section.id)));
                o.push_str(&self.tests_table(tests));
            }
            o.push_str(&self.not_verified(&all));
        }
        self.page(Here::Tests, "Test report", &o)
    }

    /// One section's tests, when the test report is split.
    fn section_tests_page(&self, id: SectionId, tests: &[usize]) -> String {
        let mut o = format!(
            r#"<p class="kicker"><a href="tests.html">Test report</a></p><h1>{}</h1><p class="tally">{}</p>"#,
            esc(&self.chain_name(id)),
            self.status_counts(tests)
        );
        o.push_str(&self.tests_table(tests));
        o.push_str(&self.not_verified(&self.exps_of(id)));
        self.page(
            Here::TestsIn(id),
            &format!("Tests: {}", self.chain_name(id)),
            &o,
        )
    }

    /// A table of tests: each one's kind and result.
    fn tests_table(&self, tests: &[usize]) -> String {
        let mut o = String::from(
            "<table class=\"tests\"><thead><tr><th>Test</th><th>Kind</th><th>Result</th></tr></thead><tbody>",
        );
        for &i in tests {
            let kind = match self.d.plans[i].origin {
                Origin::Story { .. } => {
                    format!(r#"<a href="{}">tutorial</a>"#, esc(&self.tutorial_url(i)))
                }
                Origin::Coverage { .. } | Origin::Reaching { .. } => "generated".into(),
            };
            let _ = write!(
                o,
                "<tr><td>{}</td><td>{kind}</td><td>{}</td></tr>",
                self.test_link(i),
                self.status_badge(self.f.status[i])
            );
        }
        o.push_str("</tbody></table>");
        o
    }

    /// The expectations of `exps` that aren't verified, with their verdicts.
    fn not_verified(&self, exps: &[ExpId]) -> String {
        let open: Vec<ExpId> = exps
            .iter()
            .copied()
            .filter(|&e| self.f.verdict(e).is_some_and(|v| v != Verdict::Verified))
            .collect();
        if open.is_empty() {
            return String::new();
        }
        let mut o = String::from("<h2>Not verified yet</h2><ul class=\"exps\">");
        for e in open {
            let _ = write!(o, "<li>{} {}</li>", self.exp_link(e), self.verdict_badge(e));
        }
        o.push_str("</ul>");
        o
    }

    /// How many of `tests` have each result, as badges: "3 passed 1 failed".
    fn status_counts(&self, tests: &[usize]) -> String {
        let order = [
            Status::Passed,
            Status::Failed,
            Status::Skipped,
            Status::Unsupported,
            Status::Pending,
            Status::NotRun,
        ];
        order
            .iter()
            .filter_map(|&st| {
                let n = tests.iter().filter(|&&i| self.f.status[i] == st).count();
                (n > 0).then(|| {
                    self.status_badge(st)
                        .replacen("\">", &format!("\">{n} "), 1)
                })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The controls the tests found, and which tests used them.
    fn interactions_page(&self, rows: &[expectation_story::ControlRow]) -> String {
        let unused = rows.iter().filter(|r| !r.used()).count();
        let mut o = format!(
            "<h1>Interactions</h1><p class=\"lede\">The buttons, fields and other controls the tests found in the program, \
             and which tests used them. A control is used when a test's action acted on it; arranging a test's start \
             doesn't count. This is what the driver reported, not proof that these are all the controls there are. \
             <a href=\"../interactions.json\">interactions.json</a> has it for machines.</p>\
             <p class=\"tally\"><span class=\"badge idle\">{} controls</span> <span class=\"badge ok\">{} used</span> \
             <span class=\"badge warn\">{unused} never used</span></p>",
            rows.len(),
            rows.len() - unused
        );
        o.push_str("<table class=\"tests\"><thead><tr><th>View</th><th>Control</th><th>Behavior specified?</th><th>Authored stories</th><th>Generated tests</th><th>Result</th><th>Gaps</th></tr></thead><tbody>");
        for r in rows {
            let links = |v: &[usize], tutorial: bool| -> String {
                if v.is_empty() {
                    return "0".into();
                }
                let mut parts: Vec<String> = v
                    .iter()
                    .take(3)
                    .map(|&i| {
                        if tutorial {
                            format!(
                                r#"<a href="{}">{}</a>"#,
                                esc(&self.tutorial_url(i)),
                                esc(&self.short_title(i))
                            )
                        } else {
                            self.test_link(i)
                        }
                    })
                    .collect();
                if v.len() > 3 {
                    parts.push(format!("{} more", v.len() - 3));
                }
                parts.join(", ")
            };
            let mut generated = r.generated.clone();
            generated.sort_unstable();
            generated.dedup();
            let specified = if r.specified.is_empty() {
                "No".to_string()
            } else {
                let mut parts: Vec<String> = r
                    .specified
                    .iter()
                    .take(3)
                    .map(|&e| {
                        let pending = if self.suite().exp(e).pending {
                            r#" <span class="badge pending">pending</span>"#
                        } else {
                            ""
                        };
                        format!("{}{pending}", self.exp_link(e))
                    })
                    .collect();
                if r.specified.len() > 3 {
                    parts.push(format!("{} more", r.specified.len() - 3));
                }
                format!("Yes: {}", parts.join(", "))
            };
            let (class, label) = if !r.used() {
                if r.waiting.is_empty() {
                    ("warn", "never used".to_string())
                } else {
                    let w: Vec<String> = r
                        .waiting
                        .iter()
                        .map(|(s, n)| format!("{n} {}", status_label(*s)))
                        .collect();
                    ("idle", format!("not verified ({})", w.join(", ")))
                }
            } else if r.failed > 0 {
                ("bad", "failed".to_string())
            } else if r.passed > 0 {
                ("ok", "passed".to_string())
            } else {
                ("idle", "no result".to_string())
            };
            let name = if r.control.label.is_empty() {
                &r.control.id
            } else {
                &r.control.label
            };
            let kind = if r.control.kind.is_empty() {
                String::new()
            } else {
                format!(" <span class=\"muted\">({})</span>", esc(&r.control.kind))
            };
            let gaps = if r.gaps.is_empty() {
                "none".to_string()
            } else {
                r.gaps
                    .iter()
                    .map(|g| g.text())
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            let _ = write!(
                o,
                "<tr><td>{}</td><td><code>{}</code>{kind}</td><td>{specified}</td><td>{}</td><td>{}</td><td><span class=\"badge {class}\">{}</span></td><td>{}</td></tr>",
                esc(&r.control.view),
                esc(name),
                links(&r.authored(), true),
                links(&generated, false),
                esc(&label),
                esc(&gaps)
            );
        }
        o.push_str("</tbody></table>");
        self.page(Here::Interactions, "Interactions", &o)
    }

    fn test_page(&self, i: usize) -> String {
        let s = self.suite();
        let plan = &self.d.plans[i];
        let result = self.d.report.and_then(|r| r.results.get(i));
        let status = self.f.status[i];
        let mut o = format!(
            r#"<p class="kicker"><a href="tests.html">Test report</a></p><h1>{} {}</h1>"#,
            esc(&plan.title),
            self.status_badge(status)
        );
        match plan.origin {
            Origin::Story { story, .. } => {
                let st = s.story(story);
                if !st.narrative.is_empty() {
                    let _ = write!(
                        o,
                        "<blockquote>{}</blockquote>",
                        esc(&narrative(&st.narrative))
                    );
                }
                let _ = write!(
                    o,
                    r#"<p class="lede">The test behind the tutorial {}: every step it takes, what it checks and what it saw.</p>"#,
                    self.tutorial_link(i)
                );
            }
            Origin::Coverage { target } => {
                let _ = write!(
                    o,
                    "<p class=\"lede\">Generated. No story reaches {}, so this test takes the shortest route there from the setup of {}.</p>",
                    self.exp_link(target),
                    self.section_link(plan.section)
                );
            }
            Origin::Reaching { section } => {
                let _ = write!(
                    o,
                    "<p class=\"lede\">Generated. The tests in {} start there directly, so this test takes the way in, from the setup it follows, and checks that it gets there.</p>",
                    self.section_link(section)
                );
            }
        }
        if let Some(a) = self.d.against(i) {
            let said: Vec<String> = a
                .said
                .iter()
                .map(|(label, v)| format!("{label} <code>{}</code>", esc(v)))
                .collect();
            let mut line = String::new();
            if !said.is_empty() {
                let _ = write!(line, "Run against {}. ", said.join(", "));
            }
            let class = match &a.verdict {
                Some((expectation_story::Agreement::Matching, _)) | None => "note",
                Some(_) => "note warn",
            };
            if let Some((_, text)) = &a.verdict {
                line.push_str(&esc(text));
            }
            let _ = write!(o, r#"<p class="{class} against">{}</p>"#, line.trim_end());
        }
        if let Some(note) = crate::began_note(result.and_then(|r| r.began)) {
            let _ = write!(o, r#"<p class="note began">{}</p>"#, esc(note));
        }
        if let Some(e) = result.and_then(|r| r.start.error.as_ref()) {
            let class = if status == Status::Unsupported {
                "note warn"
            } else if status == Status::Pending {
                "note"
            } else {
                "note bad"
            };
            let _ = write!(o, r#"<p class="{class}">{}</p>"#, esc(e));
        }

        // The section's setup is the page's context; what the test adds to it is the news.
        o.push_str(r#"<section class="step" id="step-0"><h2>Start</h2>"#);
        let section = s.section(plan.section);
        let own: Vec<String> = plan
            .start
            .iter()
            .filter(|(v, c)| section.start.get(*v) != Some(*c))
            .map(|(v, c)| s.vocabulary.var(v).describe(c))
            .collect();
        let _ = write!(
            o,
            "<p>From the setup of {}{}</p>",
            self.section_link(plan.section),
            if own.is_empty() { "." } else { ", and:" }
        );
        if !own.is_empty() {
            o.push_str(&self.given_lines(&own));
        }
        let _ = write!(
            o,
            r#"<details class="setup"><summary>Everything it starts with</summary>{}</details>"#,
            self.given_lines(&s.vocabulary.facts(&plan.start))
        );
        o.push_str(&self.step_body(&plan.start_checks, result.map(|r| &r.start), status));
        o.push_str(&self.step_evidence(i, 0));
        o.push_str("</section>");
        for (n, step) in plan.steps.iter().enumerate() {
            let _ = write!(
                o,
                r#"<section class="step" id="step-{}"><h2><span class="n">{}</span> {}</h2>"#,
                n + 1,
                n + 1,
                esc(&action_heading(&step.text))
            );
            o.push_str(&self.gherkin(&step.text));
            if !step.fired.is_empty() {
                let fired: Vec<String> = step.fired.iter().map(|&e| self.exp_link(e)).collect();
                let _ = write!(
                    o,
                    "<p class=\"muted\">Expected behaviour: {}.</p>",
                    fired.join(", ")
                );
            }
            o.push_str(&self.step_body(&step.checks, result.and_then(|r| r.steps.get(n)), status));
            o.push_str(&self.step_evidence(i, n + 1));
            o.push_str("</section>");
        }
        o.push_str(&self.code_coverage(i));
        self.page(Here::Test(i), &plan.title, &o)
    }

    /// Code coverage of the instrumented program while this test ran, apart from its result.
    fn code_coverage(&self, plan: usize) -> String {
        let mut o = String::new();
        for (n, (cov, caps)) in self.d.code_coverage_of(plan).into_iter().enumerate() {
            let id = if n == 0 {
                "code-coverage".to_string()
            } else {
                format!("code-coverage-{}", n + 1)
            };
            let _ = write!(
                o,
                r#"<section class="step code-coverage" id="{id}"><h2>Code coverage</h2><p class="muted">Which of the program's own source ran while this test did. It is observed execution: it doesn't change the result above, and it doesn't show that anything was checked. Counts are running totals over the test; "new" is what a step added since the capture before it, when that can be told, and can include activity the test didn't cause.</p>"#
            );
            let mut about = vec![];
            for (label, v) in [
                ("Source", &cov.name),
                ("Revision", &cov.revision),
                ("Scope", &cov.scope),
            ] {
                if !v.is_empty() {
                    about.push(format!("{label}: <code>{}</code>", esc(v)));
                }
            }
            if !about.is_empty() {
                let _ = write!(o, "<p>{}</p>", about.join(" · "));
            }
            o.push_str("<table><thead><tr><th>Capture</th><th>Lines</th><th>Branches</th><th>Functions</th><th>New since</th></tr></thead><tbody>");
            for c in &caps {
                let at = if c.step == 0 {
                    r##"<a href="#step-0">Start</a>"##.to_string()
                } else {
                    format!(r##"<a href="#step-{0}">Step {0}</a>"##, c.step)
                };
                match c.state {
                    CaptureState::Captured => {
                        let n = |k: expectation_story::Count| format!("{} of {}", k.hit, k.found);
                        let _ = write!(
                            o,
                            "<tr><td>{at}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                            n(c.lines),
                            n(c.branches),
                            n(c.functions),
                            esc(&new_since(c))
                        );
                    }
                    other => {
                        let what = if other == CaptureState::Missing {
                            "No capture at this step"
                        } else {
                            "A capture that can't be used"
                        };
                        let note = if c.note.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", esc(&c.note))
                        };
                        let _ = write!(
                            o,
                            r#"<tr><td>{at}</td><td colspan="4"><span class="badge warn">{what}</span>{note}. That isn't the same as nothing being covered.</td></tr>"#
                        );
                    }
                }
            }
            o.push_str("</tbody></table>");
            if let Some(url) = caps.first().and_then(|c| cov.report_for(&c.plan, &c.run)) {
                let _ = write!(
                    o,
                    r#"<p><a href="{}" rel="noopener noreferrer">The full coverage report</a>, hosted separately.</p>"#,
                    esc(&url)
                );
            }
            o.push_str("</section>");
        }
        o
    }

    /// The contract evidence that counts for a step: what it did, and the contract it was held against.
    fn step_evidence(&self, plan: usize, step: usize) -> String {
        let found = self.d.evidence_at(plan, step);
        if found.is_empty() {
            return String::new();
        }
        let mut o = String::from(r#"<p class="muted">Evidence:</p><ul class="evidence">"#);
        for (c, e) in found {
            let cov = &self.d.contracts[c];
            let ev = &cov.contract.evidence[e];
            let _ = write!(
                o,
                r#"<li><code>{}</code> <span class="muted">({}, {})</span> in <a href="{}">{}</a></li>"#,
                esc(&ev.label),
                ev.source.name(),
                ev.attribution.describe(),
                esc(&self.contract_url(c)),
                esc(&cov.contract.name)
            );
        }
        o.push_str("</ul>");
        o
    }

    /// A link to a step of a test's page: "Get a quote › step 1".
    fn step_link(&self, plan: usize, step: usize) -> String {
        let at = if step == 0 {
            "start".to_string()
        } else {
            format!("step {step}")
        };
        format!(
            r#"<a href="{}#step-{step}">{} › {at}</a>"#,
            esc(&self.test_url(plan)),
            esc(&self.d.plans[plan].title)
        )
    }

    fn evidence_link(&self, cov: &expectation_story::Coverage, e: usize) -> String {
        let ev = &cov.contract.evidence[e];
        let place = match cov.credit[e] {
            Credit::Counts { plan, step } => self.step_link(plan, step),
            _ => "no test".into(),
        };
        let mut how = vec![ev.source.name()];
        if !matches!(ev.attribution, Attribution::Declared | Attribution::Timed) {
            how.push(ev.attribution.describe());
        }
        let fault = if ev.source == Source::Fault {
            r#" <span class="badge warn">injected</span>"#
        } else {
            ""
        };
        format!(
            r#"{place} <span class="muted">({})</span>{fault}"#,
            esc(&how.join(", "))
        )
    }

    /// One contract, held against the evidence: what was seen, what wasn't, and what nobody can say.
    fn contract_page(&self, i: usize) -> String {
        let cov = &self.d.contracts[i];
        let c = &cov.contract;
        let slug = &self.d.contract_slugs()[i];
        let mut about = vec![esc(&c.kind_or_default())];
        if !c.revision.is_empty() {
            about.push(format!("revision <code>{}</code>", esc(&c.revision)));
        }
        about.push(format!("from <code>{}</code>", esc(&c.file)));
        let (seen, unseen, unknown) = (
            cov.count(State::Observed),
            cov.count(State::NotObserved),
            cov.count(State::Unknown),
        );
        let mut o = format!(
            "<p class=\"kicker\"><a href=\"tests.html\">Test report</a></p><h1>{}</h1><p class=\"muted\">{}</p>\
             <p class=\"lede\">What the contract describes, held against the evidence the tests left. <strong>Observed</strong>: \
             a test that ran saw it. <strong>Not observed</strong>: every run's capture was complete and no test saw it, so it \
             may deserve a story; it is a candidate for review, not a failure. <strong>Unknown</strong>: nobody can tell, and \
             the note says why. Evidence only counts for the run its results are from, and none of this changes any test's \
             result. <a href=\"../contracts/{}.json\">{}.json</a> has it for machines.</p>\
             <p class=\"tally\"><span class=\"badge ok\">{seen} observed</span> <span class=\"badge warn\">{unseen} not observed</span> \
             <span class=\"badge idle\">{unknown} unknown</span></p>",
            esc(&c.name),
            about.join(" · "),
            esc(slug),
            esc(slug)
        );
        if !cov.runs.is_empty() {
            let runs: Vec<String> = cov
                .runs
                .iter()
                .map(|(id, how)| {
                    let how = match how {
                        Some(Completeness::Yes) => "complete capture",
                        Some(Completeness::Partial) => "partial capture",
                        Some(Completeness::No) => "no capture",
                        None => "nothing says how complete",
                    };
                    format!("<code>{}</code> ({how})", esc(id))
                })
                .collect();
            let _ = write!(o, "<p>Runs: {}.</p>", runs.join(", "));
        }
        for group in cov.groups() {
            if c.excluded.iter().any(|(g, _)| g == group) {
                continue;
            }
            let _ = write!(
                o,
                "<h2>{}</h2><table class=\"tests\"><thead><tr><th>Outcome</th><th>State</th><th>Evidence</th><th>Note</th></tr></thead><tbody>",
                esc(group)
            );
            for (n, (item, j)) in c.items.iter().zip(&cov.judged).enumerate() {
                if item.group != group || cov.excluded(n) {
                    continue;
                }
                let (class, label) = match j.state {
                    State::Observed => ("ok", "observed"),
                    State::NotObserved => ("warn", "not observed"),
                    State::Unknown => ("idle", "unknown"),
                };
                let location = if item.location.is_empty() {
                    String::new()
                } else {
                    format!("<br><code class=\"muted\">{}</code>", esc(&item.location))
                };
                let mut evidence: Vec<String> =
                    j.by.iter()
                        .take(5)
                        .map(|&e| self.evidence_link(cov, e))
                        .collect();
                if j.by.len() > 5 {
                    evidence.push(format!("{} more", j.by.len() - 5));
                }
                let _ = write!(
                    o,
                    "<tr><td>{}{location}</td><td><span class=\"badge {class}\">{label}</span></td><td>{}</td><td>{}</td></tr>",
                    esc(&item.label),
                    if evidence.is_empty() {
                        "—".into()
                    } else {
                        evidence.join("<br>")
                    },
                    esc(&j.why)
                );
            }
            o.push_str("</tbody></table>");
        }
        let notes =
            |o: &mut String, title: &str, intro: &str, notes: &[expectation_story::Note]| {
                if notes.is_empty() {
                    return;
                }
                let _ = write!(o, "<h2>{title}</h2><p>{intro}</p><ul>");
                for n in notes {
                    let mut line = esc(&n.label);
                    if !n.group.is_empty() {
                        line = format!("{} — {line}", esc(&n.group));
                    }
                    if !n.reason.is_empty() {
                        line = format!("{line}: {}", esc(&n.reason));
                    }
                    let seen = match c.evidence.iter().position(|e| e.id == n.evidence) {
                        Some(idx) => match cov.credit[idx].why_not() {
                            None => self.evidence_link(cov, idx),
                            Some(why) => format!("evidence {why}"),
                        },
                        None => "no evidence listed".into(),
                    };
                    let _ = write!(o, "<li>{line} <span class=\"muted\">({seen})</span></li>");
                }
                o.push_str("</ul>");
            };
        notes(
            &mut o,
            "Seen, but not in the contract",
            "Outcomes the tests saw that the contract doesn't describe.",
            &c.undocumented,
        );
        notes(
            &mut o,
            "Matched nothing in the contract",
            "What the evidence holds that the extension couldn't place in the contract.",
            &c.unmatched,
        );
        let mut uncounted: Vec<(&'static str, usize)> = vec![];
        for credit in &cov.credit {
            if let Some(why) = credit.why_not() {
                match uncounted.iter_mut().find(|(w, _)| *w == why) {
                    Some((_, n)) => *n += 1,
                    None => uncounted.push((why, 1)),
                }
            }
        }
        if !uncounted.is_empty() {
            o.push_str("<h2>Evidence that doesn't count</h2><ul>");
            for (why, n) in uncounted {
                let _ = write!(o, "<li>{n} {}</li>", esc(why));
            }
            o.push_str("</ul>");
        }
        if !c.excluded.is_empty() {
            o.push_str("<h2>Left out of the count</h2><ul>");
            for (g, why) in &c.excluded {
                let _ = write!(o, "<li>{}: {}</li>", esc(g), esc(why));
            }
            o.push_str("</ul>");
        }
        if !c.problems.is_empty() {
            o.push_str("<h2>Lines of the coverage file left out</h2><ul>");
            for p in &c.problems {
                let _ = write!(o, "<li>{}</li>", esc(p));
            }
            o.push_str("</ul>");
        }
        self.page(Here::Contract(i), &c.name, &o)
    }

    fn step_body(
        &self,
        checks: &[Check],
        result: Option<&StepResult>,
        plan_status: Status,
    ) -> String {
        let status = result.map_or(plan_status, |r| r.status);
        let stale = result.is_some_and(|r| r.stale);
        let shot = result.and_then(|r| r.screenshot.as_deref());
        let all: &[Exchange] = result.map_or(&[], |r| &r.exchanges);
        let mut o = if shot.is_some() || all.is_empty() {
            self.figure(shot, status, stale, true, "")
        } else {
            String::new()
        };
        o.push_str(&self.exchanges(&crate::actions(all), stale, status == Status::Failed));
        for (role, summary) in [
            (Role::Setup, "Requests that set it up"),
            (Role::Check, "Requests that checked it"),
        ] {
            let xs: Vec<&Exchange> = all.iter().filter(|x| x.role == role).collect();
            if !xs.is_empty() {
                let _ = write!(
                    o,
                    r#"<details class="requests"><summary>{summary} ({})</summary>{}</details>"#,
                    xs.len(),
                    self.exchanges(&xs, stale, false)
                );
            }
        }
        if let Some(e) = result
            .and_then(|r| r.error.as_ref())
            .filter(|_| status == Status::Failed)
        {
            let _ = write!(o, r#"<p class="note bad">{}</p>"#, esc(e));
        }
        o.push_str("<ul class=\"checks\">");
        let mut arranged = 0;
        for (k, c) in checks.iter().enumerate() {
            let cr = result.and_then(|r| r.checks.get(k));
            if c.because == Because::Arranged && cr.is_some_and(|r| r.passed) {
                arranged += 1;
                continue;
            }
            o.push_str(&self.check_item(c, cr));
        }
        if arranged > 0 {
            let _ = write!(
                o,
                r#"<li class="ok">Every arranged state read back as arranged ({arranged})</li>"#
            );
        }
        o.push_str("</ul>");
        o
    }

    fn check_item(&self, c: &Check, r: Option<&CheckResult>) -> String {
        let var = self.suite().vocabulary.var(c.var);
        let class = match r {
            Some(r) if r.passed => "ok",
            Some(_) => "bad",
            None => "idle",
        };
        let why = match &c.because {
            Because::Arranged => "arranged".to_string(),
            Because::Expectation(e) => self.exp_link(*e),
            Because::Story(_) => "the story".to_string(),
            Because::Setup(x) => format!("the setup of {}", self.section_link(*x)),
        };
        let seen = match r {
            Some(r) if !r.passed => match (&r.observed, &r.error) {
                (_, Some(e)) => format!(" — couldn't observe it: {}", esc(e)),
                (Some(v), _) => format!(" — observed <strong>{}</strong>", esc(&v.to_string())),
                (None, _) => String::new(),
            },
            _ => String::new(),
        };
        format!(
            r#"<li class="{class}">{} <span class="muted">· {why}</span>{seen}</li>"#,
            esc(&var.describe(&c.expect))
        )
    }

    fn map_page(&self) -> String {
        let s = self.suite();
        let mut o = String::from(
            "<h1>Map</h1><p class=\"lede\">Every expectation, placed after the ones that get the system into a state where it applies, starting from each section's setup. Dashed arrows are exceptions, red ones are conflicts nobody has settled, and dashed outlines are invariants. Colours show each expectation's verdict.</p>",
        );
        o.push_str(r#"<p class="legend"><span class="badge ok">verified</span> <span class="badge bad">failed</span> <span class="badge warn">not supported yet</span> <span class="badge pending">pending</span> <span class="badge idle">untested</span></p>"#);
        if self.split_map() {
            o.push_str("<p>The map has a page for each section:</p><ul>");
            for section in &s.sections {
                let own = self.exps_of(section.id);
                if own.is_empty() {
                    continue;
                }
                let _ = write!(
                    o,
                    r#"<li><a href="{}">{}</a> <span class="muted">({} expectations)</span></li>"#,
                    esc(&self.map_url(section.id)),
                    esc(&self.chain_name(section.id)),
                    own.len()
                );
            }
            o.push_str("</ul>");
        } else {
            for section in &s.sections {
                let own = self.exps_of(section.id);
                if own.is_empty() {
                    continue;
                }
                let map = crate::map::svg(self.d, self.f, &own, &|e| self.exp_url(e));
                let _ = write!(
                    o,
                    r#"<h2>{}</h2><div class="map">{map}</div>"#,
                    esc(&self.chain_name(section.id))
                );
            }
        }
        self.page(Here::Map, "Map", &o)
    }

    /// One section's map, when the map is split.
    fn section_map_page(&self, id: SectionId, own: &[ExpId]) -> String {
        let map = crate::map::svg(self.d, self.f, own, &|e| self.exp_url(e));
        let o = format!(
            r#"<p class="kicker"><a href="map.html">Map</a></p><h1>{}</h1><p class="legend"><span class="badge ok">verified</span> <span class="badge bad">failed</span> <span class="badge warn">not supported yet</span> <span class="badge pending">pending</span> <span class="badge idle">untested</span></p><div class="map">{map}</div>"#,
            esc(&self.chain_name(id))
        );
        self.page(
            Here::MapIn(id),
            &format!("Map: {}", self.chain_name(id)),
            &o,
        )
    }

    fn states_page(&self) -> String {
        if !self.split_map() {
            return self.state_map_page(None);
        }
        let mut o = String::from(
            r#"<h1>State map</h1><p class="lede">Every state the app can get into from each section's setup, and every way from one to another. The suite is large, so each section's setup has a map of its own: what can happen from there, whichever section that leads into.</p><ul>"#,
        );
        for id in self.state_roots() {
            let _ = write!(
                o,
                r#"<li><a href="{}">{}</a></li>"#,
                esc(&self.states_url(id)),
                esc(&self.chain_name(id))
            );
        }
        o.push_str("</ul>");
        self.page(Here::States, "State map", &o)
    }

    /// The states from one section's setup, when the state map is split.
    fn section_states_page(&self, id: SectionId) -> String {
        self.state_map_page(Some(id))
    }

    /// The state map: the whole of it, or the part that starts from one section's setup.
    fn state_map_page(&self, from: Option<SectionId>) -> String {
        let s = self.suite();
        let whole = self.state_map.get_or_init(|| {
            let by = expectation_graph::states::default_by(s);
            expectation_graph::states::explore(
                s,
                &self.d.analysis.precedence,
                &by,
                Default::default(),
            )
        });
        let part;
        let map = match from {
            Some(id) => {
                part = whole.from_section(id);
                &part
            }
            None => whole,
        };
        // Only the states something on this map changes tell its states apart.
        let names: Vec<String> = map
            .by
            .iter()
            .filter(|&&v| from.is_none() || map.states.iter().any(|st| st.cond.get(v).is_some()))
            .map(|&v| s.vocabulary.var(v).subject.clone())
            .collect();
        let mut o = match from {
            Some(id) => format!(
                r#"<p class="kicker"><a href="states.html">State map</a></p><h1>{}</h1>"#,
                esc(&self.chain_name(id))
            ),
            None => String::from("<h1>State map</h1>"),
        };
        let _ = write!(
            o,
            r#"<p class="lede">Every state the app can get into from {}, told apart by {}, and every way from one to another. A screenshot is from a test step that was in the state.</p><p class="legend"><span class="badge ok">start</span> Arrows are coloured by the verdict of the expectations behind them: <span class="badge ok">verified</span> <span class="badge bad">failed</span> <span class="badge idle">not verified</span>. States more than a move from the start are folded away at first: pick a state to see what can happen there and open the states it leads to (a <strong>+N</strong> on a card counts the ones still folded behind it). Drag to pan and scroll to zoom. <a href="map.html">The map of expectations</a> shows the same behaviour by rule instead of by state.</p>"#,
            if from.is_some() {
                "this section's setup"
            } else {
                "each section's setup"
            },
            esc(&expectation_model::text::join_and(&names))
        );
        if map.truncated {
            o.push_str(r#"<p class="note warn">The search stopped at its limits, so some states may be missing.</p>"#);
        }
        o.push_str(&crate::states::html(
            self.d,
            self.f,
            map,
            &|e| self.exp_link(e),
            &|i| self.test_link(i),
        ));
        match from {
            Some(id) => self.page(
                Here::StatesIn(id),
                &format!("State map: {}", self.chain_name(id)),
                &o,
            ),
            None => self.page(Here::States, "State map", &o),
        }
    }

    fn vocabulary_page(&self) -> String {
        let s = self.suite();
        let v = &s.vocabulary;
        let mut o = String::from(
            "<p class=\"kicker\"><a href=\"tests.html\">Test report</a></p><h1>Test vocabulary</h1><p class=\"lede\">The \
             terms the tests are written in: the states the system can be in, the things that can happen, and the \
             shorthand for a few of them together. The docs word each one with its <code>Say:</code>, <code>Set:</code> \
             and <code>Shows:</code>.</p>",
        );
        for group in manual::glossary_groups(s) {
            let mine = |span: &expectation_model::Span| manual::declared_in(s, span) == group;
            let vars: Vec<_> = v.variables.iter().filter(|x| mine(&x.span)).collect();
            let events: Vec<_> = v.events.iter().filter(|x| mine(&x.span)).collect();
            let phrases: Vec<_> = v.phrases.iter().filter(|x| mine(&x.span)).collect();
            if vars.is_empty() && events.is_empty() && phrases.is_empty() {
                continue;
            }
            if let Some(g) = group {
                let _ = write!(o, "<h2>{}</h2>", self.section_link(g));
            }
            if !vars.is_empty() {
                o.push_str("<h3>States</h3><table><thead><tr><th>State</th><th>Can be</th><th>To change it</th></tr></thead><tbody>");
                for var in vars {
                    let set = voice::how_to_set(var)
                        .map(|t| voice::sentence(&t))
                        .unwrap_or_default();
                    let _ = write!(
                        o,
                        "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                        esc(&var.subject),
                        esc(&values(var)),
                        esc(&set)
                    );
                }
                o.push_str("</tbody></table>");
            }
            if !events.is_empty() {
                o.push_str("<h3>Actions</h3><table><thead><tr><th>Action</th><th>What to do</th></tr></thead><tbody>");
                for ev in events {
                    let what = match voice::event(ev) {
                        voice::Action::Do(d) => voice::sentence(&d),
                        voice::Action::Happens(_) => "Nothing: it happens by itself.".into(),
                    };
                    let _ = write!(
                        o,
                        "<tr><td>{}</td><td>{}</td></tr>",
                        esc(&ev.text),
                        esc(&what)
                    );
                }
                o.push_str("</tbody></table>");
            }
            if !phrases.is_empty() {
                o.push_str("<h3>Shorthand</h3><table><thead><tr><th>Phrase</th><th>Means</th></tr></thead><tbody>");
                for p in phrases {
                    let means = match &p.body {
                        PhraseBody::Setup(facts) => {
                            let f: Vec<String> = facts
                                .iter()
                                .map(|f| v.var(f.var).describe(&f.constraint))
                                .collect();
                            expectation_model::text::join_and(&f)
                        }
                        PhraseBody::Actions(actions) => {
                            let a: Vec<String> =
                                actions.iter().map(|t| s.describe_trigger(t)).collect();
                            a.join(", then ")
                        }
                    };
                    let say = p.say.as_deref().map(voice::sentence).unwrap_or_default();
                    let _ = write!(
                        o,
                        "<tr><td>{}</td><td>{} <span class=\"muted\">({})</span></td></tr>",
                        esc(&p.name),
                        esc(&say),
                        esc(&means)
                    );
                }
                o.push_str("</tbody></table>");
            }
        }
        self.page(Here::Vocabulary, "Test vocabulary", &o)
    }
}

impl Site<'_> {
    /// The front page of a manual with an outline: what the product is, then the parts.
    /// What the versions of this manual are, on the first page: a suite with several platforms
    /// and a description of at least one.
    fn platform_note(&self) -> String {
        let s = self.suite();
        if s.platforms.len() < 2 || s.platform_about.is_empty() {
            return String::new();
        }
        let mut o = String::from(
            r#"<aside class="setup" id="versions"><h2>Versions of this manual</h2><p>The menu at the top picks the version you read. Each says how to do things on one platform.</p><ul>"#,
        );
        for p in &s.platforms {
            let about = s.platform_about.iter().find(|(n, _)| n == p);
            let _ = write!(
                o,
                "<li><strong>{}</strong>{}</li>",
                esc(p),
                about.map_or(String::new(), |(_, t)| format!(": {}", esc(t)))
            );
        }
        o.push_str("</ul></aside>");
        o
    }

    fn home_page(&self) -> String {
        let s = self.suite();
        let outline = self.outline();
        let root = s.section(SectionId(0));
        let mut o = format!("<h1>{}</h1>", esc(&root.name));
        for p in &paragraphs(&root.description) {
            let _ = write!(o, "<p class=\"lede\">{}</p>", self.prose(p));
        }
        o.push_str(&self.platform_note());
        for part in &outline.parts {
            let _ = write!(o, "<h2>{}</h2><div class=\"cards\">", esc(&part.name));
            for item in &part.items {
                let (url, name, about) = match *item {
                    crate::outline::Item::Section(id) => {
                        let sec = s.section(id);
                        let about = paragraphs(&sec.description)
                            .into_iter()
                            .next()
                            .unwrap_or_default();
                        (
                            self.section_url(id),
                            sec.name.clone(),
                            manual::plain(&about),
                        )
                    }
                    crate::outline::Item::Page(i) => (
                        self.page_url(i),
                        outline.pages[i].title.clone(),
                        manual::plain(&outline.pages[i].about()),
                    ),
                };
                let _ = write!(
                    o,
                    r#"<a class="card" href="{}"><strong>{}</strong><span>{}</span></a>"#,
                    esc(&url),
                    esc(&name),
                    esc(&about)
                );
            }
            o.push_str("</div>");
        }
        self.page(Here::Section(SectionId(0)), &root.name, &o)
    }

    /// A hand-written page: its Markdown laid out. Headings, paragraphs, lists, tables and
    /// code blocks; `code`, **bold** and `[[links]]` in the text.
    fn authored_page(&self, i: usize) -> String {
        let page = &self.outline().pages[i];
        let mut o = format!("<h1>{}</h1>", esc(&page.title));
        let lines: Vec<&str> = page.source.lines().collect();
        let mut n = 0;
        let mut para: Vec<&str> = vec![];
        let flush = |o: &mut String, para: &mut Vec<&str>| {
            if !para.is_empty() {
                let _ = write!(o, "<p>{}</p>", self.rich(&para.join(" ")));
                para.clear();
            }
        };
        let is_ol = |l: &str| {
            let d = l.chars().take_while(char::is_ascii_digit).count();
            d > 0 && l[d..].starts_with(". ")
        };
        while n < lines.len() {
            let line = lines[n];
            if line.starts_with("```") {
                flush(&mut o, &mut para);
                let mut code = String::new();
                n += 1;
                while n < lines.len() && !lines[n].starts_with("```") {
                    code.push_str(lines[n]);
                    code.push('\n');
                    n += 1;
                }
                let _ = write!(o, "<pre><code>{}</code></pre>", esc(&code));
            } else if let Some(h) = line.strip_prefix("### ") {
                flush(&mut o, &mut para);
                let _ = write!(o, "<h3>{}</h3>", self.rich(h));
            } else if let Some(h) = line.strip_prefix("## ") {
                flush(&mut o, &mut para);
                let _ = write!(o, "<h2>{}</h2>", self.rich(h));
            } else if line.starts_with("# ") {
                // The title, already shown.
            } else if line.starts_with('|') {
                flush(&mut o, &mut para);
                let mut rows: Vec<Vec<&str>> = vec![];
                while n < lines.len() && lines[n].starts_with('|') {
                    let cells: Vec<&str> = lines[n]
                        .trim()
                        .trim_matches('|')
                        .split('|')
                        .map(str::trim)
                        .collect();
                    if !cells
                        .iter()
                        .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
                    {
                        rows.push(cells);
                    }
                    n += 1;
                }
                n -= 1;
                o.push_str("<table>");
                for (r, row) in rows.iter().enumerate() {
                    let tag = if r == 0 { "th" } else { "td" };
                    o.push_str("<tr>");
                    for c in row {
                        let _ = write!(o, "<{tag}>{}</{tag}>", self.rich(c));
                    }
                    o.push_str("</tr>");
                }
                o.push_str("</table>");
            } else if line.starts_with("- ") || is_ol(line) {
                flush(&mut o, &mut para);
                let ordered = is_ol(line);
                o.push_str(if ordered { "<ol>" } else { "<ul>" });
                while n < lines.len()
                    && (lines[n].starts_with("- ") || is_ol(lines[n]) || lines[n].starts_with("  "))
                {
                    let l = lines[n];
                    if l.starts_with("  ") {
                        // A continuation of the item above.
                        o.truncate(o.len() - "</li>".len());
                        let _ = write!(o, " {}</li>", self.rich(l.trim()));
                    } else {
                        let text = if ordered {
                            &l[l.find(". ").unwrap() + 2..]
                        } else {
                            &l[2..]
                        };
                        let _ = write!(o, "<li>{}</li>", self.rich(text));
                    }
                    n += 1;
                }
                n -= 1;
                o.push_str(if ordered { "</ol>" } else { "</ul>" });
            } else if line.trim().is_empty() {
                flush(&mut o, &mut para);
            } else {
                para.push(line.trim());
            }
            n += 1;
        }
        flush(&mut o, &mut para);
        self.page(Here::Page(i), &page.title, &o)
    }

    /// Text with **bold**, `code` and `[[links]]`.
    fn rich(&self, text: &str) -> String {
        text.split("**")
            .enumerate()
            .map(|(k, seg)| {
                if k % 2 == 1 {
                    format!("<strong>{}</strong>", self.prose(seg))
                } else {
                    self.prose(seg)
                }
            })
            .collect()
    }

    /// The terms the manual uses, defined.
    fn glossary_page(&self) -> String {
        let s = self.suite();
        let mut o = String::from(
            "<h1>Glossary</h1><p class=\"lede\">What the words in this manual mean.</p><dl class=\"glossary\">",
        );
        for i in manual::terms(s) {
            let t = &s.glossary[i];
            let _ = write!(o, r#"<dt id="{}">{}</dt><dd>"#, esc(&t.slug), esc(&t.name));
            for p in paragraphs(&t.description) {
                let _ = write!(o, "<p>{}</p>", self.prose(&p));
            }
            if let Some(r) = &t.reference {
                let _ = write!(
                    o,
                    r#"<p class="reference">Reference: <a href="{}" rel="noopener noreferrer">{}</a></p>"#,
                    esc(&r.url),
                    esc(r.text())
                );
            }
            o.push_str("</dd>");
        }
        o.push_str("</dl>");
        self.page(Here::Glossary, "Glossary", &o)
    }

    /// The theme itself: both palettes, and the site's components in each.
    /// How to restyle the site: the tokens, and how a stylesheet meets Day and Night.
    fn custom_theme_help(&self) -> String {
        let roles: Vec<String> = expectation_theme::NIGHT
            .roles()
            .iter()
            .map(|(name, _)| format!("<code>--{name}</code>"))
            .collect();
        format!(
            r#"<h2>Your own theme</h2>
<p>Give <code>expectation docs</code> or <code>expectation-run</code> a CSS file with <code>--stylesheet</code>, or put one called <code>theme.css</code> in the suite's directory. It is copied to <code>site/assets/custom.css</code> and loaded by every page, in every platform's manual, after the built-in styles. Results, screenshots and links are not touched, so a site can be restyled from saved results without running the tests again.</p>
<p>Colour tokens: {}. Shape and type tokens: <code>--font-mono</code>, <code>--font-sans</code>, <code>--radius-window</code>, <code>--radius-panel</code>, <code>--radius-screen</code>, <code>--radius-control</code>, <code>--gap</code>, <code>--bezel-pad</code>. Each colour is a role: what it is for is the same in Day and Night.</p>
<p>The built-in dark rule is more specific than a plain <code>:root</code>, so to change a token in both modes set it for each:</p>
<pre class="gherkin">:root, :root[data-theme="day"] {{ --canvas: #fffdf7; }}
@media (prefers-color-scheme: dark) {{
  :root:not([data-theme="day"]) {{ --canvas: #14110b; }}
}}
:root[data-theme="night"] {{ --canvas: #14110b; }}</pre>
<p>Leave the dark rules out and a reader who prefers dark keeps the built-in Night value of that token. Beyond tokens, any component's CSS can be overridden by selector; the HTML is the same.</p>
<p>The file is copied as it is, so a relative <code>url(...)</code> in it is looked up beside <code>site/assets/custom.css</code>, not beside the file you gave. Keep the site self-contained and usable offline: inline images and fonts as <code>data:</code> URLs, or ship the files into <code>site/assets/</code> yourself. An <code>@import</code> or font from another host needs the network.</p>
<h3>Accessibility</h3>
<p>Keep text at 4.5:1 or better against the surface it sits on (3:1 for large text and for borders and lamps that carry meaning), in each mode you define. The built-in theme meets it. Never rely on colour alone to tell results apart: each verdict is also named in words (<em>verified</em>, <em>failed</em>, <em>not supported yet</em>), and a custom theme should leave that text visible. Theming changes how pages look, not what they say or what passed.</p>"#,
            roles.join(", ")
        )
    }

    fn theme_page(&self) -> String {
        use expectation_theme::{DAY, NIGHT, geometry};
        let mut o = String::from(
            "<h1>Theme</h1><p class=\"lede\">The colours and type these docs are drawn in, from \
             <code>expectation_theme</code>. Night is an instrument panel: near-black screens in olive bezels, phosphor-green \
             for what passed, amber cautions and red failures. Day is the same panel in sunlight, and these docs use it in a \
             light browser. Colours are roles, so what each one is for is the same in both.</p>",
        );
        let custom = self.d.look.stylesheet.is_some();
        if custom {
            o.push_str(
                "<p class=\"notice\"><strong>A custom stylesheet is applied</strong> to this site \
                 (<a href=\"assets/custom.css\">assets/custom.css</a>). The pages around this one show it; the previews and \
                 palettes below are Expectation's built-in Day and Night, which are what your stylesheet starts from, \
                 not your theme.</p>",
            );
        }
        let built = if custom { "Built-in " } else { "" };
        o.push_str("<h2>Components</h2><div class=\"previews\">");
        for (class, name) in [("theme-night", "Night"), ("theme-day", "Day")] {
            let _ = write!(
                o,
                r#"<div class="preview {class}">
<div class="panel"><div class="title">{built}{name} · Buttons</div><div class="screen"><div class="row"><span class="btn">CHECK</span><span class="btn active">RUN</span><span class="btn caution">RETRY 2</span><span class="btn danger">DISCARD</span></div></div></div>
<div class="panel"><div class="title">Lamps</div><div class="screen"><div class="row"><span class="lamp ok">PASS</span><span class="lamp ok">DOCS</span><span class="lamp caution">SLOW</span><span class="lamp warn">FAIL</span><span class="lamp off">SKIP</span></div></div></div>
<div class="panel"><div class="title">Messages</div><div class="screen"><div class="ink-muted">12:04:31 Suite loaded: 42 expectations</div><div class="ink-ok">All stories passed</div><div class="ink-caution">2 tests not supported yet</div><div class="ink-warning">1 test failed</div><div class="ink-info">Results saved to docs/results</div><div class="ink-highlight">Next: generated tests</div></div></div>
<div class="panel"><div class="title">In the docs</div><div class="screen"><div class="row"><span class="badge ok">verified</span><span class="badge warn">not supported yet</span><span class="badge bad">failed</span><span class="badge idle">not run</span></div><pre class="gherkin"><span class="kw">Given</span> the tool is PEN
<span class="kw">When</span> the user clicks the canvas
<span class="kw">Then</span> the drawing goes up by 1</pre></div></div>
</div>"#
            );
        }
        o.push_str("</div>");
        for p in [NIGHT, DAY] {
            let _ = write!(
                o,
                "<h2>{built}{} palette</h2><div class=\"swatches\">",
                if p.name == "night" { "Night" } else { "Day" }
            );
            for (name, c) in p.roles() {
                let _ = write!(
                    o,
                    r#"<div class="swatch"><div class="chip" style="background:{0}"></div><div class="meta"><strong>{name}</strong><span>{0} · {1:.1}:1 on screen</span></div></div>"#,
                    c.css(),
                    c.contrast(p.screen)
                );
            }
            o.push_str("</div>");
        }
        let _ = write!(
            o,
            "<h2>Type and shape</h2><table><tbody>\
             <tr><td>Labels, headings, code</td><td><code>{}</code></td></tr>\
             <tr><td>Prose in the docs</td><td style=\"font-family: var(--font-sans)\">{}</td></tr>\
             <tr><td>Corners</td><td>window {} · panel {} · screen {} · control {} (each inset steps the radius down by the inset)</td></tr>\
             <tr><td>Spacing</td><td>gap {} · bezel padding {}</td></tr></tbody></table>\
             <p class=\"muted\">Every ink reads at 4.5:1 or better on every surface it sits on, in both variants. The theme's tests check it.</p>",
            esc(expectation_theme::typography::MONO),
            esc(expectation_theme::typography::SANS),
            geometry::WINDOW_RADIUS,
            geometry::PANEL_RADIUS,
            geometry::SCREEN_RADIUS,
            geometry::CONTROL_RADIUS,
            geometry::GAP,
            geometry::BEZEL_PAD,
        );
        o.push_str(&self.custom_theme_help());
        self.page(Here::Theme, "Theme", &o)
    }
}

/// `text` as a JavaScript string literal.
fn js_string(text: &str) -> String {
    let mut o = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '<' => o.push_str("\\u003c"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A 16:9 stand-in for a screenshot that doesn't exist: a dark screen in a bezel, in the
/// theme's colours, following the reader's light or dark preference.
fn placeholder(title: &str, subtitle: &str) -> String {
    let (d, n) = (expectation_theme::DAY, expectation_theme::NIGHT);
    let vars = |p: &expectation_theme::Palette| {
        format!(
            "--bezel:{};--edge:{};--screen:{};--stripe:{};--icon:{};--text:{};--muted:{};",
            p.bezel.css(),
            p.bezel_edge.css(),
            p.screen.css(),
            p.canvas.css(),
            p.caution.css(),
            p.text.css(),
            p.muted.css()
        )
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720">
<style>
svg {{ {day} }}
@media (prefers-color-scheme: dark) {{ svg {{ {night} }} }}
.bezel {{ fill: var(--bezel); }} .screen {{ fill: url(#stripes); }} .edge {{ fill: none; stroke: var(--edge); stroke-width: 2; }}
.s1 {{ fill: var(--screen); }} .s2 {{ fill: var(--stripe); }} .icon {{ fill: none; stroke: var(--icon); stroke-width: 10; stroke-linecap: round; stroke-linejoin: round; }}
.title {{ fill: var(--text); font: 700 40px {mono}; }} .sub {{ fill: var(--muted); font: 24px {mono}; }}
</style>
<defs><pattern id="stripes" width="28" height="28" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect class="s1" width="28" height="28"/><rect class="s2" width="6" height="28"/></pattern></defs>
<rect class="bezel" width="1280" height="720"/>
<rect class="screen" x="12" y="12" width="1256" height="696" rx="10"/>
<rect class="edge" x="12" y="12" width="1256" height="696" rx="10"/>
<g class="icon" transform="translate(640 300)">
<path d="M-62 -34h28l12-18h44l12 18h28a12 12 0 0 1 12 12v66a12 12 0 0 1-12 12h-112a12 12 0 0 1-12-12v-66a12 12 0 0 1 12-12z"/>
<circle cx="0" cy="10" r="26"/>
<path d="M-80 -70L80 74"/>
</g>
<text class="title" x="640" y="440" text-anchor="middle">{title}</text>
<text class="sub" x="640" y="482" text-anchor="middle">{subtitle}</text>
</svg>
"##,
        day = vars(&d),
        night = vars(&n),
        mono = expectation_theme::typography::MONO.replace('"', "'"),
    )
}

/// The site's components on the theme's tokens (assets/theme.css). An instrument panel's look: mono
/// headings and labels, badges like annunciator lamps, Gherkin on a screen, screenshots
/// framed in a bezel with concentric corners.
const STYLE: &str = r#"* { box-sizing: border-box; }
body { margin: 0; background: var(--canvas); color: var(--text); font: 16px/1.6 var(--font-sans); }
a { color: var(--info); text-decoration: none; }
a:hover { text-decoration: underline; }
code, pre { font-family: var(--font-mono); font-size: 14px; }
h1, h2, h3, header.top, nav.side, .badge, .crumbs, figcaption, dl.meta dt, nav.pager small, th, .label { font-family: var(--font-mono); }

header.top { position: sticky; top: 0; z-index: 3; display: flex; flex-wrap: wrap; gap: 6px 18px; align-items: baseline; padding: 11px 22px; background: var(--title); border-bottom: 1px solid var(--bezel-edge); }
header.top .brand { font-weight: 700; color: var(--text); font-size: 16px; letter-spacing: .02em; }
header.top .platform { margin-left: auto; color: var(--muted); font-size: 13px; }
header.top .platform select { margin-left: 6px; font: inherit; color: var(--text); background: var(--panel, transparent); border: 1px solid var(--bezel-edge); border-radius: 4px; padding: 2px 6px; }
header.top .summary { color: var(--muted); font-size: 13px; }

.layout { display: grid; grid-template-columns: 300px minmax(0, 1fr); }
nav.side { position: sticky; top: 47px; align-self: start; height: calc(100vh - 47px); overflow: auto; padding: 18px 14px 40px; background: var(--title); border-right: 1px solid var(--bezel-edge); font-size: 13px; }
.tree, .tree ul { list-style: none; margin: 0; padding: 0; }
.tree ul { padding-left: 14px; border-left: 1px solid var(--bezel-edge); margin-left: 6px; }
.tree li { margin: 1px 0; }
.tree a { display: block; padding: 3px 8px; border-radius: var(--radius-control); color: var(--text); border: 1px solid transparent; }
.tree a:hover { background: var(--control-hover); text-decoration: none; }
.tree a.current { background: var(--ok-fill); color: var(--ok); border-color: var(--ok-dim); font-weight: 700; }
.tree li.root > a { font-weight: 700; }
.tree details > summary { list-style: none; cursor: pointer; display: flex; align-items: center; }
.tree details > summary::-webkit-details-marker { display: none; }
.tree details > summary::before { content: ""; flex: none; width: 0; height: 0; margin: 0 5px 0 3px; border: 4px solid transparent; border-left: 6px solid var(--muted); border-right: 0; transition: transform .15s; }
.tree details[open] > summary::before { transform: rotate(90deg); }
.tree details > summary > a { flex: 1; font-weight: 700; }
.tree li.label { color: var(--muted); font-size: 11px; text-transform: uppercase; letter-spacing: .08em; padding: 10px 8px 2px; }
.tree.extra { margin-top: 18px; padding-top: 12px; border-top: 1px solid var(--bezel-edge); }

main { min-width: 0; max-width: 940px; padding: 26px 44px 60px; }
h1 { font-size: 28px; line-height: 1.25; margin: 6px 0 14px; display: flex; flex-wrap: wrap; align-items: center; gap: 10px; letter-spacing: -.01em; }
h2 { font-size: 19px; margin: 36px 0 12px; display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
h3 { font-size: 15px; margin: 0 0 6px; }
.lede { font-size: 17px; }
.muted { color: var(--muted); }
/* A link to a page a preview (a partial manual) doesn't have: plain text, set apart. */
.unbuilt { color: var(--muted); cursor: default; }
.crumbs { margin: 0; font-size: 12px; color: var(--muted); text-transform: uppercase; letter-spacing: .06em; }
.crumbs span { margin: 0 4px; }
blockquote { margin: 0 0 16px; padding: 10px 16px; border-left: 3px solid var(--ok-dim); background: var(--bezel); border-radius: 0 var(--radius-screen) var(--radius-screen) 0; font-style: italic; }

/* Badges are annunciator lamps. */
.badge { display: inline-block; font-size: 11px; font-weight: 700; line-height: 1; padding: 5px 7px; border-radius: var(--radius-control); white-space: nowrap; vertical-align: middle; text-transform: uppercase; letter-spacing: .06em; border: 1px solid; }
.badge.ok { color: var(--ok); background: var(--ok-fill); border-color: var(--ok-dim); }
.badge.bad { color: var(--on-warning); background: var(--warning-fill); border-color: var(--warning); }
.badge.warn { color: var(--caution); background: var(--caution-fill); border-color: var(--caution); }
.badge.pending { color: var(--info); background: transparent; border-color: var(--info); border-style: dashed; }
.badge.idle { color: var(--muted); background: var(--off-fill); border-color: var(--off-edge); }
.tally { display: flex; flex-wrap: wrap; gap: 6px; }

.setup { background: var(--screen); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); padding: 0 18px 10px; margin: 20px 0; overflow: hidden; }
.setup h2 { font-size: 13px; margin: 0 -18px 10px; padding: 7px 18px; gap: 8px; background: var(--title); border-bottom: 1px solid var(--bezel-edge); text-transform: uppercase; letter-spacing: .12em; color: var(--muted); }
.setup h2::before { content: ""; width: 8px; height: 8px; border-radius: 50%; background: var(--ok); box-shadow: 0 0 6px var(--ok-dim); }
details.setup { padding: 10px 18px; background: var(--bezel); }
details.setup summary { cursor: pointer; color: var(--muted); }
ol.route li { margin: 4px 0; }
ol.route .kw { color: var(--ok); font-weight: 700; font-family: var(--font-mono); font-size: 14px; }

pre.gherkin { background: var(--screen); color: var(--text); border: 1px solid var(--bezel-edge); border-radius: var(--radius-screen); padding: 12px 16px; overflow-x: auto; line-height: 1.6; margin: 12px 0; }
pre.gherkin .kw { color: var(--ok); font-weight: 700; }

.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 14px; }
.card { display: flex; flex-direction: column; gap: 6px; padding: 14px 16px; background: var(--bezel); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); color: var(--text); }
.card:hover { border-color: var(--ok-dim); text-decoration: none; }
.card > strong { font-family: var(--font-mono); }
.card > span { color: var(--muted); font-size: 14px; }
/* A card's summary is its first lines, not the whole paragraph. */
.card > span, .card.story .body > span { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 4; line-clamp: 4; overflow: hidden; }
.card.story { padding: var(--bezel-pad); gap: 0; }
.card.story img { width: 100%; aspect-ratio: 16 / 9; object-fit: cover; display: block; border-radius: var(--radius-screen); background: var(--screen); }
.card.story .body { display: flex; flex-direction: column; gap: 6px; padding: 10px 9px 9px; align-items: flex-start; color: var(--muted); font-size: 14px; }
.card.story .body strong { color: var(--text); font-size: 14px; font-family: var(--font-mono); }

.kicker { margin: 0; font: 700 12px var(--font-mono); color: var(--muted); text-transform: uppercase; letter-spacing: .06em; }
ul.before { margin: 6px 0 10px; padding-left: 20px; }
ul.before li, ul.related li { margin: 3px 0; }
dl.topics dt { font-family: var(--font-mono); font-weight: 700; margin-top: 14px; }
dl.topics dd { margin: 2px 0 0; color: var(--muted); }
ul.exps, ul.related { margin: 0; padding-left: 18px; }
ul.exps li { margin: 4px 0; }
dl.glossary dt { font-family: var(--font-mono); font-weight: 700; margin-top: 18px; scroll-margin-top: 60px; }
dl.glossary dd { margin: 4px 0 0; }
dl.glossary dd p { margin: 0 0 8px; }

/* A tutorial's steps, numbered. */
ol.steps { list-style: none; counter-reset: step; padding: 0; margin: 26px 0; }
ol.steps > li { counter-increment: step; position: relative; padding-left: 46px; margin: 0 0 30px; }
ol.steps > li::before { content: counter(step); position: absolute; left: 0; top: 0; display: grid; place-items: center; width: 30px; height: 30px; border-radius: var(--radius-control); background: var(--ok-fill); color: var(--ok); border: 1px solid var(--ok-dim); font: 700 14px var(--font-mono); }
ol.steps p.do { font-size: 17px; font-weight: 600; margin: 2px 0 4px; }
ol.steps p.see { margin: 0 0 8px; }
p.how { font-size: 17px; }
.see-also { color: var(--muted); font-size: 15px; }
details.tested { margin: 14px 0; padding: 8px 16px; background: var(--bezel); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); }
details.tested > summary { cursor: pointer; color: var(--muted); font: 12px var(--font-mono); text-transform: uppercase; letter-spacing: .06em; }
details.tested[open] > summary { margin-bottom: 8px; }

nav.toc { background: var(--bezel); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); padding: 10px 18px; margin: 18px 0; font-size: 15px; }
nav.toc strong { font-family: var(--font-mono); font-size: 12px; text-transform: uppercase; letter-spacing: .06em; color: var(--muted); }
nav.toc ul { margin: 6px 0 0; padding-left: 18px; }

section.exp { border-top: 1px solid var(--bezel-edge); margin-top: 30px; }
section.exp:first-of-type { border-top: 0; }
.notice { border: 1px solid var(--caution); border-radius: var(--radius-control); padding: 8px 12px; }
/* A screenshot is a screen in a bezel: concentric corners. */
figure { margin: 14px 0; max-width: 870px; padding: var(--bezel-pad); background: var(--bezel); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); }
figure img { display: block; width: 100%; aspect-ratio: 16 / 9; object-fit: cover; border-radius: var(--radius-screen); background: var(--screen); }
figcaption { color: var(--muted); font-size: 12px; padding: 7px 4px 2px; }
/* A request and its response: two screens in one bezel. */
figure.exchange pre.http { margin: 0; padding: 12px 16px; overflow-x: auto; background: var(--screen); color: var(--text); border-radius: var(--radius-screen); font: 13px/1.55 var(--font-mono); white-space: pre; }
figure.exchange pre.http + pre.http { margin-top: var(--bezel-pad); }
figure.exchange pre.response .status { font-weight: 700; color: var(--ok); }
figure.exchange pre.response.s4 .status, figure.exchange pre.response.s5 .status { color: var(--warning); }
details.requests { margin: 10px 0; }
details.requests > summary { cursor: pointer; color: var(--muted); font-size: 13px; }
/* A missing screenshot is a gap to note, not something to look at: keep it small. */
figure.placeholder { max-width: 360px; }
dl.meta { display: grid; grid-template-columns: max-content 1fr; gap: 4px 16px; font-size: 15px; margin: 12px 0 0; }
dl.meta dt { color: var(--muted); font-size: 12px; text-transform: uppercase; letter-spacing: .06em; padding-top: 2px; }
dl.meta dd { margin: 0; }

section.step { margin-top: 28px; }
section.step h2 .n { display: inline-grid; place-items: center; min-width: 28px; height: 28px; padding: 0 6px; border-radius: var(--radius-control); background: var(--ok-fill); color: var(--ok); border: 1px solid var(--ok-dim); font-size: 14px; }
ul.checks { list-style: none; padding: 0; margin: 10px 0; }
ul.checks li { padding: 6px 10px 6px 30px; position: relative; border-radius: var(--radius-control); }
ul.checks li::before { position: absolute; left: 10px; font-weight: 700; font-family: var(--font-mono); }
ul.checks li.ok::before { content: "✓"; color: var(--ok); }
ul.checks li.bad { background: var(--warning-fill); color: var(--on-warning); }
ul.checks li.bad::before { content: "✕"; color: var(--warning); }
ul.checks li.idle::before { content: "○"; color: var(--muted); }
.note { margin: 12px 0; padding: 10px 14px; border-radius: var(--radius-screen); background: var(--bezel); border: 1px solid var(--bezel-edge); border-left: 3px solid var(--caution); }
.note.warn { background: var(--caution-fill); color: var(--caution); border-color: var(--caution); }
.note.bad { background: var(--warning-fill); color: var(--on-warning); border-color: var(--warning); }

/* The state map: cards on the map's screen, the picked one's arrows lit. */
main:has(.states) { max-width: none; }
.states { display: grid; grid-template-columns: minmax(0, 1fr) 340px; gap: 16px; align-items: start; margin: 10px 0 20px; }
.states-view { position: relative; overflow: auto; max-height: 78vh; background: var(--map); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); }
.states.js .states-view { overflow: hidden; height: 78vh; }
.states.js svg.statemap { width: 100%; height: 100%; cursor: grab; touch-action: none; }
.states-tools { position: absolute; top: 8px; right: 8px; display: flex; gap: 4px; z-index: 1; }
.states-tools[hidden] { display: none; }
.states-tools button { font: 13px var(--font-mono); min-width: 30px; padding: 4px 8px; color: var(--text); background: var(--bezel); border: 1px solid var(--bezel-edge); border-radius: var(--radius-control); cursor: pointer; }
svg.statemap { display: block; font: 12px var(--font-mono); }
svg.statemap.dragging { cursor: grabbing; }
svg.statemap .move { fill: none; stroke: var(--muted); stroke-width: 1.4; opacity: .55; }
svg.statemap .move.v-ok { stroke: var(--ok); }
svg.statemap .move.v-bad { stroke: var(--warning); opacity: .9; }
svg.statemap marker path { fill: var(--muted); }
svg.statemap .state rect { fill: var(--off-fill); stroke: var(--off-edge); stroke-width: 1.5; }
svg.statemap .state rect.noshot { fill: var(--screen); stroke: none; }
svg.statemap .state text { fill: var(--text); }
svg.statemap .state text.hint { fill: var(--muted); text-anchor: middle; font-size: 11px; }
svg.statemap .state.start rect:first-of-type { stroke: var(--ok); stroke-width: 2.5; }
svg.statemap a:hover rect:first-of-type { stroke-width: 3; }
svg.statemap.picked .move { opacity: .12; }
svg.statemap.picked .move.out, svg.statemap.picked .move.in { opacity: 1; stroke-width: 2.4; }
svg.statemap.picked .move.out { stroke: var(--ok); }
svg.statemap.picked .move.in { stroke: var(--caution); }
svg.statemap.picked a[data-state] { opacity: .35; }
svg.statemap.picked a.sel, svg.statemap.picked a.near { opacity: 1; }
svg.statemap a.sel rect:first-of-type { stroke: var(--ok); stroke-width: 3; fill: var(--ok-fill); }
svg.statemap .more rect { fill: var(--caution-fill); stroke: var(--caution); stroke-width: 1.5; }
svg.statemap .more text { fill: var(--caution); text-anchor: middle; font-size: 11px; font-weight: 700; }
.states-panels { position: sticky; top: 64px; max-height: calc(100vh - 80px); overflow: auto; font-size: 14px; }
.states-panels h4 { margin: 14px 0 4px; font-size: 12px; text-transform: uppercase; letter-spacing: .06em; color: var(--muted); }
.states-panels ul { margin: 0; padding-left: 18px; }
.states-panels ul.moves li { margin: 3px 0; }
.states-panels ul.moves small { display: block; color: var(--muted); }
.states-panels .act { font-family: var(--font-mono); font-size: 12px; }
.states-panels figure { margin: 10px 0; }
.states-panels figcaption { font-size: 12px; color: var(--muted); margin-top: 6px; }
.state-panel { display: none; }
.state-panel:target, .state-panel.shown { display: block; }
.states.js .state-panel:target:not(.shown) { display: none; }
.states:has(.state-panel:target) .states-hint, .states:has(.state-panel.shown) .states-hint { display: none; }
@media (max-width: 1200px) { .states { grid-template-columns: 1fr; } .states-panels { position: static; max-height: none; } }

/* The DAG is drawn on the tactical map's screen. */
.map { overflow-x: auto; background: var(--map); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); padding: 8px; margin: 10px 0 20px; }
svg.dag { display: block; font: 12px var(--font-mono); }
svg.dag .edge { fill: none; stroke: var(--muted); stroke-width: 1.3; opacity: .7; }
svg.dag .override { fill: none; stroke: var(--caution); stroke-width: 1.5; stroke-dasharray: 5 4; }
svg.dag .conflict { fill: none; stroke: var(--warning); stroke-width: 2; }
svg.dag .head { fill: var(--muted); }
svg.dag .node rect { fill: var(--off-fill); stroke: var(--off-edge); stroke-width: 1.5; }
svg.dag .node text { fill: var(--text); text-anchor: middle; }
svg.dag .node.start rect { fill: var(--screen); stroke: var(--bezel-edge); }
svg.dag .node.v-ok rect { fill: var(--ok-fill); stroke: var(--ok); }
svg.dag .node.v-bad rect { fill: var(--warning-fill); stroke: var(--warning); }
svg.dag .node.v-warn rect { fill: var(--caution-fill); stroke: var(--caution); }
svg.dag .node.v-pending rect { stroke: var(--info); stroke-dasharray: 2 3; }
svg.dag .node.invariant rect { stroke-dasharray: 4 3; }
svg.dag .node.unreachable { opacity: .55; }
svg.dag .node.outside { opacity: .5; }
svg.dag .node.outside rect { stroke-dasharray: 2 3; }
svg.dag a:hover rect { stroke-width: 2.5; }

table { border-collapse: separate; border-spacing: 0; width: 100%; font-size: 15px; background: var(--bezel); border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); overflow: hidden; }
th, td { text-align: left; padding: 8px 12px; border-bottom: 1px solid var(--bezel-edge); vertical-align: top; }
tr:last-child td { border-bottom: 0; }
th { color: var(--muted); font-weight: 700; background: var(--title); font-size: 12px; text-transform: uppercase; letter-spacing: .06em; }

nav.pager { display: flex; justify-content: space-between; gap: 12px; margin-top: 48px; }
nav.pager a { flex: 1; max-width: 48%; padding: 10px 14px; border: 1px solid var(--bezel-edge); border-radius: var(--radius-panel); background: var(--bezel); }
nav.pager a.next { text-align: right; margin-left: auto; }
nav.pager small { display: block; color: var(--muted); font-size: 11px; text-transform: uppercase; letter-spacing: .06em; }
footer { margin-top: 40px; color: var(--muted); font-size: 13px; }

/* The theme page: swatches, and the components drawn in each variant. */
.swatches { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 8px; margin: 10px 0 24px; }
.swatch { border: 1px solid var(--bezel-edge); border-radius: var(--radius-screen); overflow: hidden; background: var(--bezel); font-family: var(--font-mono); font-size: 12px; }
.swatch .chip { height: 44px; border-bottom: 1px solid var(--bezel-edge); }
.swatch .meta { padding: 6px 8px; display: flex; flex-direction: column; }
.swatch .meta span { color: var(--muted); }
.previews { display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: var(--gap); }
.preview { background: var(--canvas); color: var(--text); padding: var(--gap); border-radius: var(--radius-window); border: 1px solid var(--bezel-edge); }
.preview .panel { background: var(--bezel); border-radius: var(--radius-panel); padding: var(--bezel-pad); }
.preview .panel + .panel { margin-top: var(--gap); }
.preview .title { font: 700 11px var(--font-mono); color: var(--muted); text-transform: uppercase; letter-spacing: .08em; padding: 4px 6px 6px; }
.preview .screen { background: var(--screen); border-radius: var(--radius-screen); padding: 10px 12px; font: 13px/1.7 var(--font-mono); }
.preview .row { display: flex; flex-wrap: wrap; gap: 6px; padding: 4px 2px; }
.btn, .lamp { font: 700 12px var(--font-mono); padding: 4px 9px; border-radius: var(--radius-control); border: 1px solid; }
.btn { background: var(--control); color: var(--text); border-color: var(--bezel-edge); }
.btn.active { background: var(--ok-fill); color: var(--ok); border-color: var(--ok-dim); }
.btn.caution { background: var(--caution-fill); color: var(--caution); border-color: var(--caution); }
.btn.danger { background: var(--warning-fill); color: var(--on-warning); border-color: var(--warning); }
.lamp { min-width: 52px; text-align: center; }
.lamp.off { background: var(--off-fill); color: var(--faint); border-color: var(--off-edge); }
.lamp.ok { background: var(--lamp-ok); color: var(--ok); border-color: var(--ok-dim); }
.lamp.caution { background: var(--caution); color: var(--canvas); border-color: var(--caution); }
.lamp.warn { background: var(--lamp-warning); color: var(--on-warning); border-color: var(--warning); }
.ink-ok { color: var(--ok); } .ink-caution { color: var(--caution); } .ink-warning { color: var(--warning); } .ink-info { color: var(--info); } .ink-highlight { color: var(--highlight); } .ink-muted { color: var(--muted); }

@media (max-width: 860px) {
  .layout { grid-template-columns: 1fr; }
  nav.side { position: static; height: auto; max-height: 50vh; border-right: 0; border-bottom: 1px solid var(--bezel-edge); }
  main { padding: 18px 16px 40px; }
  h1 { font-size: 23px; }
}
"#;
