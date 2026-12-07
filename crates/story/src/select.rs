//! Choosing some of a suite's tests: those of some sections, with some tags, or whose titles
//! say something. A large suite's CI runs the tests a change touches, a smoke run runs those
//! tagged `smoke`, and a team runs its own section.

use crate::plan::{Origin, Plan};
use expectation_model::{Owner, SectionId, Suite, Tagged};

/// Which tests to run. Empty, it chooses every one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Sections, by name, slug or directory: their tests and those of the sections under them.
    /// A test in any of them is chosen.
    pub sections: Vec<String>,
    /// A test with any of these tags is chosen.
    pub tags: Vec<String>,
    /// A test with any of these tags isn't, whatever else chose it.
    pub skip_tags: Vec<String>,
    /// A test whose title has any of these in it, or whose `Id:` is one of them, ignoring
    /// case, is chosen.
    pub titles: Vec<String>,
    /// A test owned by any of these (`Owner:` in the suite; the `@` may be left out) is chosen.
    pub owners: Vec<String>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
            && self.tags.is_empty()
            && self.skip_tags.is_empty()
            && self.titles.is_empty()
            && self.owners.is_empty()
    }

    /// For each plan, whether it is chosen. Every kind of thing named must narrow it (a test in
    /// one of the sections, *and* with one of the tags, *and* with one of the titles, *and*
    /// owned by one of the owners), and a tag
    /// to skip leaves a test out. A section, tag or owner the suite doesn't have is an error,
    /// so a misspelt one doesn't quietly choose nothing.
    pub fn choose(&self, suite: &Suite, plans: &[Plan]) -> Result<Vec<bool>, String> {
        let mut sections: Vec<SectionId> = vec![];
        for s in &self.sections {
            sections.extend(suite.subtree(suite.find_section(s)?));
        }
        let norm = |t: &String| t.trim().trim_start_matches('@').to_lowercase();
        let (tags, skip): (Vec<String>, Vec<String>) = (
            self.tags.iter().map(norm).collect(),
            self.skip_tags.iter().map(norm).collect(),
        );
        let known = all_tags(suite);
        for t in tags.iter().chain(&skip) {
            if !known.contains(t) {
                let some: Vec<&str> = known.iter().take(12).map(String::as_str).collect();
                return Err(if some.is_empty() {
                    format!("no tag `{t}`: nothing in the suite has `Tags:`")
                } else {
                    format!("no tag `{t}` in the suite; it has {}", some.join(", "))
                });
            }
        }
        let owners = suite.all_owners();
        for o in &self.owners {
            let bare = |n: &str| n.trim_start_matches('@').to_lowercase();
            if !owners.iter().any(|n| bare(n) == bare(o)) {
                return Err(if owners.is_empty() {
                    format!("no owner `{o}`: nothing in the suite has `Owner:`")
                } else {
                    let some: Vec<&str> = owners.iter().take(12).copied().collect();
                    format!("no owner `{o}` in the suite; it has {}", some.join(", "))
                });
            }
        }
        let titles: Vec<String> = self.titles.iter().map(|t| t.to_lowercase()).collect();
        Ok(plans
            .iter()
            .map(|p| {
                let mine = plan_tags(suite, p);
                (sections.is_empty() || sections.contains(&p.section))
                    && (tags.is_empty() || tags.iter().any(|t| mine.contains(t)))
                    && (titles.is_empty()
                        || titles.iter().any(|t| {
                            p.title.to_lowercase().contains(t.as_str())
                                || p.stable_id.as_ref().is_some_and(|i| i.to_lowercase() == *t)
                        }))
                    && (self.owners.is_empty()
                        || plan_owner(suite, p)
                            .is_some_and(|o| self.owners.iter().any(|n| o.is(n))))
                    && !skip.iter().any(|t| mine.contains(t))
            })
            .collect())
    }
}

/// A test's tags: its story's, or the expectation's it was made for (with that expectation's
/// feature's), and those of every section it is in.
pub fn plan_tags(suite: &Suite, plan: &Plan) -> Vec<String> {
    match plan.origin {
        Origin::Story { story, .. } => suite.tags_of(Tagged::Story(story)),
        Origin::Coverage { target } => suite.tags_of(Tagged::Expectation(target)),
        Origin::Reaching { section } => suite.tags_of(Tagged::Section(section)),
    }
}

/// Who owns a test: the nearest `Owner:` to its story, or to the expectation it was made for,
/// or to the section it visits.
pub fn plan_owner<'a>(suite: &'a Suite, plan: &Plan) -> Option<&'a Owner> {
    let at = match plan.origin {
        Origin::Story { story, .. } => &suite.story(story).span,
        Origin::Coverage { target } => &suite.exp(target).span,
        Origin::Reaching { section } => suite.section(section).span.as_ref()?,
    };
    suite.owner_at(at)
}

/// Every tag the suite uses anywhere, sorted.
pub fn all_tags(suite: &Suite) -> Vec<String> {
    let mut out: Vec<String> = suite
        .sections
        .iter()
        .flat_map(|s| &s.tags)
        .chain(suite.features.iter().flat_map(|f| &f.tags))
        .chain(suite.expectations.iter().flat_map(|e| &e.tags))
        .chain(suite.stories.iter().flat_map(|s| &s.tags))
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}
