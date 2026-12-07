//! Lines to blocks. The format is line oriented like Gherkin: a line's first word decides
//! what it is, and indentation is only for people.

use expectation_model::{Diagnostic, Keyword, Span};

#[derive(Debug, Default)]
pub struct RawFile {
    /// The file's directory, relative to the suite's: which section it belongs to.
    pub dir: String,
    /// `Suite: <name>`: what the suite calls itself.
    pub name: Option<(String, Span)>,
    /// `Section: <name>` (or `Suite:`) and the text under it: its directory's title and description.
    pub section: Option<RawSection>,
    pub states: Vec<RawDecl>,
    pub events: Vec<RawDecl>,
    pub phrases: Vec<RawPhrase>,
    pub background: Vec<RawStep>,
    /// `Follows:` under the Background: the setup it is reached from.
    pub follows: Vec<RawStep>,
    pub features: Vec<RawFeature>,
    pub stories: Vec<RawStory>,
    pub terms: Vec<RawTerm>,
    /// `About: iOS: the ground station on an iPad` lines in a Vocabulary block: what a platform is.
    pub platform_about: Vec<(String, String, Span)>,
    /// `Scopes: sections` in a Vocabulary block: words declared in a top-level section belong
    /// to it. Only meaningful in the suite's top directory.
    pub scopes: Option<Span>,
    /// `Platform: desktop | iOS`: the platforms the suite is run on, the first the default.
    pub platforms: Vec<(String, Span)>,
    /// `On:` under a `Section:`: the platforms the whole file is about.
    pub on: Option<Vec<(String, Span)>>,
    /// `Allow:` lines: the warnings they let go, and the lines they reach (`None` for the
    /// file's whole directory, under a `Section:`).
    pub allows: Vec<RawAllow>,
    /// `Owner:` lines, reaching what an `Allow:` in the same place would.
    pub owners: Vec<RawOwner>,
    /// `Platform group: mobile = iOS | android`: a name for several platforms, usable wherever
    /// one is.
    pub platform_groups: Vec<RawGroup>,
    /// The expectations written with `Examples:`, as written: each copy's `row` names one.
    pub tables: Vec<RawTable>,
}

/// An expectation with `Examples:`, before it was copied for each row.
#[derive(Debug, Clone)]
pub struct RawTable {
    /// The `Examples:` line.
    pub span: Span,
    pub title: String,
    pub description: Vec<String>,
    pub steps: Vec<RawStep>,
    pub columns: Vec<String>,
}

/// `Owner: @checkout, @payments`.
#[derive(Debug)]
pub struct RawOwner {
    pub names: Vec<String>,
    pub span: Span,
    /// As [`RawAllow::lines`].
    pub lines: Option<(u32, u32)>,
}

/// `Platform group: mobile = iOS | android`.
#[derive(Debug)]
pub struct RawGroup {
    pub name: String,
    pub members: Vec<String>,
    pub span: Span,
}

/// `Examples:` and the table under it: one copy of the expectation or story for each row,
/// with each `<column>` in it replaced by the row's value.
#[derive(Debug, Clone)]
pub struct RawExamples {
    pub span: Span,
    pub columns: Vec<String>,
    /// Each row's values and where it is.
    pub rows: Vec<(Vec<String>, Span)>,
}

/// `Allow: untested, big-feature`.
#[derive(Debug)]
pub struct RawAllow {
    pub codes: Vec<String>,
    pub span: Span,
    /// The first and last line it reaches, under a Feature, Expectation or Story; `None` under a
    /// `Section:` or `Suite:`, where it reaches the directory.
    pub lines: Option<(u32, u32)>,
}

/// `Term: <name>` and its definition.
#[derive(Debug)]
pub struct RawTerm {
    pub name: String,
    pub span: Span,
    pub description: Vec<String>,
    /// `Reference: <label> | <url>`: where outside documentation explains the term.
    pub reference: Option<(String, Span)>,
}

/// A `State:` or `Event:` line, with the `Say:` or `Set:` line under it, and a state's
/// `Shows:` lines.
#[derive(Debug)]
pub struct RawDecl {
    pub text: String,
    pub span: Span,
    pub say: Option<(String, Span)>,
    /// A state's `Set:` lines for one value each: "lost: switch off the TX15".
    pub sets: Vec<(String, Span)>,
    pub shows: Vec<(String, Span)>,
    /// `Say[iOS]:`, `Set[iOS]:` and `Shows[iOS]:`: what differs on another platform.
    pub variants: Vec<Variant>,
}

/// A line that applies to one platform only: `Say[iOS]: tap UNLOCK`.
#[derive(Debug)]
pub struct Variant {
    pub platform: String,
    /// Which line it is: `Say:`/`Set:` replace, `Shows:` replace all of a state's.
    pub shows: bool,
    pub text: String,
    pub span: Span,
}

/// `Phrase: <name>`, its `Say:` and its steps.
#[derive(Debug)]
pub struct RawPhrase {
    pub name: String,
    pub span: Span,
    pub say: Option<(String, Span)>,
    pub steps: Vec<RawStep>,
    /// `Phrase[iOS]:`: the version of the phrase for that platform.
    pub platform: Option<(String, Span)>,
    pub variants: Vec<Variant>,
}

#[derive(Debug)]
pub struct RawSection {
    pub name: String,
    pub span: Span,
    pub description: Vec<String>,
    /// `Launch:` under it: how to start the program under test.
    pub launch: Option<(String, Span)>,
    /// `Launch[iOS]:`: how it starts on another platform.
    pub launch_variants: Vec<Variant>,
    /// `Tags:` under it: every test in the directory has them.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RawStep {
    pub keyword: Keyword,
    pub text: String,
    pub span: Span,
}

pub use expectation_model::Approval;

#[derive(Debug)]
pub struct RawFeature {
    /// `Approval:` under it; its expectations say the same unless they say otherwise.
    pub approval: Option<Approval>,
    pub name: String,
    pub span: Span,
    pub on: Option<Vec<(String, Span)>>,
    pub description: Vec<String>,
    pub expectations: Vec<RawExpectation>,
    /// `Tags:` under it.
    pub tags: Vec<String>,
    /// `Id:` under it.
    pub id: Option<(String, Span)>,
}

#[derive(Debug)]
pub struct RawExpectation {
    /// `Approval:` under it.
    pub approval: Option<Approval>,
    pub name: String,
    pub span: Span,
    pub on: Option<Vec<(String, Span)>>,
    pub description: Vec<String>,
    pub steps: Vec<RawStep>,
    pub overrides: Vec<(String, Span)>,
    /// `Hands over to:` the setup it names.
    pub hands_over: Vec<RawStep>,
    /// `Docs: hidden`.
    pub hidden: bool,
    /// `Status: pending`.
    pub pending: bool,
    /// `Tags:` under it.
    pub tags: Vec<String>,
    /// `Examples:` under it: it stands for one expectation per row.
    pub examples: Option<RawExamples>,
    /// `Id:` under it.
    pub id: Option<(String, Span)>,
    /// The table it is a row of, once the Examples are expanded: which table (in the file), and
    /// the row's values.
    pub row: Option<(usize, Vec<String>)>,
}

#[derive(Debug)]
pub struct RawStory {
    /// `Approval:` under it.
    pub approval: Option<Approval>,
    pub name: String,
    pub span: Span,
    pub on: Option<Vec<(String, Span)>>,
    pub narrative: Vec<String>,
    pub description: Vec<String>,
    pub scenarios: Vec<RawScenario>,
    /// `Tags:` under it.
    pub tags: Vec<String>,
    /// `Examples:` under it: it stands for one story per row.
    pub examples: Option<RawExamples>,
    /// `Id:` under it.
    pub id: Option<(String, Span)>,
}

#[derive(Debug)]
pub struct RawScenario {
    pub name: String,
    pub span: Span,
    pub description: Vec<String>,
    pub steps: Vec<RawStep>,
}

/// What a `Say:` or `Set:` line would describe.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    None,
    State,
    Event,
    Phrase,
}

#[derive(Clone, Copy, PartialEq)]
enum Block {
    None,
    Section,
    Vocabulary,
    Phrase,
    Background,
    Feature,
    Expectation,
    Story,
    Scenario,
    Term,
    /// The table under `Examples:`, in an Expectation or a Story.
    Examples,
}

const HEADERS: &[&str] = &[
    "Vocabulary:",
    "Background:",
    "Feature:",
    "Expectation:",
    "Story:",
    "Scenario:",
    "Term:",
];

/// `Say: …` or `Say[iOS]: …`: the platform tag, if any, and the text after the colon.
fn tagged<'a>(line: &'a str, word: &str) -> Option<(Option<String>, &'a str)> {
    let rest = line.strip_prefix(word)?;
    if let Some(rest) = rest.strip_prefix(':') {
        return Some((None, rest));
    }
    let (tag, rest) = rest.strip_prefix('[')?.split_once("]:")?;
    Some((Some(tag.trim().to_string()), rest))
}

fn step_keyword(line: &str) -> Option<(Keyword, &str)> {
    let (word, rest) = line.split_once(char::is_whitespace)?;
    let k = match word {
        "Given" => Keyword::Given,
        "When" => Keyword::When,
        "Then" => Keyword::Then,
        "And" => Keyword::And,
        "But" => Keyword::But,
        _ => return None,
    };
    Some((k, rest.trim()))
}

/// The next line after `i` with something on it, trimmed: not blank, not a comment.
fn next_line<'a>(lines: &[&'a str], i: usize) -> &'a str {
    lines[i + 1..]
        .iter()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("")
}

pub fn parse(file: &str, text: &str, diags: &mut Vec<Diagnostic>) -> RawFile {
    let mut out = RawFile::default();
    let mut block = Block::None;
    let mut last = Last::None;
    // A blank line between lines of description text starts a new paragraph.
    let mut blank = false;
    let lines: Vec<&str> = text.lines().collect();
    // Each header's line, and whether it starts something inside another (an Expectation in a
    // Feature, a Scenario in a Story): where an `Allow:` stops reaching.
    let mut headers: Vec<(u32, bool)> = vec![];
    // The `Allow:` lines under a Feature, Expectation or Story: the header they're under, and
    // whether only the next header of any kind ends them (an Expectation).
    // `Owner:` lines go the same way (the flag says which list the index is in).
    let mut item_allows: Vec<(bool, usize, u32, bool)> = vec![];
    // Whose `Examples:` table the rows are in: a story's, or an expectation's.
    let mut examples_of_story: Option<bool> = None;
    for (i, raw) in lines.iter().enumerate() {
        let span = Span::new(file, i as u32 + 1);
        let line = raw.trim();
        if line.is_empty() {
            blank = true;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let paragraph = std::mem::take(&mut blank);
        let push = |desc: &mut Vec<String>, text: String| {
            if paragraph && !desc.is_empty() {
                desc.push(String::new());
            }
            desc.push(text);
        };

        if let Some((h, name)) = ["Suite:", "Section:"]
            .iter()
            .find_map(|h| Some((*h, line.strip_prefix(h)?.trim())))
        {
            headers.push((span.line, false));
            if h == "Suite:" {
                out.name = Some((name.to_string(), span.clone()));
            }
            if let Some(prev) = &out.section {
                diags.push(
                    Diagnostic::error("syntax", "a file names its section once")
                        .at(&span, "")
                        .at(&prev.span, "named here first"),
                );
            }
            out.section = Some(RawSection {
                name: name.to_string(),
                span,
                description: vec![],
                launch: None,
                launch_variants: vec![],
                tags: vec![],
            });
            block = Block::Section;
            continue;
        }
        if let Some(h) = HEADERS.iter().find(|h| line.starts_with(**h)) {
            headers.push((span.line, matches!(*h, "Expectation:" | "Scenario:")));
            let title = line[h.len()..].trim().to_string();
            let needs_title = !matches!(*h, "Vocabulary:" | "Background:");
            if needs_title && title.is_empty() {
                diags
                    .push(Diagnostic::error("syntax", format!("`{h}` needs a name")).at(&span, ""));
            }
            block = match *h {
                "Vocabulary:" => Block::Vocabulary,
                "Background:" => Block::Background,
                "Feature:" => {
                    out.features.push(RawFeature {
                        approval: None,
                        name: title,
                        span,
                        on: None,
                        description: vec![],
                        expectations: vec![],
                        tags: vec![],
                        id: None,
                    });
                    Block::Feature
                }
                "Expectation:" => match out.features.last_mut() {
                    Some(f)
                        if matches!(block, Block::Feature | Block::Expectation)
                            || block == Block::Examples && examples_of_story == Some(false) =>
                    {
                        f.expectations.push(RawExpectation {
                            approval: None,
                            name: title,
                            span,
                            on: None,
                            description: vec![],
                            steps: vec![],
                            overrides: vec![],
                            hands_over: vec![],
                            hidden: false,
                            pending: false,
                            tags: vec![],
                            examples: None,
                            id: None,
                            row: None,
                        });
                        Block::Expectation
                    }
                    _ => {
                        diags.push(
                            Diagnostic::error("syntax", "an Expectation must be inside a Feature")
                                .at(&span, "")
                                .help("add a `Feature: <name>` line above it"),
                        );
                        Block::None
                    }
                },
                "Story:" => {
                    out.stories.push(RawStory {
                        approval: None,
                        name: title,
                        span,
                        on: None,
                        narrative: vec![],
                        description: vec![],
                        scenarios: vec![],
                        tags: vec![],
                        examples: None,
                        id: None,
                    });
                    Block::Story
                }
                "Term:" => {
                    out.terms.push(RawTerm {
                        name: title,
                        span,
                        description: vec![],
                        reference: None,
                    });
                    Block::Term
                }
                _ => match out.stories.last_mut() {
                    Some(s) if matches!(block, Block::Story | Block::Scenario) => {
                        s.scenarios.push(RawScenario {
                            name: title,
                            span,
                            description: vec![],
                            steps: vec![],
                        });
                        Block::Scenario
                    }
                    _ => {
                        diags.push(
                            Diagnostic::error("syntax", "a Scenario must be inside a Story")
                                .at(&span, "")
                                .help("add a `Story: <name>` line above it"),
                        );
                        Block::None
                    }
                },
            };
            continue;
        }

        if block == Block::Examples {
            let table = out
                .features
                .last_mut()
                .and_then(|f| f.expectations.last_mut())
                .filter(|_| examples_of_story == Some(false))
                .and_then(|e| e.examples.as_mut())
                .or_else(|| {
                    out.stories
                        .last_mut()
                        .filter(|_| examples_of_story == Some(true))
                        .and_then(|s| s.examples.as_mut())
                });
            let (Some(table), Some(row)) = (table, cells(line)) else {
                diags.push(
                    Diagnostic::error(
                        "examples",
                        "expected a row of the Examples table: `| a | b |`",
                    )
                    .at(&span, "")
                    .help("the table is the last thing in its Expectation or Story"),
                );
                continue;
            };
            if table.columns.is_empty() {
                let mut seen: Vec<&String> = vec![];
                for c in &row {
                    if c.is_empty() || !is_placeholder(c) || seen.contains(&c) {
                        diags.push(
                            Diagnostic::error("examples", format!("`{c}` can't name a column"))
                                .at(&span, "")
                                .help("each column has a name of its own: letters, digits, spaces, `-` and `_`"),
                        );
                    }
                    seen.push(c);
                }
                table.columns = row;
            } else if row.len() != table.columns.len() {
                diags.push(
                    Diagnostic::error(
                        "examples",
                        format!(
                            "this row has {} values for {} columns",
                            row.len(),
                            table.columns.len()
                        ),
                    )
                    .at(&span, "")
                    .at(&table.span, "the table"),
                );
            } else {
                table.rows.push((row, span));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Examples:") {
            let table = RawExamples {
                span: span.clone(),
                columns: vec![],
                rows: vec![],
            };
            let slot = match block {
                Block::Expectation => {
                    examples_of_story = Some(false);
                    out.features
                        .last_mut()
                        .and_then(|f| f.expectations.last_mut())
                        .map(|e| &mut e.examples)
                }
                Block::Story | Block::Scenario => {
                    examples_of_story = Some(true);
                    out.stories.last_mut().map(|s| &mut s.examples)
                }
                _ => None,
            };
            if !rest.trim().is_empty() {
                diags.push(
                    Diagnostic::error(
                        "examples",
                        "`Examples:` is a line of its own; the table goes under it",
                    )
                    .at(&span, ""),
                );
            }
            match slot {
                Some(slot) if slot.is_none() => {
                    *slot = Some(table);
                    block = Block::Examples;
                }
                Some(_) => diags.push(
                    Diagnostic::error(
                        "examples",
                        "an Expectation or Story has one `Examples:` table",
                    )
                    .at(&span, ""),
                ),
                None => diags.push(
                    Diagnostic::error(
                        "examples",
                        "`Examples:` goes at the end of an Expectation or Story",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Id:") {
            diags.extend(trailing_comment(&span, rest, false));
            let id = rest.trim();
            let well_formed = !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
            if !well_formed {
                diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Id:` takes one identifier that stays the same when the title changes: `Id: CART-12`",
                    )
                    .at(&span, "")
                    .help("an id is letters, digits, `-`, `_` and `.`"),
                );
                continue;
            }
            let slot = match block {
                Block::Feature => out.features.last_mut().map(|f| &mut f.id),
                Block::Expectation => out
                    .features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut())
                    .map(|e| &mut e.id),
                Block::Story => out.stories.last_mut().map(|s| &mut s.id),
                _ => None,
            };
            match slot {
                Some(Some((_, prev))) => diags.push(
                    Diagnostic::error("syntax", "one `Id:` line names this")
                        .at(&span, "")
                        .at(prev, "the first"),
                ),
                Some(slot) => *slot = Some((id.to_string(), span)),
                None => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Id:` goes right under a Feature, Expectation or Story",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Owner:") {
            diags.extend(trailing_comment(&span, rest, false));
            let names: Vec<String> = rest
                .split(',')
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .collect();
            if names.is_empty() || names.iter().any(|n| n.contains(char::is_whitespace)) {
                diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Owner:` names who looks after this, separated by commas: `Owner: @checkout`",
                    )
                    .at(&span, ""),
                );
                continue;
            }
            let lines = match block {
                Block::Section => None,
                Block::Feature | Block::Expectation | Block::Story => {
                    Some((headers.last().map_or(1, |h| h.0), u32::MAX))
                }
                _ => {
                    diags.push(
                        Diagnostic::error(
                            "syntax",
                            "`Owner:` goes right under a Suite, Section, Feature, Expectation or Story",
                        )
                        .at(&span, ""),
                    );
                    continue;
                }
            };
            if let Some(prev) = out
                .owners
                .iter()
                .find(|o| o.lines.map(|l| l.0) == lines.map(|l| l.0))
            {
                diags.push(
                    Diagnostic::error("syntax", "one `Owner:` line says who owns this")
                        .at(&span, "")
                        .at(&prev.span, "the first")
                        .help("name them all on one line: `Owner: @checkout, @payments`"),
                );
                continue;
            }
            if let Some((start, _)) = lines {
                item_allows.push((true, out.owners.len(), start, block == Block::Expectation));
            }
            out.owners.push(RawOwner { names, span, lines });
            continue;
        }
        if let Some(rest) = line.strip_prefix("Platform group:") {
            diags.extend(trailing_comment(&span, rest, false));
            if block != Block::Vocabulary {
                diags.push(
                    Diagnostic::error("syntax", "`Platform group:` belongs in a Vocabulary block")
                        .at(&span, ""),
                );
                continue;
            }
            match rest.split_once('=') {
                Some((name, members)) if !name.trim().is_empty() => {
                    out.platform_groups.push(RawGroup {
                        name: name.trim().to_string(),
                        members: members
                            .split('|')
                            .map(|m| m.trim().to_string())
                            .filter(|m| !m.is_empty())
                            .collect(),
                        span,
                    })
                }
                _ => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Platform group:` names a group and its platforms: `Platform group: mobile = iOS | android`",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Scopes:") {
            if block != Block::Vocabulary {
                diags.push(
                    Diagnostic::error("syntax", "`Scopes:` belongs in a Vocabulary block")
                        .at(&span, ""),
                );
            } else if rest.trim() == "sections" {
                out.scopes = Some(span.clone());
            } else {
                diags.push(
                    Diagnostic::error("syntax", "`Scopes:` can only say `sections`")
                        .at(&span, "")
                        .help("`Scopes: sections` makes the words of a top-level section its own"),
                );
            }
            continue;
        }
        if let (Some(rest), Block::Vocabulary) = (line.strip_prefix("About:"), block) {
            match rest.split_once(':') {
                Some((name, text)) if !name.trim().is_empty() && !text.trim().is_empty() => {
                    out.platform_about.push((
                        name.trim().to_string(),
                        text.trim().to_string(),
                        span.clone(),
                    ))
                }
                _ => diags.push(
                    Diagnostic::error("syntax", "`About:` needs a platform and what it is")
                        .at(&span, "")
                        .help("write `About: iOS: the ground station on an iPad or iPhone`"),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Platform:") {
            diags.extend(trailing_comment(&span, rest, false));
            if block != Block::Vocabulary {
                diags.push(
                    Diagnostic::error("syntax", "`Platform:` belongs in a Vocabulary block")
                        .at(&span, ""),
                );
            }
            out.platforms.extend(
                rest.split('|')
                    .map(|p| (p.trim().to_string(), span.clone()))
                    .filter(|(p, _)| !p.is_empty()),
            );
            continue;
        }
        if let Some((prefix, tag, rest)) = ["State", "Event", "Phrase"].iter().find_map(|p| {
            let (tag, rest) = tagged(line, p)?;
            Some((*p, tag, rest))
        }) {
            diags.extend(trailing_comment(&span, rest, false));
            let decl = RawDecl {
                text: rest.trim().to_string(),
                span: span.clone(),
                say: None,
                sets: vec![],
                shows: vec![],
                variants: vec![],
            };
            if !matches!(block, Block::Vocabulary | Block::Phrase) {
                diags.push(
                    Diagnostic::error(
                        "syntax",
                        format!("`{prefix}:` belongs in a Vocabulary block"),
                    )
                    .at(&span, ""),
                );
            } else if prefix != "Phrase" && tag.is_some() {
                diags.push(Diagnostic::error("syntax", format!("`{prefix}:` has no platform variants: tag its `Say:` or `Shows:` lines instead")).at(&span, ""));
            } else if prefix == "State" {
                out.states.push(decl);
                last = Last::State;
                block = Block::Vocabulary;
            } else if prefix == "Event" {
                out.events.push(decl);
                last = Last::Event;
                block = Block::Vocabulary;
            } else {
                out.phrases.push(RawPhrase {
                    name: decl.text,
                    span: span.clone(),
                    say: None,
                    steps: vec![],
                    platform: tag.map(|t| (t, span)),
                    variants: vec![],
                });
                last = Last::Phrase;
                block = Block::Phrase;
            }
            continue;
        }

        if let Some((tag, rest)) = tagged(line, "Launch") {
            diags.extend(trailing_comment(&span, rest, true));
            match (block, out.section.as_mut()) {
                (Block::Section, Some(sec)) => match tag {
                    Some(platform) => sec.launch_variants.push(Variant {
                        platform,
                        shows: false,
                        text: rest.trim().to_string(),
                        span,
                    }),
                    None => sec.launch = Some((rest.trim().to_string(), span)),
                },
                _ => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Launch:` goes right under the `Section:` it is for",
                    )
                    .at(&span, "")
                    .help("`Section: <name>` then `Launch: run cargo run`"),
                ),
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("Tags:") {
            diags.extend(trailing_comment(&span, rest, false));
            let tags: Vec<String> = rest
                .split(',')
                .map(|t| t.trim().trim_start_matches('@').to_lowercase())
                .filter(|t| !t.is_empty())
                .collect();
            let well_formed = |t: &String| {
                t.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
            };
            if tags.is_empty() || !tags.iter().all(well_formed) {
                diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Tags:` takes words separated by commas: `Tags: smoke, checkout`",
                    )
                    .at(&span, "")
                    .help("a tag is letters, digits, `-`, `_`, `.` and `/`"),
                );
                continue;
            }
            let slot = match block {
                Block::Section => out.section.as_mut().map(|s| &mut s.tags),
                Block::Feature => out.features.last_mut().map(|f| &mut f.tags),
                Block::Expectation => out
                    .features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut())
                    .map(|e| &mut e.tags),
                Block::Story => out.stories.last_mut().map(|s| &mut s.tags),
                _ => None,
            };
            match slot {
                Some(slot) => {
                    for t in tags {
                        if !slot.contains(&t) {
                            slot.push(t);
                        }
                    }
                }
                None => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Tags:` goes right under a Suite, Section, Feature, Expectation or Story",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("Allow:") {
            diags.extend(trailing_comment(&span, rest, false));
            let codes: Vec<String> = rest
                .split(',')
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .collect();
            let well_formed = |c: &String| {
                c.starts_with(|x: char| x.is_ascii_lowercase())
                    && c.chars()
                        .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-')
            };
            if codes.is_empty() || !codes.iter().all(well_formed) {
                diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Allow:` takes the codes of warnings: `Allow: untested, big-feature`",
                    )
                    .at(&span, ""),
                );
                continue;
            }
            match block {
                Block::Section => out.allows.push(RawAllow {
                    codes,
                    span,
                    lines: None,
                }),
                Block::Feature | Block::Expectation | Block::Story => {
                    let start = headers.last().map_or(1, |h| h.0);
                    item_allows.push((false, out.allows.len(), start, block == Block::Expectation));
                    out.allows.push(RawAllow {
                        codes,
                        span,
                        lines: Some((start, u32::MAX)),
                    });
                }
                _ => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Allow:` goes right under a Suite, Section, Feature, Expectation or Story",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("On:") {
            diags.extend(trailing_comment(&span, rest, false));
            let on: Vec<(String, Span)> = rest
                .split(',')
                .map(|p| (p.trim().to_string(), span.clone()))
                .filter(|(p, _)| !p.is_empty())
                .collect();
            let slot = match block {
                Block::Section => Some(&mut out.on),
                Block::Feature => out.features.last_mut().map(|f| &mut f.on),
                Block::Expectation => out
                    .features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut())
                    .map(|e| &mut e.on),
                Block::Story => out.stories.last_mut().map(|s| &mut s.on),
                _ => None,
            };
            match slot {
                Some(slot) if !on.is_empty() => *slot = Some(on),
                Some(_) => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`On:` needs platforms: `On: iOS` or `On: desktop, iOS`",
                    )
                    .at(&span, ""),
                ),
                None => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`On:` goes right under a Section, Feature, Expectation or Story",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }

        if let Some((tag, rest)) = tagged(line, "Shows") {
            diags.extend(trailing_comment(&span, rest, true));
            match (block, last, out.states.last_mut(), tag) {
                (Block::Vocabulary, Last::State, Some(d), None) => {
                    d.shows.push((rest.trim().to_string(), span))
                }
                (Block::Vocabulary, Last::State, Some(d), Some(platform)) => {
                    d.variants.push(Variant {
                        platform,
                        shows: true,
                        text: rest.trim().to_string(),
                        span,
                    })
                }
                _ => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Shows:` goes right under the `State:` it describes",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some((prefix, tag, rest)) = ["Say", "Set"].iter().find_map(|p| {
            let (tag, rest) = tagged(line, p)?;
            Some((*p, tag, rest))
        }) {
            diags.extend(trailing_comment(&span, rest, true));
            let said = Some((rest.trim().to_string(), span.clone()));
            let ok = matches!(
                (block, last, prefix),
                (Block::Vocabulary, Last::State, "Set")
                    | (Block::Vocabulary, Last::Event, "Say")
                    | (Block::Phrase, _, "Say")
            );
            if !ok {
                diags.push(
                    Diagnostic::error(
                        "syntax",
                        format!("`{prefix}:` goes right under the thing it describes"),
                    )
                    .at(&span, "")
                    .help("`Set:` under a `State:`, and `Say:` under an `Event:` or a `Phrase:`"),
                );
                continue;
            }
            if let Some(platform) = tag {
                let variant = Variant {
                    platform,
                    shows: false,
                    text: rest.trim().to_string(),
                    span,
                };
                match (block, last) {
                    (Block::Phrase, _) => out.phrases.last_mut().unwrap().variants.push(variant),
                    (_, Last::State) => out.states.last_mut().unwrap().variants.push(variant),
                    _ => out.events.last_mut().unwrap().variants.push(variant),
                }
                continue;
            }
            // A state can have a `Set:` for each value; the resolver sorts them out.
            if let (Block::Vocabulary, Last::State, Some(d)) = (block, last, out.states.last_mut())
            {
                d.sets.push((rest.trim().to_string(), span));
                continue;
            }
            let target = match (block, last) {
                (Block::Phrase, _) => out.phrases.last_mut().map(|p| &mut p.say),
                (_, Last::State) => out.states.last_mut().map(|d| &mut d.say),
                _ => out.events.last_mut().map(|d| &mut d.say),
            };
            if let Some(t) = target {
                *t = said;
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("Docs:") {
            match (
                block,
                out.features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut()),
            ) {
                (Block::Expectation, Some(e)) if rest.trim() == "hidden" => e.hidden = true,
                (Block::Expectation, Some(_)) => diags.push(
                    Diagnostic::error("syntax", "`Docs:` can only say `hidden`")
                        .at(&span, "")
                        .help(value_help(
                            rest,
                            "`Docs: hidden` keeps an expectation out of the reading pages",
                        )),
                ),
                _ => diags.push(
                    Diagnostic::error("syntax", "`Docs:` belongs in an Expectation").at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Approval:") {
            let value = match rest.trim() {
                "approved" => Some(Approval::Approved),
                "proposed" => Some(Approval::Proposed),
                _ => None,
            };
            let slot = match block {
                Block::Feature => out.features.last_mut().map(|f| &mut f.approval),
                Block::Expectation => out
                    .features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut())
                    .map(|e| &mut e.approval),
                Block::Story => out.stories.last_mut().map(|s| &mut s.approval),
                _ => None,
            };
            match (slot, value) {
                (Some(slot), Some(v)) if slot.is_none() => *slot = Some(v),
                (Some(slot), Some(_)) if slot.is_some() => diags
                    .push(Diagnostic::error("syntax", "`Approval:` is given once").at(&span, "")),
                (Some(_), None) => diags.push(
                    Diagnostic::error("syntax", "`Approval:` is `approved` or `proposed`")
                        .at(&span, "")
                        .help(value_help(
                            rest,
                            "leave it out while nobody has said either",
                        )),
                ),
                _ => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "`Approval:` belongs right under a Feature, Expectation or Story",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Status:") {
            match (
                block,
                out.features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut()),
            ) {
                (Block::Expectation, Some(e)) if rest.trim() == "pending" => e.pending = true,
                (Block::Expectation, Some(_)) => diags.push(
                    Diagnostic::error("syntax", "`Status:` can only say `pending`")
                        .at(&span, "")
                        .help(value_help(
                            rest,
                            "`Status: pending` marks an expectation written before the behaviour exists",
                        )),
                ),
                _ => diags.push(
                    Diagnostic::error("syntax", "`Status:` belongs in an Expectation")
                        .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Reference:") {
            match (block, out.terms.last_mut()) {
                (Block::Term, Some(t)) if t.reference.is_none() => {
                    t.reference = Some((rest.trim().to_string(), span))
                }
                (Block::Term, Some(_)) => diags
                    .push(Diagnostic::error("syntax", "a Term has one `Reference:`").at(&span, "")),
                _ => diags.push(
                    Diagnostic::error("syntax", "`Reference:` belongs in a Term")
                        .at(&span, "")
                        .help("add a `Term: <name>` line above it"),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Follows:") {
            diags.extend(trailing_comment(&span, rest, false));
            match block {
                Block::Background => out.follows.push(RawStep {
                    keyword: Keyword::Given,
                    text: rest.trim().to_string(),
                    span,
                }),
                _ => diags.push(
                    Diagnostic::error("syntax", "`Follows:` belongs in a Background").at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Hands over to:") {
            diags.extend(trailing_comment(&span, rest, false));
            match (
                block,
                out.features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut()),
            ) {
                (Block::Expectation, Some(e)) => e.hands_over.push(RawStep {
                    keyword: Keyword::Given,
                    text: rest.trim().to_string(),
                    span,
                }),
                _ => diags.push(
                    Diagnostic::error("syntax", "`Hands over to:` belongs in an Expectation")
                        .at(&span, ""),
                ),
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("Overrides:") {
            diags.extend(trailing_comment(&span, rest, false));
            match (
                block,
                out.features
                    .last_mut()
                    .and_then(|f| f.expectations.last_mut()),
            ) {
                (Block::Expectation, Some(e)) => e.overrides.push((rest.trim().to_string(), span)),
                _ => diags.push(
                    Diagnostic::error("syntax", "`Overrides:` belongs in an Expectation")
                        .at(&span, ""),
                ),
            }
            continue;
        }

        // Features, sections and terms hold no steps, so a line there that starts with "When"
        // or "Then" is prose: "When PEN is selected, each click adds a shape".
        // In a story with scenarios, everything before the first is its introduction, even a
        // sentence that starts with "When": "When you first unpack the kettle, it is empty."
        let prose = matches!(block, Block::Feature | Block::Section | Block::Term)
            || block == Block::Story && scenario_follows(&lines, i);
        if let Some((keyword, text)) = step_keyword(line).filter(|_| !prose) {
            diags.extend(trailing_comment(&span, text, false));
            let step = RawStep {
                keyword,
                text: text.to_string(),
                span: span.clone(),
            };
            match block {
                Block::Phrase => out.phrases.last_mut().unwrap().steps.push(step),
                Block::Background => out.background.push(step),
                Block::Expectation => out
                    .features
                    .last_mut()
                    .unwrap()
                    .expectations
                    .last_mut()
                    .unwrap()
                    .steps
                    .push(step),
                Block::Scenario => out
                    .stories
                    .last_mut()
                    .unwrap()
                    .scenarios
                    .last_mut()
                    .unwrap()
                    .steps
                    .push(step),
                Block::Story => {
                    // Steps straight under a Story form one scenario named after it.
                    let story = out.stories.last_mut().unwrap();
                    story.scenarios.push(RawScenario {
                        name: story.name.clone(),
                        span: story.span.clone(),
                        description: vec![],
                        steps: vec![step],
                    });
                    block = Block::Scenario;
                }
                _ => diags.push(
                    Diagnostic::error(
                        "syntax",
                        "a step must be inside a Background, Expectation, Story or Scenario",
                    )
                    .at(&span, ""),
                ),
            }
            continue;
        }

        // Free text: descriptions and narratives.
        let text = line.to_string();
        match block {
            Block::Section => push(&mut out.section.as_mut().unwrap().description, text),
            Block::Feature => push(&mut out.features.last_mut().unwrap().description, text),
            Block::Term => push(&mut out.terms.last_mut().unwrap().description, text),
            Block::Expectation => {
                let e = out
                    .features
                    .last_mut()
                    .unwrap()
                    .expectations
                    .last_mut()
                    .unwrap();
                if e.steps.is_empty() {
                    diags.extend(near_keyword(&span, line));
                    push(&mut e.description, text);
                } else {
                    diags.push(unexpected(&span, line));
                }
            }
            Block::Story => {
                // The user story's own lines are the narrative; anything else introduces it.
                // "As someone who …" is narrative too when "I want" follows it.
                let story = out.stories.last_mut().unwrap();
                let narrative = ["As a ", "As an ", "I want", "So that", "In order to"]
                    .iter()
                    .any(|p| line.starts_with(p))
                    || line.starts_with("As ") && next_line(&lines, i).starts_with("I want");
                if narrative {
                    story.narrative.push(text)
                } else {
                    push(&mut story.description, text)
                }
            }
            Block::Scenario => {
                let s = out
                    .stories
                    .last_mut()
                    .unwrap()
                    .scenarios
                    .last_mut()
                    .unwrap();
                if s.steps.is_empty() {
                    diags.extend(near_keyword(&span, line));
                    push(&mut s.description, text);
                } else {
                    diags.push(unexpected(&span, line));
                }
            }
            _ => diags.push(unexpected(&span, line)),
        }
    }
    for f in &out.features {
        if f.approval != Some(Approval::Proposed) {
            continue;
        }
        for e in f
            .expectations
            .iter()
            .filter(|e| e.approval == Some(Approval::Approved))
        {
            diags.push(
                Diagnostic::error(
                    "approval-conflict",
                    format!("«{}» is approved inside a feature that is proposed", e.name),
                )
                .at(&e.span, "")
                .at(&f.span, "the feature")
                .help("approve the feature too, or propose the expectation"),
            );
        }
    }
    // An item's `Allow:` reaches the line before the next header that isn't inside it.
    for (owner, a, start, innermost) in item_allows {
        let end = headers
            .iter()
            .find(|(line, inside)| *line > start && (innermost || !inside))
            .map_or(u32::MAX, |(line, _)| line - 1);
        let lines = if owner {
            &mut out.owners[a].lines
        } else {
            &mut out.allows[a].lines
        };
        if let Some((_, to)) = lines {
            *to = end;
        }
    }
    expand_examples(&mut out, diags);
    out
}

/// The cells of a table row, `| a | b |`: split at each `|` not escaped as `\|`.
fn cells(line: &str) -> Option<Vec<String>> {
    let inner = line.strip_prefix('|')?.trim_end();
    let inner = inner.strip_suffix('|').filter(|i| !i.ends_with('\\'))?;
    let mut out = vec![String::new()];
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                out.last_mut().unwrap().push('|');
                chars.next();
            }
            '|' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    Some(out.into_iter().map(|c| c.trim().to_string()).collect())
}

/// `text` with each `<column>` replaced by the row's value; `None` (and the column's name) when
/// it names a column the table doesn't have.
fn fill(text: &str, columns: &[String], row: &[String]) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        let Some(close) = rest[open..].find('>') else {
            break;
        };
        let name = &rest[open + 1..open + close];
        out.push_str(&rest[..open]);
        match columns.iter().position(|c| c == name) {
            Some(i) => out.push_str(&row[i]),
            None if is_placeholder(name) => return Err(name.to_string()),
            None => out.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Whether `<name>` reads as a column's name rather than text that has angle brackets in it.
fn is_placeholder(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
}

/// Each expectation and story with `Examples:` becomes one per row. The title says which row:
/// its `<column>`s are filled in, or the row's values follow it in brackets. Each copy is where
/// its row is, so what is said about one points there; steps that use a column point at the
/// row too, and the rest at the step.
fn expand_examples(out: &mut RawFile, diags: &mut Vec<Diagnostic>) {
    struct Copy<'a> {
        table: &'a RawExamples,
        row: &'a [String],
        at: &'a Span,
        bad: Vec<(String, Span)>,
    }
    impl Copy<'_> {
        fn text(&mut self, text: &str, span: &Span) -> String {
            fill(text, &self.table.columns, self.row).unwrap_or_else(|name| {
                if !self.bad.iter().any(|(n, _)| *n == name) {
                    self.bad.push((name, span.clone()));
                }
                text.to_string()
            })
        }
        fn step(&mut self, s: &RawStep) -> RawStep {
            let text = self.text(&s.text, &s.span);
            RawStep {
                keyword: s.keyword,
                span: if text == s.text {
                    s.span.clone()
                } else {
                    self.at.clone()
                },
                text,
            }
        }
        fn title(&mut self, name: &str, span: &Span) -> String {
            let filled = self.text(name, span);
            if filled != name {
                filled
            } else {
                format!("{name} ({})", self.row.join(", "))
            }
        }
        fn lines(&mut self, lines: &[String], span: &Span) -> Vec<String> {
            lines.iter().map(|l| self.text(l, span)).collect()
        }
        fn report(self, diags: &mut Vec<Diagnostic>) {
            for (name, span) in self.bad {
                diags.push(
                    Diagnostic::error("examples", format!("the Examples have no column `{name}`"))
                        .at(&span, "")
                        .at(&self.table.span, "the table")
                        .help(format!(
                            "its columns are {}",
                            self.table
                                .columns
                                .iter()
                                .map(|c| format!("`{c}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                );
            }
        }
    }
    // A table that can't be read stands for nothing; the error says why.
    let usable = |t: &RawExamples, texts: Vec<&str>, diags: &mut Vec<Diagnostic>| -> bool {
        for c in &t.columns {
            let mark = format!("<{c}>");
            if !texts.iter().any(|x| x.contains(&mark)) {
                diags.push(
                    Diagnostic::warning(
                        "examples",
                        format!("nothing says `<{c}>`, so the column `{c}` changes nothing"),
                    )
                    .at(&t.span, "")
                    .help(format!("use `<{c}>` in a step, or take the column out")),
                );
            }
        }
        if t.rows.is_empty() {
            diags.push(
                Diagnostic::error(
                    "examples",
                    "`Examples:` needs a table: a row of column names, then a row for each example",
                )
                .at(&t.span, "")
                .help("| plan  | price |\n| basic | low   |"),
            );
            return false;
        }
        true
    };
    for f in &mut out.features {
        let mut expanded = vec![];
        for e in std::mem::take(&mut f.expectations) {
            let Some(table) = e.examples.clone() else {
                expanded.push(e);
                continue;
            };
            let texts = std::iter::once(e.name.as_str())
                .chain(e.description.iter().map(String::as_str))
                .chain(e.steps.iter().chain(&e.hands_over).map(|s| s.text.as_str()))
                .chain(e.overrides.iter().map(|(o, _)| o.as_str()))
                .collect();
            if !usable(&table, texts, diags) {
                continue;
            }
            let mut first_bad = true;
            let index = out.tables.len();
            out.tables.push(RawTable {
                span: table.span.clone(),
                title: e.name.clone(),
                description: e.description.clone(),
                steps: e.steps.clone(),
                columns: table.columns.clone(),
            });
            for (row, at) in &table.rows {
                let mut c = Copy {
                    table: &table,
                    row,
                    at,
                    bad: vec![],
                };
                let copy = RawExpectation {
                    approval: e.approval,
                    name: c.title(&e.name, &e.span),
                    span: at.clone(),
                    on: e.on.clone(),
                    description: c.lines(&e.description, &e.span),
                    steps: e.steps.iter().map(|s| c.step(s)).collect(),
                    overrides: e
                        .overrides
                        .iter()
                        .map(|(o, s)| (c.text(o, s), s.clone()))
                        .collect(),
                    hands_over: e.hands_over.iter().map(|s| c.step(s)).collect(),
                    hidden: e.hidden,
                    pending: e.pending,
                    tags: e.tags.clone(),
                    examples: None,
                    id: row_id(&e.id, row),
                    row: Some((index, row.clone())),
                };
                // A missing column is the same mistake in every row: say it once.
                if std::mem::take(&mut first_bad) {
                    c.report(diags);
                }
                expanded.push(copy);
            }
        }
        f.expectations = expanded;
    }
    let mut stories = vec![];
    for st in std::mem::take(&mut out.stories) {
        let Some(table) = st.examples.clone() else {
            stories.push(st);
            continue;
        };
        let texts = std::iter::once(st.name.as_str())
            .chain(
                st.narrative
                    .iter()
                    .chain(&st.description)
                    .map(String::as_str),
            )
            .chain(st.scenarios.iter().flat_map(|sc| {
                std::iter::once(sc.name.as_str())
                    .chain(sc.description.iter().map(String::as_str))
                    .chain(sc.steps.iter().map(|s| s.text.as_str()))
            }))
            .collect();
        if !usable(&table, texts, diags) {
            continue;
        }
        let mut first_bad = true;
        for (row, at) in &table.rows {
            let mut c = Copy {
                table: &table,
                row,
                at,
                bad: vec![],
            };
            let name = c.title(&st.name, &st.span);
            let scenarios = st
                .scenarios
                .iter()
                .map(|sc| RawScenario {
                    // A story's lone scenario is named after it, so it follows the story's.
                    name: if sc.name == st.name {
                        name.clone()
                    } else {
                        c.text(&sc.name, &sc.span)
                    },
                    span: if sc.span == st.span {
                        at.clone()
                    } else {
                        sc.span.clone()
                    },
                    description: c.lines(&sc.description, &sc.span),
                    steps: sc.steps.iter().map(|s| c.step(s)).collect(),
                })
                .collect();
            let copy = RawStory {
                approval: st.approval,
                name,
                span: at.clone(),
                on: st.on.clone(),
                narrative: c.lines(&st.narrative, &st.span),
                description: c.lines(&st.description, &st.span),
                scenarios,
                tags: st.tags.clone(),
                examples: None,
                id: row_id(&st.id, row),
            };
            if std::mem::take(&mut first_bad) {
                c.report(diags);
            }
            stories.push(copy);
        }
    }
    out.stories = stories;
}

/// The id of a row's copy: the table's, then the row's values (`CART-12-pro-monthly`).
fn row_id(id: &Option<(String, Span)>, row: &[String]) -> Option<(String, Span)> {
    id.as_ref().map(|(id, span)| {
        let values: Vec<String> = row
            .iter()
            .map(|v| {
                v.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
                    .filter(|w| !w.is_empty())
                    .collect::<Vec<_>>()
                    .join("-")
            })
            .collect();
        (format!("{id}-{}", values.join("-")), span.clone())
    })
}

/// Whether a `Scenario:` comes after line `i` before the next block: the story it is in has
/// scenarios, so the lines before them introduce it.
fn scenario_follows(lines: &[&str], i: usize) -> bool {
    for l in &lines[i + 1..] {
        let l = l.trim();
        if l.starts_with("Scenario:") {
            return true;
        }
        if l.starts_with("Suite:")
            || l.starts_with("Section:")
            || HEADERS.iter().any(|h| l.starts_with(h))
        {
            return false;
        }
    }
    false
}

/// A `#` after the text of a line is part of it: the language has no trailing comments. Where
/// the line names words of the vocabulary any ` #` is a mistake; in an instruction for the
/// reader ("press # to confirm") only one set apart by two spaces, as a comment would be.
fn trailing_comment(span: &Span, rest: &str, instruction: bool) -> Option<Diagnostic> {
    let rest = rest.trim();
    let found = if instruction {
        rest.contains("  #") || rest.contains("\t#")
    } else {
        rest.contains(" #") || rest.contains("\t#")
    };
    found.then(|| {
        Diagnostic::warning("trailing-comment", "the `#` and what follows it are part of this line")
            .at(span, "")
            .help("a `#` only starts a comment at the start of a line: move the note to a line of its own")
    })
}

/// Free text before the first step is a description, so a misspelt first step would vanish
/// into it silently. Flag lines that start with something close to a step keyword.
/// The help for a line whose value isn't one it can have: when a `#` follows the value, the
/// likely cause is a trailing comment, which the language doesn't have.
fn value_help(rest: &str, otherwise: &str) -> String {
    if rest.contains('#') {
        "a `#` only starts a comment at the start of a line: move the note to a line of its own"
            .to_string()
    } else {
        otherwise.to_string()
    }
}

fn near_keyword(span: &Span, line: &str) -> Option<Diagnostic> {
    let word = line.split_whitespace().next()?;
    // A wrapped line ("the plan.") continues a sentence; only a capitalised word could be a
    // misspelt keyword.
    if !word.starts_with(|c: char| c.is_uppercase()) {
        return None;
    }
    let common = [
        "The", "This", "That", "Than", "They", "There", "Gives", "Wen",
    ];
    if common.contains(&word) || step_keyword(line).is_some() {
        return None;
    }
    let k = expectation_model::text::closest(word, ["Given", "When", "Then"])?;
    Some(
        Diagnostic::warning(
            "maybe-step",
            format!("this reads as description text; did you mean `{k}`?"),
        )
        .at(span, "")
        .help("descriptions are the free text before the first step"),
    )
}

fn unexpected(span: &Span, line: &str) -> Diagnostic {
    let word = line.split_whitespace().next().unwrap_or("");
    let d =
        Diagnostic::error("syntax", "expected a step (Given, When, Then, And or But)").at(span, "");
    match expectation_model::text::closest(word, ["Given", "When", "Then", "And", "But"]) {
        Some(k) if k != word => d.help(format!("did you mean `{k}`?")),
        _ => d,
    }
}
