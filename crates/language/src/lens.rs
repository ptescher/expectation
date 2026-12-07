//! Platforms: one suite for several systems that do the same thing differently.
//!
//! A suite declares its platforms (`Platform: desktop | iOS`, the first the default). Everything
//! written plainly is about every platform. Where one differs it says so:
//!
//! ```text
//! Event: the user unlocks the door
//!   Say: press UNLOCK, then CONFIRM
//!   Say[iOS]: tap UNLOCK, then CONFIRM
//!
//! Phrase: the app is open on a new account     # desktop (the default)
//!   Given the tool is pan
//! Phrase[iOS]: the app is open on a new account
//!   Given the user is signed in
//!
//! Feature: Measuring
//!   On: desktop                       # this one is not about iOS at all
//! ```
//!
//! A `Platform group: mobile = iOS | android` names several platforms at once: `On: mobile`,
//! `Say[mobile]:`. A line tagged for a platform itself beats one tagged for a group it is in.
//!
//! [`apply`] reads the suite *for one platform*: variants for it replace the plain lines they
//! differ from, other platforms' variants are dropped, and what is `On:` elsewhere is left out.
//! Everything after (resolving, checking, planning, running, docs) sees an ordinary suite.

use crate::parse::{RawFile, Variant};
use expectation_model::{Diagnostic, Span};

/// Apply `want` (a platform name, or `None` for the default) to `files`. Returns the declared
/// platforms and the one the suite is now read for (`None` when it declares none).
pub fn apply(
    files: &mut [RawFile],
    want: Option<&str>,
    diags: &mut Vec<Diagnostic>,
) -> (Vec<String>, Option<String>) {
    let mut platforms: Vec<String> = vec![];
    for (p, _) in files.iter().flat_map(|f| &f.platforms) {
        if !platforms.contains(p) {
            platforms.push(p.clone());
        }
    }
    let list = platforms.join(", ");
    // Groups: each name once, not a platform's, of platforms the suite has.
    let mut groups: Vec<(String, Vec<String>)> = vec![];
    for g in files.iter().flat_map(|f| &f.platform_groups) {
        if platforms.contains(&g.name) || groups.iter().any(|(n, _)| *n == g.name) {
            diags.push(
                Diagnostic::error(
                    "unknown-platform",
                    format!("`{}` already names a platform or group", g.name),
                )
                .at(&g.span, ""),
            );
            continue;
        }
        let unknown: Vec<&String> = g
            .members
            .iter()
            .filter(|m| !platforms.contains(m))
            .collect();
        if g.members.is_empty() || !unknown.is_empty() {
            diags.push(
                Diagnostic::error(
                    "unknown-platform",
                    match unknown.first() {
                        Some(m) => format!("no platform called `{m}`"),
                        None => format!("the group `{}` has no platforms", g.name),
                    },
                )
                .at(&g.span, "")
                .help(format!("the platforms are {list}")),
            );
            continue;
        }
        groups.push((g.name.clone(), g.members.clone()));
    }
    let known = |name: &str, span: &Span, tag: bool, diags: &mut Vec<Diagnostic>| -> bool {
        if groups.iter().any(|(g, _)| g == name) {
            return true;
        }
        if platforms.is_empty() {
            diags.push(
                Diagnostic::error(
                    "unknown-platform",
                    format!("`{name}` is a platform, but the suite declares none"),
                )
                .at(span, "")
                .help("declare them in a Vocabulary block: `Platform: desktop | iOS`"),
            );
            false
        } else if !platforms.iter().any(|p| p == name) {
            diags.push(
                Diagnostic::error("unknown-platform", format!("no platform called `{name}`"))
                    .at(span, "")
                    .help(if groups.is_empty() {
                        format!("the platforms are {list}")
                    } else {
                        let names: Vec<&str> = groups.iter().map(|(g, _)| g.as_str()).collect();
                        format!("the platforms are {list}; the groups {}", names.join(", "))
                    }),
            );
            false
        } else if tag && name == platforms[0] {
            diags.push(
                Diagnostic::error(
                    "default-platform",
                    format!("`{name}` is the default platform: write its lines plainly"),
                )
                .at(span, "")
                .help("a tag is for the platforms that differ from the default"),
            );
            false
        } else {
            true
        }
    };

    // Every name used must be declared, whichever platform this is.
    for f in files.iter() {
        let mut names: Vec<(&str, &Span, bool)> = vec![];
        let ons =
            f.on.iter()
                .chain(f.features.iter().filter_map(|x| x.on.as_ref()))
                .chain(
                    f.features
                        .iter()
                        .flat_map(|x| x.expectations.iter().filter_map(|e| e.on.as_ref())),
                )
                .chain(f.stories.iter().filter_map(|x| x.on.as_ref()));
        for on in ons {
            names.extend(on.iter().map(|(p, s)| (p.as_str(), s, false)));
        }
        let variants = |v: &[Variant]| {
            v.iter()
                .map(|v| (v.platform.clone(), v.span.clone()))
                .collect::<Vec<_>>()
        };
        let mut tagged: Vec<(String, Span)> = vec![];
        for d in f.states.iter().chain(&f.events) {
            tagged.extend(variants(&d.variants));
        }
        for p in &f.phrases {
            tagged.extend(variants(&p.variants));
            tagged.extend(p.platform.iter().cloned());
        }
        for (name, span, tag) in names
            .into_iter()
            .chain(tagged.iter().map(|(p, s)| (p.as_str(), s, true)))
        {
            known(name, span, tag, diags);
        }
    }

    if platforms.is_empty() {
        if let Some(want) = want {
            diags.push(Diagnostic::error(
                "unknown-platform",
                format!("no platforms are declared, so there is no `{want}`"),
            ));
        }
        return (platforms, None);
    }
    let current = match want {
        Some(w) if platforms.iter().any(|p| p == w) => w.to_string(),
        Some(w) => {
            diags.push(
                Diagnostic::error("unknown-platform", format!("no platform called `{w}`"))
                    .help(format!("the platforms are {list}")),
            );
            platforms[0].clone()
        }
        None => platforms[0].clone(),
    };
    let other = current != platforms[0];
    // How nearly a tag is about this platform: 2 it is (but the default's lines are plain), 1
    // a group it is in, 0 not at all.
    let rank = |tag: &str| -> u8 {
        if tag == current {
            if other { 2 } else { 0 }
        } else if groups.iter().any(|(g, m)| g == tag && m.contains(&current)) {
            1
        } else {
            0
        }
    };
    let covers = |name: &str| name == current || rank(name) == 1;
    let here = |on: &Option<Vec<(String, Span)>>| {
        on.as_ref()
            .is_none_or(|on| on.iter().any(|(p, _)| covers(p)))
    };
    // The variant for this platform: its own, else its group's; the last written of those.
    let pick = |vs: &[Variant], shows: bool| -> Option<(String, Span)> {
        let best = vs
            .iter()
            .filter(|v| v.shows == shows)
            .map(|v| rank(&v.platform))
            .max()
            .filter(|r| *r > 0)?;
        vs.iter()
            .rev()
            .find(|v| v.shows == shows && rank(&v.platform) == best)
            .map(|v| (v.text.clone(), v.span.clone()))
    };

    // Phrases: the platform's own version replaces its group's, which replaces the plain one.
    let mut best: Vec<(String, u8)> = vec![];
    for p in files.iter().flat_map(|f| &f.phrases) {
        let r = p.platform.as_ref().map_or(0, |(t, _)| rank(t));
        match best.iter_mut().find(|(n, _)| *n == p.name) {
            Some((_, b)) => *b = (*b).max(r),
            None => best.push((p.name.clone(), r)),
        }
    }
    let best_of = |name: &str| best.iter().find(|(n, _)| n == name).map_or(0, |b| b.1);
    // A section is a directory: an `On:` under its `Section:` is about every file in it.
    let left_out: Vec<String> = files
        .iter()
        .filter(|f| f.on.is_some() && !here(&f.on))
        .map(|f| f.dir.clone())
        .collect();
    let skipped = |dir: &str| {
        left_out
            .iter()
            .any(|d| d.is_empty() || dir == d || dir.starts_with(&format!("{d}/")))
    };
    let mut left_out_names: Vec<String> = vec![];
    for f in files.iter_mut() {
        if let Some(sec) = &mut f.section {
            if let Some(l) = pick(&sec.launch_variants, false) {
                sec.launch = Some(l);
            }
            sec.launch_variants.clear();
        }
        f.phrases.retain(|p| {
            let r = p.platform.as_ref().map_or(0, |(t, _)| rank(t));
            (p.platform.is_none() || r > 0) && r == best_of(&p.name)
        });
        for p in &mut f.phrases {
            if let Some(say) = pick(&p.variants, false) {
                p.say = Some(say);
            }
            p.variants.clear();
        }
        for d in f.states.iter_mut().chain(f.events.iter_mut()) {
            if let Some(say) = pick(&d.variants, false) {
                d.say = Some(say);
            }
            // A state's `Shows:` lines for this platform replace all of its plain ones.
            let best = d
                .variants
                .iter()
                .filter(|v| v.shows)
                .map(|v| rank(&v.platform))
                .max()
                .unwrap_or(0);
            if best > 0 {
                d.shows = d
                    .variants
                    .iter()
                    .filter(|v| v.shows && rank(&v.platform) == best)
                    .map(|v| (v.text.clone(), v.span.clone()))
                    .collect();
            }
            d.variants.clear();
        }
        // `On:` leaves things out.
        if skipped(&f.dir) {
            left_out_names.extend(
                f.features
                    .iter()
                    .flat_map(|x| &x.expectations)
                    .map(|e| e.name.clone()),
            );
            f.features.clear();
            f.stories.clear();
        }
        f.features.retain(|x| {
            here(&x.on) || {
                left_out_names.extend(x.expectations.iter().map(|e| e.name.clone()));
                false
            }
        });
        for x in &mut f.features {
            x.expectations.retain(|e| {
                here(&e.on) || {
                    left_out_names.push(e.name.clone());
                    false
                }
            });
        }
        f.stories.retain(|x| here(&x.on));
    }
    // An exception to an expectation that isn't on this platform has nothing to override.
    for e in files
        .iter_mut()
        .flat_map(|f| &mut f.features)
        .flat_map(|x| &mut x.expectations)
    {
        e.overrides
            .retain(|(name, _)| !left_out_names.contains(name));
    }
    (platforms, Some(current))
}
