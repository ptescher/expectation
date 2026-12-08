//! The Markdown pages, for reading on GitHub: the same manual as the site. An overview, a
//! page per tutorial and per feature, and the test report with a page per test.

use crate::manual::{self, Note};
use crate::{
    Docs, Facts, NO_SCREENSHOT, NOT_SUPPORTED, Page, action_heading, feature_slug, missing_shot,
    narrative, status_label, values, verdict_label, voice,
};
use expectation_graph::Node;
use expectation_model::text::paragraphs;
use expectation_model::{ExpId, PhraseBody, SectionId, StepText, Suite};
use expectation_story::{Attribution, Credit, State};
use expectation_story::{
    Because, Check, CheckResult, ControlRow, Exchange, Origin, Plan, Role, Status, StepResult,
    Verdict, exchange,
};
use std::fmt::Write;

const GENERATED: &str = "<!-- Generated from the suite's .expect files by Expectation (github.com/ptescher/expectation); edit those, not this. -->";

pub fn pages(d: &Docs, f: &Facts) -> Vec<Page> {
    // The overview is a partial build's way in too; the pages about the whole suite are not.
    let whole = d.partial.is_none();
    let mut pages = vec![Page {
        path: "README.md".into(),
        content: index(d),
    }];
    if whole {
        pages.extend([
            Page {
                path: "tests.md".into(),
                content: report(d, f),
            },
            Page {
                path: "glossary.md".into(),
                content: glossary(d),
            },
            Page {
                path: "vocabulary.md".into(),
                content: vocabulary(d),
            },
        ]);
    }
    let controls = if whole { d.control_rows() } else { vec![] };
    if !controls.is_empty() {
        pages.push(Page {
            path: "interactions.md".into(),
            content: interactions(d, &controls),
        });
        pages.push(Page {
            path: "interactions.json".into(),
            content: expectation_story::controls_json(d.suite, &controls, d.plans),
        });
    }
    for (i, slug) in d.contract_slugs().into_iter().enumerate().filter(|_| whole) {
        pages.push(Page {
            path: format!("contracts/{slug}.md"),
            content: contract_page(d, i, &slug),
        });
        pages.push(Page {
            path: format!("contracts/{slug}.json"),
            content: d.contracts[i].json(d.plans),
        });
    }
    for i in (0..d.plans.len()).filter(|&i| d.includes(d.plans[i].section)) {
        pages.push(Page {
            path: format!("tests/{}.md", d.plans[i].slug),
            content: test_page(d, f, i),
        });
        if let Some(t) = manual::tutorial(d, f, i) {
            pages.push(Page {
                path: format!("tutorials/{}.md", d.plans[i].slug),
                content: tutorial_page(d, f, i, &t),
            });
        }
    }
    for i in 0..d.outline.filter(|_| whole).map_or(0, |o| o.pages.len()) {
        pages.push(Page {
            path: format!("manual/{}.md", d.outline.unwrap().pages[i].slug),
            content: authored_page(d, i),
        });
    }
    for feature in d.suite.features.iter().filter(|x| d.includes(x.section)) {
        let path = format!("features/{}.md", feature_slug(d.suite, feature));
        pages.push(Page {
            path,
            content: feature_page(d, f, feature.id.0 as usize),
        });
    }
    pages
}

fn verdict_mark(v: Option<Verdict>) -> String {
    let icon = match v {
        Some(Verdict::Verified) => "✅",
        Some(Verdict::Failed) => "❌",
        Some(Verdict::Unsupported) => "🚧",
        Some(Verdict::Pending) => "📝",
        _ => "⚪",
    };
    format!("{icon} {}", verdict_label(v))
}

fn status_mark(s: Status) -> String {
    let icon = match s {
        Status::Passed => "✅",
        Status::Failed => "❌",
        Status::Skipped => "⏭️",
        Status::Unsupported => "🚧",
        Status::Pending => "📝",
        Status::NotRun => "⚪",
    };
    format!("{icon} {}", status_label(s))
}

fn up(from_subdir: bool) -> &'static str {
    if from_subdir { "../" } else { "" }
}

/// Prose with its `[[links]]` made into Markdown links. Code spans are Markdown already.
fn prose(d: &Docs, text: &str, from_subdir: bool) -> String {
    let mut o = String::new();
    for part in manual::inline(text) {
        match part {
            manual::Inline::Text(t) => o.push_str(t),
            manual::Inline::Code(c) => {
                let _ = write!(o, "`{c}`");
            }
            manual::Inline::Link(name) => match manual::find(d, name) {
                Some(r) => {
                    let _ = write!(o, "[{name}]({}{})", up(from_subdir), ref_path(d, r));
                }
                None => o.push_str(name),
            },
        }
    }
    o
}

fn ref_path(d: &Docs, r: manual::Ref) -> String {
    let s = d.suite;
    match r {
        manual::Ref::Section(id) => format!(
            "README.md#{}",
            expectation_model::text::slug(&s.section(id).name)
        ),
        manual::Ref::Feature(f) => format!("features/{}.md", feature_slug(s, s.feature(f))),
        manual::Ref::Exp(e) => {
            let x = s.exp(e);
            format!(
                "features/{}.md#{}",
                feature_slug(s, s.feature(x.feature)),
                x.slug
            )
        }
        manual::Ref::Tutorial(i) => format!("tutorials/{}.md", d.plans[i].slug),
        manual::Ref::Term(t) => format!("glossary.md#{}", s.glossary[t].slug),
        manual::Ref::Page(i) => format!(
            "manual/{}.md",
            d.outline.map_or("", |o| o.pages[i].slug.as_str())
        ),
    }
}

fn exp_link(d: &Docs, e: ExpId, from_subdir: bool) -> String {
    let x = d.suite.exp(e);
    // A hidden expectation has no entry on its topic page to link to.
    if x.hidden {
        return x.name.clone();
    }
    let feature = feature_slug(d.suite, d.suite.feature(x.feature));
    format!(
        "[{}]({}features/{feature}.md#{})",
        x.name,
        up(from_subdir),
        x.slug
    )
}

fn test_link(d: &Docs, i: usize, from_subdir: bool) -> String {
    let p = &d.plans[i];
    format!("[{}]({}tests/{}.md)", p.title, up(from_subdir), p.slug)
}

fn tutorial_link(d: &Docs, i: usize, from_subdir: bool) -> String {
    let p = &d.plans[i];
    format!(
        "[{}]({}tutorials/{}.md)",
        manual::short_title(d.suite, p),
        up(from_subdir),
        p.slug
    )
}

/// "Sketch › Drawing".
fn section_path(suite: &Suite, id: SectionId) -> String {
    let chain = suite.chain(id);
    let names: Vec<&str> = chain.iter().skip(1).map(|s| s.name.as_str()).collect();
    if names.is_empty() {
        suite.name.clone()
    } else {
        names.join(" › ")
    }
}

/// A page's first lines: the generated marker and the way back.
fn head(o: &mut String, s: &Suite, section: SectionId) {
    let _ = write!(o, "{GENERATED}\n\n[{}](../README.md)", s.name);
    if s.section(section).parent.is_some() {
        let _ = write!(o, " › {}", section_path(s, section));
    }
    o.push_str("\n\n");
}

/// A screenshot, or a placeholder. `alt` says what it shows: the step's outcome.
fn image(
    o: &mut String,
    look: &crate::Look,
    shot: Option<&str>,
    status: Status,
    stale: bool,
    reader: bool,
    alt: &str,
) {
    let alt = manual::plain(alt).replace('"', "'");
    let alt = if alt.is_empty() {
        "Screenshot".to_string()
    } else {
        alt
    };
    match shot {
        Some(shot) => {
            let _ = writeln!(
                o,
                "<img src=\"{}\" width=\"720\" alt=\"{alt}\">\n",
                look.screenshots.src(&look.up(), shot)
            );
            if stale {
                let _ = writeln!(o, "*From before this page changed.*\n");
            } else if status == Status::Failed {
                let _ = writeln!(o, "*What it looked like when this failed.*\n");
            }
        }
        None if reader => {}
        None => {
            let placeholder = if status == Status::Unsupported {
                NOT_SUPPORTED
            } else {
                NO_SCREENSHOT
            };
            let _ = writeln!(
                o,
                "<img src=\"../{placeholder}\" width=\"360\" alt=\"{}\">\n",
                manual::missing(status, stale)
            );
        }
    }
}

/// Requests, each as a `curl` command and the response it got, where a screenshot would be.
fn exchanges(o: &mut String, xs: &[&Exchange], stale: bool, failed: bool) {
    for (x, times) in crate::collapse(xs) {
        fenced(o, "sh", &exchange::curl(x));
        fenced(o, "http", &exchange::response(x));
        if times > 1 {
            let _ = writeln!(o, "*Sent {times} times.*\n");
        }
        if stale {
            let _ = writeln!(o, "*From before this page changed.*\n");
        } else if failed {
            let _ = writeln!(o, "*What came back when this failed.*\n");
        }
    }
}

/// A fenced code block, its fence longer than any run of backticks in `code`.
fn fenced(o: &mut String, lang: &str, code: &str) {
    let mut longest = 0;
    let mut run = 0;
    for c in code.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(3));
    let _ = writeln!(o, "{fence}{lang}\n{code}\n{fence}\n");
}

fn index(d: &Docs) -> String {
    let s = d.suite;
    let mut o = String::new();
    let _ = writeln!(o, "{GENERATED}\n\n# {}\n", s.name);
    if let Some(root) = s.sections.first() {
        for p in paragraphs(&root.description) {
            let _ = writeln!(o, "{}\n", prose(d, &p, false));
        }
    }
    if s.platforms.len() > 1 && !s.platform_about.is_empty() {
        let _ = writeln!(o, "## Versions of this manual\n");
        for p in &s.platforms {
            match s.platform_about.iter().find(|(n, _)| n == p) {
                Some((_, text)) => {
                    let _ = writeln!(o, "- **{p}**: {text}");
                }
                None => {
                    let _ = writeln!(o, "- **{p}**");
                }
            }
        }
        o.push('\n');
    }
    let _ = writeln!(
        o,
        "There is also an [HTML version](site/index.html) of this manual. The [glossary](glossary.md) explains \
         its terms, and the [test report](tests.md) shows the results of the last test run.\n"
    );
    // With an outline: a contents list first, then the chapters in the outline's order under
    // the heading of their part. Without one, the sections in the suite's own order.
    // Each section with its part and its depth below the chapter it is placed as.
    let mut order: Vec<(Option<(usize, usize)>, &expectation_model::Section)> = vec![];
    if let Some(outline) = d.outline {
        let _ = writeln!(o, "## Contents\n");
        for part in &outline.parts {
            let _ = writeln!(o, "**{}**\n", part.name);
            for item in &part.items {
                match *item {
                    crate::outline::Item::Section(id) => {
                        let sec = s.section(id);
                        let about = paragraphs(&sec.description)
                            .into_iter()
                            .next()
                            .unwrap_or_default();
                        let _ = writeln!(
                            o,
                            "- [{}](README.md#{}): {}",
                            sec.name,
                            expectation_model::text::slug(&sec.name),
                            manual::plain(&crate::outline::first_sentence(&about))
                        );
                    }
                    crate::outline::Item::Page(i) => {
                        let page = &outline.pages[i];
                        let _ = writeln!(
                            o,
                            "- [{}](manual/{}.md): {}",
                            page.title,
                            page.slug,
                            prose(d, &page.about(), false)
                        );
                    }
                }
            }
            if part.name == "Reference" {
                let _ = writeln!(
                    o,
                    "- [Glossary](glossary.md): What the words in this manual mean."
                );
            }
            o.push('\n');
        }
        for (p, part) in outline.parts.iter().enumerate() {
            for item in &part.items {
                if let crate::outline::Item::Section(id) = *item {
                    // Depth first, as the suite lists them, without the sections the outline
                    // places elsewhere.
                    let mut stack = vec![(id, 1usize)];
                    while let Some((x, depth)) = stack.pop() {
                        order.push((Some((p, depth)), s.section(x)));
                        let below = s
                            .section(x)
                            .children
                            .iter()
                            .rev()
                            .filter(|&&c| !outline.listed(c));
                        stack.extend(below.map(|&c| (c, depth + 1)));
                    }
                }
            }
        }
    } else {
        order = s.sections.iter().skip(1).map(|x| (None, x)).collect();
    }
    let mut last_part = None;
    for (part, section) in order {
        if let (Some((p, _)), Some(outline)) = (part, d.outline)
            && last_part != Some(p)
        {
            last_part = Some(p);
            let _ = writeln!(o, "## {}\n", outline.parts[p].name);
        }
        let depth = match part {
            Some((_, below)) => below + 2,
            None => s.chain(section.id).len(),
        }
        .min(6);
        let _ = writeln!(o, "{} {}\n", "#".repeat(depth), section.name);
        for p in paragraphs(&section.description) {
            let _ = writeln!(o, "{}\n", prose(d, &p, false));
        }
        if let Some(before) = manual::before(d, section.id) {
            o.push_str("**Before you begin:**");
            if let Some(parent) = before.parent {
                let _ = write!(o, " start from the setup in {}.", s.section(parent).name);
            }
            o.push_str("\n\n");
            for item in before.launch.iter().chain(&before.items) {
                let _ = writeln!(o, "- {}", prose(d, item, false));
            }
            if before.launch.is_some() || !before.items.is_empty() {
                o.push('\n');
            }
            if !before.route.is_empty() {
                if before.route_is_detail {
                    o.push_str("<details><summary>Step by step</summary>\n\n");
                }
                for (n, step) in before.route.iter().enumerate() {
                    let _ = writeln!(o, "{}. {}", n + 1, prose(d, step, false));
                }
                o.push('\n');
                if before.route_is_detail {
                    o.push_str("</details>\n\n");
                }
            }
        }
        let tutorials: Vec<usize> = (0..d.plans.len())
            .filter(|&i| {
                d.plans[i].section == section.id
                    && matches!(d.plans[i].origin, Origin::Story { .. })
            })
            .collect();
        if !tutorials.is_empty() {
            o.push_str("**Tutorials**\n\n");
            for i in tutorials {
                let Origin::Story { story, .. } = d.plans[i].origin else {
                    continue;
                };
                let about = paragraphs(&s.story(story).description)
                    .into_iter()
                    .next()
                    .unwrap_or_default();
                let _ = writeln!(
                    o,
                    "- **{}**: {}",
                    tutorial_link(d, i, false),
                    prose(d, &about, false)
                );
            }
            o.push('\n');
        }
        if !section.features.is_empty() {
            o.push_str("**Topics**\n\n");
            for &fid in &section.features {
                let feature = s.feature(fid);
                let about = paragraphs(&feature.description)
                    .into_iter()
                    .next()
                    .unwrap_or_default();
                let about = prose(d, &about, false);
                let _ = writeln!(
                    o,
                    "- **[{}](features/{}.md)**: {about}",
                    feature.name,
                    feature_slug(s, feature)
                );
            }
            o.push('\n');
        }
    }
    o
}

/// A hand-written page: its Markdown, with `[[links]]` made into links and a way back.
fn authored_page(d: &Docs, i: usize) -> String {
    let outline = d.outline.expect("hand-written pages come from the outline");
    let page = &outline.pages[i];
    let mut o = format!(
        "{GENERATED}\n\n[{}](../README.md) › {}\n\n",
        d.suite.name, outline.parts[page.part].name
    );
    let mut in_code = false;
    for line in page.source.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
            o.push_str(line);
        } else if in_code {
            o.push_str(line);
        } else {
            o.push_str(&prose(d, line, true));
        }
        o.push('\n');
    }
    o
}

fn tutorial_page(d: &Docs, f: &Facts, i: usize, t: &manual::Tutorial) -> String {
    let s = d.suite;
    let plan = &d.plans[i];
    let mut o = String::new();
    head(&mut o, s, plan.section);
    if let Some(k) = &t.kicker {
        let _ = writeln!(o, "*{k}*\n");
    }
    let _ = writeln!(o, "# {}\n", t.title);
    for p in &t.intro {
        let _ = writeln!(o, "{}\n", prose(d, p, true));
    }
    if !t.before.is_empty() {
        o.push_str("## Before you begin\n\n");
        for item in &t.before {
            let _ = writeln!(o, "- {}", prose(d, item, true));
        }
        o.push('\n');
        if let Some(sec) = t.details {
            let name = &s.section(sec).name;
            let _ = writeln!(
                o,
                "*[{name}](../README.md#{}) has the setup step by step.*\n",
                expectation_model::text::slug(name)
            );
        }
    }
    o.push_str("## Steps\n\n");
    for (n, step) in t.steps.iter().enumerate() {
        let _ = writeln!(o, "{}. **{}**", n + 1, prose(d, &step.doing, true));
        if !step.seen.is_empty() {
            let _ = writeln!(o, "\n   {}", prose(d, &step.seen, true));
        }
        o.push('\n');
        let mut img = String::new();
        if step.shot.is_some() || step.exchanges.is_empty() {
            image(
                &mut img,
                &d.look,
                step.shot.as_deref(),
                step.status,
                step.stale,
                d.reader(),
                if step.seen.is_empty() {
                    &step.doing
                } else {
                    &step.seen
                },
            );
        }
        let xs: Vec<&Exchange> = step.exchanges.iter().collect();
        exchanges(&mut img, &xs, step.stale, step.status == Status::Failed);
        for line in img.lines() {
            let _ = writeln!(o, "   {line}");
        }
    }
    if !t.related.is_empty() {
        o.push_str("## Learn more\n\n");
        for &fid in &t.related {
            let feature = s.feature(fid);
            let _ = writeln!(
                o,
                "- [{}](../features/{}.md)",
                feature.name,
                feature_slug(s, feature)
            );
        }
        o.push('\n');
    }
    if d.reader() {
        if let Some(n) = &t.narrative {
            let _ = writeln!(o, "The user story: {n}\n");
        }
        return o;
    }
    let _ = writeln!(
        o,
        "<details><summary>How this is tested: {}</summary>\n\nThis tutorial is also an acceptance test. \
         [Its report](../tests/{}.md) has every step, check and screenshot from the last run.\n",
        status_mark(f.status[i]),
        plan.slug
    );
    if let Some(n) = &t.narrative {
        let _ = writeln!(o, "The user story: {n}\n");
    }
    let _ = writeln!(o, "```gherkin\n{}```\n\n</details>", gherkin(&t.written));
    if let Origin::Story { .. } = plan.origin {}
    o
}

fn feature_page(d: &Docs, f: &Facts, fi: usize) -> String {
    let s = d.suite;
    let feature = &s.features[fi];
    let mut o = String::new();
    head(&mut o, s, feature.section);
    let _ = writeln!(o, "# {}\n", feature.name);
    for p in paragraphs(&feature.description) {
        let _ = writeln!(o, "{}\n", prose(d, &p, true));
    }
    // Expectations marked `Docs: hidden` are only in the test report; a table's copies are
    // shown as one table.
    for entry in manual::entries(s, feature.id) {
        let e = match entry {
            manual::Entry::One(e) => e,
            manual::Entry::Table { table, rows } => {
                o.push_str(&table_entry(d, f, table, &rows));
                continue;
            }
        };
        let x = s.exp(e);
        let _ = writeln!(o, "<a id=\"{}\"></a>\n\n## {}\n", x.slug, x.name);
        for p in paragraphs(&x.description) {
            let _ = writeln!(o, "{}\n", prose(d, &p, true));
        }
        let _ = writeln!(o, "{}\n", prose(d, &voice::how(s, &x.steps), true));
        for note in manual::notes(d, e) {
            let line = match note {
                Note::Except { when, see } if when.is_empty() => {
                    format!("**Exception:** see {}.", exp_link(d, see, true))
                }
                Note::Except { when, see } => {
                    format!("**Except** when {when}: see {}.", exp_link(d, see, true))
                }
                Note::ExceptionTo(other) => {
                    format!("An exception to {}.", exp_link(d, other, true))
                }
                Note::CanLeave { by, what } => {
                    format!("**Exception:** {} can leave {what}.", exp_link(d, by, true))
                }
            };
            let _ = writeln!(o, "> {line}\n");
        }
        match f.shot_of(d, e) {
            Some((p, step, shot)) => {
                if let Some(shot) = &shot {
                    image(
                        &mut o,
                        &d.look,
                        Some(shot),
                        Status::Passed,
                        false,
                        d.reader(),
                        &voice::how(s, &x.steps),
                    );
                }
                let r = crate::step_result(d, p, step);
                let xs = r.map(|r| crate::actions(&r.exchanges)).unwrap_or_default();
                exchanges(&mut o, &xs, false, false);
            }
            None => image(
                &mut o,
                &d.look,
                None,
                f.tested_by(e)
                    .first()
                    .map_or(Status::NotRun, |&p| f.status[p]),
                false,
                d.reader(),
                "",
            ),
        }
        let shown: Vec<String> = manual::shown_in(d, f, e)
            .into_iter()
            .map(|p| tutorial_link(d, p, true))
            .collect();
        if !shown.is_empty() {
            let _ = writeln!(o, "See it in {}.\n", shown.join(", "));
        }
        let tested_from = o.len();
        let _ = writeln!(
            o,
            "<details><summary>How this is tested: {}</summary>\n\n```gherkin\n{}```\n",
            verdict_mark(f.verdict(e)),
            gherkin(&x.steps)
        );
        let parents: Vec<String> = d
            .analysis
            .flow
            .parents(e)
            .map(|p| match p {
                Node::Start => "the section's setup".to_string(),
                Node::Exp(p) => exp_link(d, p, true),
            })
            .collect();
        match d.analysis.flow.level[e.0 as usize] {
            Some(_) => {
                let _ = writeln!(o, "- **Follows:** {}", parents.join(", "));
            }
            None if d.analysis.flow.cut_for(d.suite, e) => {
                let _ = writeln!(
                    o,
                    "- **Follows:** nothing the search found within its limits"
                );
            }
            None => {
                let _ = writeln!(
                    o,
                    "- **Unreachable:** nothing leads to a state where it applies"
                );
            }
        }
        let children: Vec<String> = d
            .analysis
            .flow
            .children(Node::Exp(e))
            .map(|c| exp_link(d, c, true))
            .collect();
        if !children.is_empty() {
            let _ = writeln!(o, "- **Leads to:** {}", children.join(", "));
        }
        let by = f.tested_by(e);
        let mut links: Vec<String> = by.iter().take(5).map(|&p| test_link(d, p, true)).collect();
        if by.len() > 5 {
            links.push(format!("[{} more](../tests.md)", by.len() - 5));
        }
        let _ = writeln!(
            o,
            "- **Tested by:** {}\n\n</details>\n",
            if links.is_empty() {
                "nothing yet".into()
            } else {
                links.join(", ")
            }
        );
        if d.reader() {
            o.truncate(tested_from);
        }
    }
    o
}

/// The copies of an `Examples:` table on their topic page, as one table: see the HTML's.
fn table_entry(d: &Docs, f: &Facts, table: usize, rows: &[ExpId]) -> String {
    let s = d.suite;
    let t = &s.tables[table];
    let title: String = manual::template(&t.title, &t.columns)
        .into_iter()
        .map(|(t, col)| if col { format!("*{t}*") } else { t })
        .collect();
    let mut o = format!(
        "<a id=\"{}\"></a>\n\n## {title}\n\n",
        manual::table_anchor(t)
    );
    for p in paragraphs(&t.description) {
        let _ = writeln!(o, "{}\n", prose(d, &manual::unfilled(&p, &t.columns), true));
    }
    let cell = |c: &str| c.replace('|', "\\|");
    let mut head: Vec<String> = t.columns.iter().map(|c| cell(c)).collect();
    head.push("What happens".into());
    if !d.reader() {
        head.push("Tests".into());
    }
    let _ = writeln!(o, "| {} |", head.join(" | "));
    let _ = writeln!(o, "|{}", " --- |".repeat(head.len()));
    for &e in rows {
        let x = s.exp(e);
        let mut cells: Vec<String> = x
            .row
            .iter()
            .flat_map(|r| &r.values)
            .map(|v| cell(v))
            .collect();
        // The row's anchor, so a link to this copy lands on it.
        if let Some(first) = cells.first_mut() {
            *first = format!("<a id=\"{}\"></a>{first}", x.slug);
        }
        cells.push(cell(&prose(d, &voice::how(s, &x.steps), true)));
        if !d.reader() {
            cells.push(verdict_mark(f.verdict(e)));
        }
        let _ = writeln!(o, "| {} |", cells.join(" | "));
    }
    o.push('\n');
    if !d.reader() {
        let tested: Vec<String> = rows
            .iter()
            .flat_map(|&e| f.tested_by(e))
            .take(5)
            .map(|p| test_link(d, p, true))
            .collect();
        let _ = writeln!(
            o,
            "<details><summary>How this is tested</summary>\n\n```gherkin\n{}{}```\n\n- **Tested by:** {}\n\n</details>\n",
            gherkin(&t.steps),
            manual::examples_table(t, rows.iter().map(|&e| s.exp(e))),
            if tested.is_empty() {
                "nothing yet".into()
            } else {
                tested.join(", ")
            }
        );
    }
    o
}

fn report(d: &Docs, f: &Facts) -> String {
    let s = d.suite;
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{GENERATED}\n\n[{}](README.md)\n\n# Test report\n\nEvery tutorial is also an acceptance test, and generated \
         tests reach the behaviour no tutorial does. This is what the last run found. The tests are written in the \
         [test vocabulary](vocabulary.md).\n",
        s.name
    );
    if let Some(text) = d.against_summary() {
        let _ = writeln!(o, "{text}\n");
    }
    match (d.report, &f.verdicts) {
        (Some(r), Some(v)) => {
            let count = |x: Verdict| v.iter().filter(|&&y| y == x).count();
            let _ = writeln!(
                o,
                "**{} tests:** {} passed, {} failed, {} not supported yet, {} pending. **{} expectations:** {} verified, \
                 {} failed, {} not supported yet, {} pending, {} untested.\n",
                r.results.len(),
                r.count(Status::Passed),
                r.count(Status::Failed),
                r.count(Status::Unsupported),
                r.count(Status::Pending),
                s.expectations.len(),
                count(Verdict::Verified),
                count(Verdict::Failed),
                count(Verdict::Unsupported),
                count(Verdict::Pending),
                count(Verdict::Untested)
            );
        }
        _ => o.push_str("The tests haven't run.\n\n"),
    }
    let controls = d.control_rows();
    if !controls.is_empty() {
        let unused = controls.iter().filter(|r| !r.used()).count();
        let _ = writeln!(
            o,
            "**Controls:** {} found, {unused} never used. See the [interactions](interactions.md).\n",
            controls.len()
        );
    }
    for (c, slug) in d.contracts.iter().zip(d.contract_slugs()) {
        let _ = writeln!(
            o,
            "**{}:** {} observed, {} not observed, {} unknown. See [{}](contracts/{slug}.md).\n",
            cell(&c.contract.kind_or_default()),
            c.count(State::Observed),
            c.count(State::NotObserved),
            c.count(State::Unknown),
            cell(&c.contract.name)
        );
    }
    for section in &s.sections {
        let tests: Vec<usize> = (0..d.plans.len())
            .filter(|&i| d.plans[i].section == section.id)
            .collect();
        if tests.is_empty() {
            continue;
        }
        let _ = writeln!(
            o,
            "## {}\n\n| Test | Kind | Result |\n| --- | --- | --- |",
            section_path(s, section.id)
        );
        for i in tests {
            let kind = match d.plans[i].origin {
                Origin::Story { .. } => format!("[tutorial](tutorials/{}.md)", d.plans[i].slug),
                Origin::Coverage { .. } | Origin::Reaching { .. } => "generated".into(),
            };
            let _ = writeln!(
                o,
                "| {} | {kind} | {} |",
                test_link(d, i, false),
                status_mark(f.status[i])
            );
        }
        o.push('\n');
    }
    // A large suite's maps are too big for a diagram in a page: the site has them a section at
    // a time.
    if s.expectations.len() > crate::html::SPLIT_OVER {
        let _ = writeln!(
            o,
            "## Maps\n\nThe suite is too large to draw here. [The map](site/map.html) shows what leads to what, \
             and [the state map](site/states.html) the states the app gets into, a page for each section."
        );
        return o;
    }
    let _ = writeln!(
        o,
        "## Map\n\nWhat leads to what, starting from each section's setup. Each expectation is placed after the ones \
         that get the system into a state where it applies. Dotted arrows are exceptions. Hexagons are invariants.\n"
    );
    let classes = |e: ExpId| -> Option<&'static str> {
        f.verdict(e).map(|v| match v {
            Verdict::Verified => "passed",
            Verdict::Failed => "failed",
            Verdict::Pending => "pending",
            Verdict::Untested | Verdict::Unsupported | Verdict::NotRun => "untested",
        })
    };
    let _ = writeln!(
        o,
        "```mermaid\n{}```",
        expectation_graph::export::mermaid(s, d.analysis, &classes)
    );
    let map =
        expectation_graph::states::explore(s, &d.analysis.precedence, &[], Default::default());
    let _ = writeln!(
        o,
        "\n## State map\n\nThe states the app can get into from each section's setup, and every way from one to \
         another. [The HTML site](site/states.html) has an interactive one, with screenshots.\n\n```mermaid\n{}```",
        expectation_graph::states::mermaid(s, &map)
    );
    o
}

/// Every control the driver listed, and the tests that used it: the ones nothing used are the
/// behaviour nobody has tried.
fn interactions(d: &Docs, rows: &[ControlRow]) -> String {
    let unused: Vec<&ControlRow> = rows.iter().filter(|r| !r.used()).collect();
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{GENERATED}\n\n[{}](README.md) › [Test report](tests.md)\n\n# Interactions\n\nThe buttons, fields and other \
         controls the tests found in the program, and which tests used them. A control is *used* when a test's \
         action acted on it; arranging a test's start doesn't count. The list is what the driver reported, not \
         proof that these are all the controls there are. Machine-readable: [interactions.json](interactions.json).\n",
        d.suite.name
    );
    let _ = writeln!(
        o,
        "**{} controls:** {} used, {} never used; {} have a gap.\n",
        rows.len(),
        rows.len() - unused.len(),
        unused.len(),
        rows.iter().filter(|r| !r.gaps.is_empty()).count()
    );
    if !unused.is_empty() {
        let _ = writeln!(o, "Never used:\n");
        for r in &unused {
            let _ = writeln!(o, "- {}", control_name(&r.control));
        }
        o.push('\n');
    }
    let _ = writeln!(
        o,
        "| View | Control | Behavior specified? | Authored stories | Generated tests | Result | Gaps |\n\
         | --- | --- | --- | --- | --- | --- | --- |"
    );
    for r in rows {
        let plan_links = |v: &[usize], dir: &str, tutorial: bool| -> String {
            if v.is_empty() {
                return "0".into();
            }
            v.iter()
                .take(3)
                .map(|&i| {
                    let p = &d.plans[i];
                    let title = if tutorial {
                        manual::short_title(d.suite, p)
                    } else {
                        p.title.clone()
                    };
                    format!("[{}]({dir}/{}.md)", title, p.slug)
                })
                .chain((v.len() > 3).then(|| format!("{} more", v.len() - 3)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut generated = r.generated.clone();
        generated.sort_unstable();
        generated.dedup();
        let specified = if r.specified.is_empty() {
            "No".to_string()
        } else {
            let names: Vec<String> = r
                .specified
                .iter()
                .take(3)
                .map(|&e| {
                    let pending = if d.suite.exp(e).pending {
                        " (pending)"
                    } else {
                        ""
                    };
                    format!("{}{pending}", exp_link(d, e, false))
                })
                .chain((r.specified.len() > 3).then(|| format!("{} more", r.specified.len() - 3)))
                .collect();
            format!("Yes: {}", names.join(", "))
        };
        let result = if !r.used() {
            let waiting: Vec<String> = r
                .waiting
                .iter()
                .map(|(s, n)| format!("{n} {}", status_label(*s)))
                .collect();
            if waiting.is_empty() {
                "⚠️ never used".to_string()
            } else {
                format!("⚪ not verified ({})", waiting.join(", "))
            }
        } else if r.failed > 0 {
            "❌ failed".into()
        } else if r.passed > 0 {
            "✅ passed".into()
        } else {
            "⚪ no result".into()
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
        let _ = writeln!(
            o,
            "| {} | {} | {specified} | {} | {} | {result} | {gaps} |",
            r.control.view,
            control_name(&r.control),
            plan_links(&r.authored(), "tutorials", true),
            plan_links(&generated, "tests", false),
        );
    }
    o
}

/// "Start (button)", or the id when it has no label.
fn control_name(c: &expectation_story::Control) -> String {
    let name = if c.label.is_empty() { &c.id } else { &c.label };
    if c.kind.is_empty() {
        format!("`{name}`")
    } else {
        format!("`{name}` ({})", c.kind)
    }
}

fn glossary(d: &Docs) -> String {
    let s = d.suite;
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{GENERATED}\n\n[{}](README.md)\n\n# Glossary\n\nWhat the words in this manual mean.\n",
        s.name
    );
    for i in manual::terms(s) {
        let t = &s.glossary[i];
        let _ = writeln!(o, "<a id=\"{}\"></a>\n\n**{}**\n", t.slug, t.name);
        for p in paragraphs(&t.description) {
            let _ = writeln!(o, "{}\n", prose(d, &p, false));
        }
        if let Some(r) = &t.reference {
            let _ = writeln!(o, "Reference: {}\n", md_link(r.text(), &r.url));
        }
    }
    o
}

/// A Markdown link whose text and address can't break out of it.
fn md_link(text: &str, url: &str) -> String {
    let mut t = String::new();
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '[' | ']' | '`' | '*' | '_' | '<' | '>' | '&' | '|'
        ) {
            t.push('\\');
        }
        t.push(c);
    }
    format!("[{t}]({})", url.replace('(', "%28").replace(')', "%29"))
}

fn vocabulary(d: &Docs) -> String {
    let s = d.suite;
    let v = &s.vocabulary;
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{GENERATED}\n\n[{}](README.md) › [Test report](tests.md)\n\n# Test vocabulary\n\nThe terms the tests are \
         written in: the states the system can be in, the things that can happen, and the shorthand for a few of them \
         together.\n",
        s.name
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
            let _ = writeln!(o, "## {}\n", s.section(g).name);
        }
        if !vars.is_empty() {
            o.push_str("**States**\n\n| State | Can be | To change it |\n| --- | --- | --- |\n");
            for var in vars {
                let set = voice::how_to_set(var)
                    .map(|t| voice::sentence(&t))
                    .unwrap_or_default();
                let _ = writeln!(o, "| {} | {} | {set} |", var.subject, values(var));
            }
            o.push('\n');
        }
        if !events.is_empty() {
            o.push_str("**Actions**\n\n| Action | What to do |\n| --- | --- |\n");
            for ev in events {
                let what = match voice::event(ev) {
                    voice::Action::Do(d) => voice::sentence(&d),
                    voice::Action::Happens(_) => "Nothing: it happens by itself.".into(),
                };
                let _ = writeln!(o, "| {} | {what} |", ev.text);
            }
            o.push('\n');
        }
        if !phrases.is_empty() {
            o.push_str("**Shorthand**\n\n| Phrase | Means |\n| --- | --- |\n");
            for p in phrases {
                let means = match &p.body {
                    PhraseBody::Setup(facts) => {
                        let f: Vec<String> = facts
                            .iter()
                            .map(|f| v.var(f.var).describe(&f.constraint))
                            .collect();
                        expectation_model::text::join_and(&f)
                    }
                    PhraseBody::Actions(actions) => actions
                        .iter()
                        .map(|t| s.describe_trigger(t))
                        .collect::<Vec<_>>()
                        .join(", then "),
                };
                let say = p.say.as_deref().map(voice::sentence).unwrap_or_default();
                let _ = writeln!(o, "| {} | {say} *({means})* |", p.name);
            }
            o.push('\n');
        }
    }
    o
}

fn test_page(d: &Docs, f: &Facts, i: usize) -> String {
    let s = d.suite;
    let plan = &d.plans[i];
    let result = d.report.and_then(|r| r.results.get(i));
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{GENERATED}\n\n[{}](../README.md) › [Test report](../tests.md)\n\n# {}\n",
        s.name, plan.title
    );
    match plan.origin {
        Origin::Story { story, .. } => {
            let st = s.story(story);
            if !st.narrative.is_empty() {
                let _ = writeln!(o, "> {}\n", narrative(&st.narrative));
            }
            let _ = writeln!(
                o,
                "The test behind the tutorial {}: every step it takes, what it checks and what it saw.\n",
                tutorial_link(d, i, true)
            );
        }
        Origin::Coverage { target } => {
            let _ = writeln!(
                o,
                "*Generated.* No tutorial reaches {}, so this test takes the shortest route there from the setup of «{}».\n",
                exp_link(d, target, true),
                s.section(plan.section).name
            );
        }
        Origin::Reaching { section } => {
            let _ = writeln!(
                o,
                "*Generated.* The tests in «{}» start there directly, so this test takes the way in, from the setup it follows, and checks that it gets there.\n",
                s.section(section).name
            );
        }
    }
    let _ = writeln!(o, "**Result:** {}\n", status_mark(f.status[i]));
    if let Some(a) = d.against(i) {
        let said: Vec<String> = a
            .said
            .iter()
            .map(|(label, v)| format!("{label} `{}`", v.replace('`', "'")))
            .collect();
        let mut line = String::new();
        if !said.is_empty() {
            let _ = write!(line, "**Run against:** {}. ", said.join(", "));
        }
        if let Some((_, text)) = &a.verdict {
            line.push_str(text);
        }
        let _ = writeln!(o, "{}\n", line.trim_end());
    }
    if let Some(note) = crate::began_note(result.and_then(|r| r.began)) {
        let _ = writeln!(o, "{note}\n");
    }
    if let Some(e) = result.and_then(|r| r.start.error.as_ref()) {
        let _ = writeln!(o, "> {e}\n");
    }

    let _ = writeln!(
        o,
        "<a id=\"step-0\"></a>\n\n## Start\n\n```gherkin\n{}```\n",
        start_lines(s, plan)
    );
    step_body(
        d,
        &mut o,
        &plan.start_checks,
        result.map(|r| &r.start),
        f.status[i],
    );
    step_evidence(d, &mut o, i, 0);
    for (n, step) in plan.steps.iter().enumerate() {
        let _ = writeln!(
            o,
            "<a id=\"step-{}\"></a>\n\n## {}. {}\n\n```gherkin\n{}```\n",
            n + 1,
            n + 1,
            action_heading(&step.text),
            gherkin(&step.text)
        );
        if !step.fired.is_empty() {
            let fired: Vec<String> = step.fired.iter().map(|&e| exp_link(d, e, true)).collect();
            let _ = writeln!(o, "Expected behaviour: {}.\n", fired.join(", "));
        }
        step_body(
            d,
            &mut o,
            &step.checks,
            result.and_then(|r| r.steps.get(n)),
            f.status[i],
        );
        step_evidence(d, &mut o, i, n + 1);
    }
    code_coverage(d, &mut o, i);
    o
}

/// Code coverage of the instrumented program while a test ran, apart from its result.
fn code_coverage(d: &Docs, o: &mut String, plan: usize) {
    use expectation_story::{Basis, CaptureState};
    for (cov, caps) in d.code_coverage_of(plan) {
        let _ = writeln!(
            o,
            "## Code coverage\n\nWhich of the program's own source ran while this test did. It is observed execution: it doesn't change the result above, and it doesn't show that anything was checked. Counts are running totals over the test; \"new\" is what a step added since the capture before it, when that can be told, and can include activity the test didn't cause.\n"
        );
        let about: Vec<String> = [
            ("Source", &cov.name),
            ("Revision", &cov.revision),
            ("Scope", &cov.scope),
        ]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}: {}", cell(v)))
        .collect();
        if !about.is_empty() {
            let _ = writeln!(o, "{}\n", about.join(" · "));
        }
        let _ = writeln!(
            o,
            "| Capture | Lines | Branches | Functions | New since |\n| --- | --- | --- | --- | --- |"
        );
        for c in &caps {
            let at = if c.step == 0 {
                "Start".to_string()
            } else {
                format!("Step {}", c.step)
            };
            if c.state != CaptureState::Captured {
                let what = if c.state == CaptureState::Missing {
                    "No capture at this step"
                } else {
                    "A capture that can't be used"
                };
                let _ = writeln!(
                    o,
                    "| {at} | {what}{}. That isn't the same as nothing being covered. | | | |",
                    if c.note.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", cell(&c.note))
                    }
                );
                continue;
            }
            let n = |k: expectation_story::Count| format!("{} of {}", k.hit, k.found);
            let new = match (c.new, c.basis) {
                (Some([l, b, f]), Basis::Since(from)) => format!(
                    "{}, since step {from} (the captures between are missing)",
                    crate::html::counted(l, b, f)
                ),
                (Some([l, b, f]), _) => crate::html::counted(l, b, f),
                (None, Basis::Baseline) => "the first capture: what ran before the test".into(),
                (None, Basis::Restart) => "the program restarted, so nothing is attributed".into(),
                (None, _) => "can't be told".into(),
            };
            let _ = writeln!(
                o,
                "| {at} | {} | {} | {} | {new} |",
                n(c.lines),
                n(c.branches),
                n(c.functions)
            );
        }
        o.push('\n');
        if let Some(url) = caps.first().and_then(|c| cov.report_for(&c.plan, &c.run)) {
            let _ = writeln!(
                o,
                "[The full coverage report](<{}>), hosted separately.\n",
                url.replace('>', "%3E")
                    .replace('<', "%3C")
                    .replace(' ', "%20")
            );
        }
    }
}

/// The contract evidence that counts for a step, if any: what the step did, as the extension
/// labelled it, and the contract it was held against.
fn step_evidence(d: &Docs, o: &mut String, plan: usize, step: usize) {
    let found = d.evidence_at(plan, step);
    if found.is_empty() {
        return;
    }
    let slugs = d.contract_slugs();
    let _ = writeln!(o, "Evidence:\n");
    for (c, e) in found {
        let cov = &d.contracts[c];
        let ev = &cov.contract.evidence[e];
        let _ = writeln!(
            o,
            "- {} ({}, {}), in [{}](../contracts/{}.md)",
            cell(&ev.label),
            ev.source.name(),
            ev.attribution.describe(),
            cell(&cov.contract.name),
            slugs[c]
        );
    }
    o.push('\n');
}

/// Text from outside (an extension's labels) as Markdown that can't become markup: no tags,
/// no links, no table breaks.
fn cell(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            '|' | '\\' | '`' | '*' | '_' | '[' | ']' | '#' => {
                o.push('\\');
                o.push(c);
            }
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// "the test › start", or "› step 2", linked to the step in its test's page.
fn step_link(d: &Docs, plan: usize, step: usize) -> String {
    let p = &d.plans[plan];
    let at = if step == 0 {
        "start".to_string()
    } else {
        format!("step {step}")
    };
    format!(
        "[{} › {at}](../tests/{}.md#step-{step})",
        cell(&p.title),
        p.slug
    )
}

/// One contract, held against the evidence: what was seen, what wasn't, and what nobody can say.
fn contract_page(d: &Docs, i: usize, slug: &str) -> String {
    let cov = &d.contracts[i];
    let c = &cov.contract;
    let mut o = String::new();
    let _ = writeln!(
        o,
        "{GENERATED}\n\n[{}](../README.md) › [Test report](../tests.md)\n\n# {}\n",
        d.suite.name,
        cell(&c.name)
    );
    let mut about = vec![cell(&c.kind_or_default())];
    if !c.revision.is_empty() {
        about.push(format!("revision {}", cell(&c.revision)));
    }
    about.push(format!("from {}", cell(&c.file)));
    let _ = writeln!(o, "{}\n", about.join(" · "));
    let _ = writeln!(
        o,
        "What the contract describes, held against the evidence the tests left. **Observed**: a test that ran saw it. \
         **Not observed**: every run's capture was complete and no test saw it, so it may deserve a story; it is a \
         candidate for review, not a failure. **Unknown**: nobody can tell, and the note says why. Evidence only counts \
         for the run its results are from, and none of this changes any test's result. Machine-readable: \
         [{slug}.json]({slug}.json).\n"
    );
    let _ = writeln!(
        o,
        "**{} outcomes:** {} observed, {} not observed, {} unknown.\n",
        cov.count(State::Observed) + cov.count(State::NotObserved) + cov.count(State::Unknown),
        cov.count(State::Observed),
        cov.count(State::NotObserved),
        cov.count(State::Unknown)
    );
    if !cov.runs.is_empty() {
        let runs: Vec<String> = cov
            .runs
            .iter()
            .map(|(id, how)| format!("`{}` ({})", id.replace('`', ""), completeness(*how)))
            .collect();
        let _ = writeln!(o, "**Runs:** {}.\n", runs.join(", "));
    }
    for group in cov.groups() {
        if c.excluded.iter().any(|(g, _)| g == group) {
            continue;
        }
        let _ = writeln!(
            o,
            "## {}\n\n| Outcome | State | Evidence | Note |\n| --- | --- | --- | --- |",
            cell(group)
        );
        for (n, (item, j)) in c.items.iter().zip(&cov.judged).enumerate() {
            if item.group != group || cov.excluded(n) {
                continue;
            }
            let outcome = if item.location.is_empty() {
                cell(&item.label)
            } else {
                format!("{}<br>{}", cell(&item.label), cell(&item.location))
            };
            let evidence: Vec<String> =
                j.by.iter()
                    .take(5)
                    .map(|&e| evidence_link(d, cov, e))
                    .chain((j.by.len() > 5).then(|| format!("{} more", j.by.len() - 5)))
                    .collect();
            let _ = writeln!(
                o,
                "| {outcome} | {} | {} | {} |",
                state_label(j.state),
                if evidence.is_empty() {
                    "—".into()
                } else {
                    evidence.join("<br>")
                },
                cell(&j.why)
            );
        }
        o.push('\n');
    }
    let notes = |o: &mut String, title: &str, intro: &str, notes: &[expectation_story::Note]| {
        if notes.is_empty() {
            return;
        }
        let _ = writeln!(o, "## {title}\n\n{intro}\n");
        for n in notes {
            let mut line = cell(&n.label);
            if !n.group.is_empty() {
                line = format!("{} — {line}", cell(&n.group));
            }
            if !n.reason.is_empty() {
                line = format!("{line}: {}", cell(&n.reason));
            }
            let seen = match cov.evidence(&n.evidence) {
                Some((_, credit)) => match credit.why_not() {
                    None => {
                        let idx = c.evidence.iter().position(|e| e.id == n.evidence).unwrap();
                        evidence_link(d, cov, idx)
                    }
                    Some(why) => format!("evidence {why}"),
                },
                None => "no evidence listed".into(),
            };
            let _ = writeln!(o, "- {line} ({seen})");
        }
        o.push('\n');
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
        let _ = writeln!(o, "## Evidence that doesn't count\n");
        for (why, n) in uncounted {
            let _ = writeln!(o, "- {n} {why}");
        }
        o.push('\n');
    }
    if !c.excluded.is_empty() {
        let _ = writeln!(o, "## Left out of the count\n");
        for (g, why) in &c.excluded {
            let _ = writeln!(o, "- {}: {}", cell(g), cell(why));
        }
        o.push('\n');
    }
    if !c.problems.is_empty() {
        let _ = writeln!(o, "## Lines of the coverage file left out\n");
        for p in &c.problems {
            let _ = writeln!(o, "- {}", cell(p));
        }
        o.push('\n');
    }
    o
}

fn evidence_link(d: &Docs, cov: &expectation_story::Coverage, e: usize) -> String {
    let ev = &cov.contract.evidence[e];
    let place = match cov.credit[e] {
        Credit::Counts { plan, step } => step_link(d, plan, step),
        _ => "no test".into(),
    };
    let mut how = vec![ev.source.name()];
    if !matches!(ev.attribution, Attribution::Declared | Attribution::Timed) {
        how.push(ev.attribution.describe());
    }
    format!("{place} ({})", how.join(", "))
}

fn state_label(s: State) -> &'static str {
    match s {
        State::Observed => "✅ observed",
        State::NotObserved => "🔎 not observed",
        State::Unknown => "❔ unknown",
    }
}

fn completeness(how: Option<expectation_story::Completeness>) -> &'static str {
    match how {
        Some(expectation_story::Completeness::Yes) => "complete capture",
        Some(expectation_story::Completeness::Partial) => "partial capture",
        Some(expectation_story::Completeness::No) => "no capture",
        None => "nothing says how complete",
    }
}

/// The state a test starts from, one line per state: what it arranges on top of its section's
/// start first, then the rest.
pub(crate) fn start_lines(s: &Suite, plan: &Plan) -> String {
    let section = &s.section(plan.section).start;
    let (own, rest): (Vec<_>, Vec<_>) = plan
        .start
        .iter()
        .partition(|(v, c)| section.get(*v) != Some(*c));
    let mut out = String::new();
    for (i, (v, c)) in own.into_iter().chain(rest).enumerate() {
        let keyword = if i == 0 { "Given" } else { "  And" };
        let _ = writeln!(out, "{keyword} {}", s.vocabulary.var(v).describe(c));
    }
    out
}

fn step_body(
    d: &Docs,
    o: &mut String,
    checks: &[Check],
    result: Option<&StepResult>,
    plan_status: Status,
) {
    let status = result.map_or(plan_status, |r| r.status);
    let stale = result.is_some_and(|r| r.stale);
    let shot = result.and_then(|r| r.screenshot.as_deref());
    let all: &[Exchange] = result.map_or(&[], |r| &r.exchanges);
    if shot.is_some() || all.is_empty() {
        image(o, &d.look, shot, status, stale, false, "");
        if shot.is_none() {
            let _ = writeln!(o, "*{}*\n", missing_shot(status, stale));
        }
    }
    exchanges(o, &crate::actions(all), stale, status == Status::Failed);
    for (role, summary) in [
        (Role::Setup, "Requests that set it up"),
        (Role::Check, "Requests that checked it"),
    ] {
        let xs: Vec<&Exchange> = all.iter().filter(|x| x.role == role).collect();
        if !xs.is_empty() {
            let _ = writeln!(o, "<details><summary>{summary} ({})</summary>\n", xs.len());
            exchanges(o, &xs, stale, false);
            o.push_str("</details>\n\n");
        }
    }
    if let Some(e) = result
        .and_then(|r| r.error.as_ref())
        .filter(|_| status == Status::Failed)
    {
        let _ = writeln!(o, "❌ **{e}**\n");
    }
    // Arranged states that read back as arranged say nothing the Start block doesn't.
    let mut arranged = 0;
    for (k, c) in checks.iter().enumerate() {
        let cr = result.and_then(|r| r.checks.get(k));
        if c.because == Because::Arranged && cr.is_some_and(|r| r.passed) {
            arranged += 1;
            continue;
        }
        let _ = writeln!(o, "- {}", check_line(d, c, cr));
    }
    if arranged > 0 {
        let _ = writeln!(
            o,
            "- ✅ every arranged state read back as arranged ({arranged})"
        );
    }
    o.push('\n');
}

fn check_line(d: &Docs, c: &Check, r: Option<&CheckResult>) -> String {
    let var = d.suite.vocabulary.var(c.var);
    let mark = match r {
        Some(r) if r.passed => "✅",
        Some(_) => "❌",
        None => "◻️",
    };
    let why = match &c.because {
        Because::Arranged => " · arranged".to_string(),
        Because::Expectation(e) => format!(" · {}", exp_link(d, *e, true)),
        Because::Story(_) => " · the story".to_string(),
        Because::Setup(x) => format!(" · the setup of «{}»", d.suite.section(*x).name),
    };
    let seen = match r {
        Some(r) if !r.passed => match (&r.observed, &r.error) {
            (_, Some(e)) => format!(" — couldn't observe it: {e}"),
            (Some(v), _) => format!(" — observed **{v}**"),
            (None, _) => String::new(),
        },
        _ => String::new(),
    };
    format!("{mark} {}{why}{seen}", var.describe(&c.expect))
}

pub(crate) fn gherkin(steps: &[StepText]) -> String {
    let mut s = String::new();
    for t in steps {
        let and = matches!(
            t.keyword,
            expectation_model::Keyword::And | expectation_model::Keyword::But
        );
        let _ = writeln!(
            s,
            "{}{} {}",
            if and { "  " } else { "" },
            t.keyword.as_str(),
            t.text
        );
    }
    s
}
