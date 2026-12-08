//! The state map: the states the system can get into from each section's setup, and the
//! actions that move it from one to another. Where the flow DAG is about expectations (which
//! leads to which), this is about the app: its screens and modes, and how you get around them.
//!
//! The search is the flow DAG's (breadth first from every root, taking every transition that
//! can apply), but it keeps every move between states, loops and all, instead of only the
//! shortest. States are told apart by a few states of the vocabulary, `by`: a screen, a mode,
//! the kettle's phase. Everything else (a dial's exact reading, a counter) is folded in, so
//! the map has one node per screen and not one per number on it. Without a choice, it's
//! every enumerated state.

use crate::flow::{Limits, Route, companions, in_scope};
use crate::precedence::Precedence;
use crate::semantics::{perform_among, settle};
use expectation_model::{
    Condition, ExpId, Expectation, Section, SectionId, Suite, Trigger, VarId, VarKind,
};
use std::collections::HashMap;
use std::fmt::Write;

/// One state of the map: what the `by` states are in it.
#[derive(Clone, Debug)]
pub struct MapState {
    /// Only the `by` states; one it doesn't mention can be anything here.
    pub cond: Condition,
    /// The fewest moves from a start.
    pub level: u32,
    /// A section's setup or a story's arranged start is in it, and no other one leads to it.
    pub start: bool,
    /// The sections whose setup (or a story's arranged start in them) is this state.
    pub starts: Vec<SectionId>,
}

/// Doing `action` in state `from` leaves the system in state `to`, by way of `fired`.
#[derive(Clone, Debug)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub action: Trigger,
    /// The transitions that fire, in the order they were found.
    pub fired: Vec<ExpId>,
    /// It hands over to another program or setup (`Hands over to:`): the state it leaves is
    /// where that one starts, not a change to this one.
    pub hands_over: bool,
    /// Not an action of the app but a section's setup (`Follows:`) that no expectations get to:
    /// what its Background says to do, from the setup it follows, to get here.
    pub setup: Option<SectionId>,
}

impl Move {
    /// It changes something, but nothing the map tells states apart by.
    pub fn stays(&self) -> bool {
        self.from == self.to
    }
}

#[derive(Clone, Debug, Default)]
pub struct StateMap {
    /// The states its states are told apart by, in declaration order.
    pub by: Vec<VarId>,
    pub states: Vec<MapState>,
    pub moves: Vec<Move>,
    /// The search hit its limits, so there may be states it didn't get to.
    pub truncated: bool,
}

/// The states a map tells apart when nobody says: every enumerated one. Numbers would give a
/// state per reading.
pub fn default_by(suite: &Suite) -> Vec<VarId> {
    suite
        .vocabulary
        .variables
        .iter()
        .filter(|v| matches!(v.kind, VarKind::Enum(_)))
        .map(|v| v.id)
        .collect()
}

/// The map of `suite`, telling states apart by `by` (or [`default_by`] when it's empty).
pub fn explore(suite: &Suite, prec: &Precedence, by: &[VarId], limits: Limits) -> StateMap {
    let mut by: Vec<VarId> = if by.is_empty() {
        default_by(suite)
    } else {
        by.to_vec()
    };
    by.sort();
    by.dedup();
    let mut map = StateMap {
        by: by.clone(),
        ..StateMap::default()
    };
    let mut nodes: HashMap<Condition, usize> = HashMap::new();
    let mut node = |map: &mut StateMap, c: &Condition, level: u32, start: bool| -> usize {
        let key = c.restrict(by.iter().copied());
        let i = *nodes.entry(key.clone()).or_insert_with(|| {
            map.states.push(MapState {
                cond: key,
                level,
                start,
                starts: vec![],
            });
            map.states.len() - 1
        });
        let s = &mut map.states[i];
        s.level = s.level.min(level);
        s.start |= start;
        i
    };
    let mut moves: HashMap<(usize, usize, Trigger, Option<SectionId>), usize> = HashMap::new();

    // (full state, its section, level)
    let mut queue: Vec<(Condition, SectionId, u32)> = vec![];
    let mut seen: HashMap<(Condition, SectionId), ()> = HashMap::new();
    let mut scopes: HashMap<SectionId, Vec<bool>> = HashMap::new();
    let roots: Vec<(Condition, SectionId)> = crate::roots(suite)
        .into_iter()
        .map(|(r, s)| (settle(suite, prec, &r, &[]).0, s))
        .collect();
    for (cond, section) in roots.iter().cloned() {
        scopes
            .entry(section)
            .or_insert_with(|| in_scope(suite, section));
        if !cond.is_satisfiable() || seen.contains_key(&(cond.clone(), section)) {
            continue;
        }
        let n = node(&mut map, &cond, 0, true);
        if !map.states[n].starts.contains(&section) {
            map.states[n].starts.push(section);
        }
        seen.insert((cond.clone(), section), ());
        queue.push((cond, section, 0));
    }

    let transitions: Vec<&Expectation> = suite.transitions().collect();
    let companions = companions(&transitions);
    // The sections that follow a setup, and the route the expectations take there, if any.
    let follows: Vec<(&Section, Option<Route>)> = suite
        .sections
        .iter()
        .filter(|s| s.follows.is_some())
        .map(|s| (s, crate::section_route(suite, prec, s, limits)))
        .collect();
    // Per section, the transitions in its scope, found once: a large suite's section has a
    // few of its many.
    let mut in_reach: HashMap<SectionId, std::rc::Rc<Vec<usize>>> = HashMap::new();
    let mut i = 0;
    while i < queue.len() {
        let (cond, section, level) = queue[i].clone();
        let scope = &scopes[&section];
        let reach = in_reach
            .entry(section)
            .or_insert_with(|| {
                std::rc::Rc::new(
                    (0..transitions.len())
                        .filter(|&t| scope[transitions[t].id.0 as usize])
                        .collect(),
                )
            })
            .clone();
        let from = node(&mut map, &cond, level, false);
        for &t in reach.iter() {
            let e = transitions[t];
            if !cond.overlaps(&e.given) {
                continue;
            }
            let pre = cond.and(&e.given);
            let mut out = perform_among(
                suite,
                prec,
                &pre,
                &e.trigger,
                companions[t].iter().map(|&c| transitions[c]),
            );
            // After a hand-over the map is in the new program's setup, not in this one's state.
            if let Some(setup) = out
                .handed_over
                .and_then(|h| suite.exp(h).hands_over.as_ref())
            {
                out.after = settle(suite, prec, setup, &out.fired).0;
            }
            if !out.fired.contains(&e.id) || !out.after.is_satisfiable() {
                continue;
            }
            let to = node(&mut map, &out.after, level + 1, false);
            let m = *moves
                .entry((from, to, e.trigger.clone(), None))
                .or_insert_with(|| {
                    map.moves.push(Move {
                        from,
                        to,
                        action: e.trigger.clone(),
                        fired: vec![],
                        hands_over: false,
                        setup: None,
                    });
                    map.moves.len() - 1
                });
            for f in out.fired.iter().filter(|f| scope[f.0 as usize]) {
                if !map.moves[m].fired.contains(f) {
                    map.moves[m].fired.push(*f);
                }
            }
            // A hand-over goes on in the section that starts there, if one does.
            let section = match out.handed_over {
                Some(_) => {
                    map.moves[m].hands_over = true;
                    roots
                        .iter()
                        .find(|(c, _)| *c == out.after)
                        .map(|&(_, s)| s)
                        .unwrap_or(section)
                }
                None => section,
            };
            if seen.contains_key(&(out.after.clone(), section)) {
                continue;
            }
            if level + 1 > limits.depth || queue.len() >= limits.states {
                map.truncated = true;
                continue;
            }
            seen.insert((out.after.clone(), section), ());
            queue.push((out.after, section, level + 1));
        }
        // The sections whose setup follows this state. Where the expectations get there, the
        // route's own moves do; otherwise one move, named by the section, for its Background.
        for (s, route) in &follows {
            if !s.follows.as_ref().is_some_and(|f| cond.implies(f)) {
                continue;
            }
            let after = settle(suite, prec, &s.start, &[]).0;
            if !after.is_satisfiable() {
                continue;
            }
            let to = node(&mut map, &after, level + 1, false);
            // (from, to, action, what fires) for each move on the way.
            let mut walked: Vec<(usize, usize, Trigger, Vec<ExpId>)> = vec![];
            match route {
                // Each step from the state the last one left, if the route works from here.
                Some(r) => {
                    let (mut at, mut at_node) = (cond.clone(), from);
                    for (k, &id) in r.steps.iter().enumerate() {
                        let Some(t) = transitions.iter().position(|e| e.id == id) else {
                            break;
                        };
                        let e = transitions[t];
                        if !at.implies(&e.given) {
                            break;
                        }
                        let candidates = companions[t].iter().map(|&c| transitions[c]);
                        let out = perform_among(suite, prec, &at, &e.trigger, candidates);
                        if !out.fired.contains(&id) || !out.after.is_satisfiable() {
                            break;
                        }
                        let last = k + 1 == r.steps.len();
                        let next = if last {
                            to
                        } else {
                            node(&mut map, &out.after, level + 1 + k as u32, false)
                        };
                        walked.push((at_node, next, e.trigger.clone(), out.fired));
                        (at, at_node) = (out.after, next);
                    }
                    if walked.len() < r.steps.len() {
                        continue;
                    }
                }
                None => walked.push((from, to, Trigger::default(), vec![])),
            }
            let setup = route.is_none().then_some(s.id);
            for (a, b, action, fired) in walked {
                let m = *moves
                    .entry((a, b, action.clone(), setup))
                    .or_insert_with(|| {
                        map.moves.push(Move {
                            from: a,
                            to: b,
                            action,
                            fired: vec![],
                            hands_over: false,
                            setup,
                        });
                        map.moves.len() - 1
                    });
                for f in fired {
                    if !map.moves[m].fired.contains(&f) {
                        map.moves[m].fired.push(f);
                    }
                }
            }
            if seen.contains_key(&(after.clone(), s.id)) {
                continue;
            }
            if level + 1 > limits.depth || queue.len() >= limits.states {
                map.truncated = true;
                continue;
            }
            seen.insert((after.clone(), s.id), ());
            scopes.entry(s.id).or_insert_with(|| in_scope(suite, s.id));
            queue.push((after, s.id, level + 1));
        }
        i += 1;
    }
    prune_starts(&mut map);
    relevel(&mut map);
    map
}

/// A setup that another one leads to (a section's setup is a few clicks from its parent's, the
/// sim's is a LAUNCH from the launcher's) is reached, not a start. Of setups that lead to each
/// other, the first stays.
fn prune_starts(map: &mut StateMap) {
    let starts: Vec<usize> = (0..map.states.len())
        .filter(|&i| map.states[i].start)
        .collect();
    let mut from: Vec<Vec<usize>> = vec![vec![]; map.states.len()];
    for m in &map.moves {
        from[m.from].push(m.to);
    }
    let reach: Vec<Vec<bool>> = starts
        .iter()
        .map(|&s| {
            let mut seen = vec![false; map.states.len()];
            let mut stack = vec![s];
            seen[s] = true;
            while let Some(i) = stack.pop() {
                for &j in &from[i] {
                    if !seen[j] {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
            seen
        })
        .collect();
    for (a, &r) in starts.iter().enumerate() {
        let led = starts
            .iter()
            .enumerate()
            .any(|(b, &other)| b != a && reach[b][r] && (!reach[a][other] || other < r));
        if led {
            map.states[r].start = false;
        }
    }
}

/// Levels again, as the fewest moves from a start now that some setups are reached instead.
fn relevel(map: &mut StateMap) {
    let mut level: Vec<Option<u32>> = map.states.iter().map(|s| s.start.then_some(0)).collect();
    let mut queue: Vec<usize> = (0..level.len()).filter(|&i| level[i].is_some()).collect();
    // Each state's moves, found once: scanning every move for every state is quadratic, and a
    // large suite's map has hundreds of thousands of both.
    let mut out_of: Vec<Vec<usize>> = vec![vec![]; map.states.len()];
    for m in &map.moves {
        out_of[m.from].push(m.to);
    }
    let mut at = 0;
    while at < queue.len() {
        let from = queue[at];
        at += 1;
        for &to in &out_of[from] {
            if level[to].is_none() {
                level[to] = Some(level[from].unwrap() + 1);
                queue.push(to);
            }
        }
    }
    for (s, l) in map.states.iter_mut().zip(level) {
        if let Some(l) = l {
            s.level = l;
        }
    }
}

/// A move from a start of the map: the start arranged with the rule's Given (`before`), the
/// rule that fires, and the state after.
#[derive(Clone, Debug)]
pub struct FirstMove {
    pub section: SectionId,
    pub before: Condition,
    pub rule: ExpId,
    pub after: Condition,
}

/// Every move one step from a start of the map: from each section's setup and each story's
/// arranged start, every transition that can fire there. What a test needs to visit each state
/// a move from the start.
pub fn first_moves(suite: &Suite, prec: &Precedence) -> Vec<FirstMove> {
    let transitions: Vec<&Expectation> = suite.transitions().collect();
    let companions = companions(&transitions);
    let mut scopes: HashMap<SectionId, Vec<bool>> = HashMap::new();
    let mut seen: HashMap<(Condition, SectionId), ()> = HashMap::new();
    let mut out = vec![];
    for (root, section) in crate::roots(suite) {
        let scope = scopes
            .entry(section)
            .or_insert_with(|| in_scope(suite, section));
        let (cond, _) = settle(suite, prec, &root, &[]);
        if !cond.is_satisfiable() || seen.insert((cond.clone(), section), ()).is_some() {
            continue;
        }
        for (t, e) in transitions.iter().enumerate() {
            if !scope[e.id.0 as usize] || !cond.overlaps(&e.given) {
                continue;
            }
            let pre = cond.and(&e.given);
            let o = perform_among(
                suite,
                prec,
                &pre,
                &e.trigger,
                companions[t].iter().map(|&c| transitions[c]),
            );
            if o.fired.contains(&e.id) && o.after.is_satisfiable() {
                out.push(FirstMove {
                    section,
                    before: pre,
                    rule: e.id,
                    after: o.after,
                });
            }
        }
    }
    out
}

impl StateMap {
    /// The part of the map that starts from `section`'s setup: the states it starts in and
    /// every state a move leads to from them, whichever section that is in. A large suite's
    /// state map is shown a section at a time.
    pub fn from_section(&self, section: SectionId) -> StateMap {
        // Breadth first, so each state's level is its fewest moves from this section's start.
        let mut level: Vec<Option<u32>> = vec![None; self.states.len()];
        let mut queue: std::collections::VecDeque<usize> = (0..self.states.len())
            .filter(|&i| self.states[i].starts.contains(&section))
            .collect();
        for &i in &queue {
            level[i] = Some(0);
        }
        let mut out_of: Vec<Vec<usize>> = vec![vec![]; self.states.len()];
        for m in &self.moves {
            out_of[m.from].push(m.to);
        }
        while let Some(i) = queue.pop_front() {
            let next = level[i].map(|l| l + 1);
            for &to in &out_of[i] {
                if level[to].is_none() {
                    level[to] = next;
                    queue.push_back(to);
                }
            }
        }
        let keep: Vec<bool> = level.iter().map(Option::is_some).collect();
        let mut index = vec![usize::MAX; self.states.len()];
        let mut states = vec![];
        for (i, st) in self.states.iter().enumerate().filter(|(i, _)| keep[*i]) {
            index[i] = states.len();
            let own = st.starts.contains(&section);
            states.push(MapState {
                cond: st.cond.clone(),
                level: level[i].unwrap_or(st.level),
                start: own,
                starts: if own { vec![section] } else { vec![] },
            });
        }
        let moves = self
            .moves
            .iter()
            .filter(|m| keep[m.from] && keep[m.to])
            .map(|m| Move {
                from: index[m.from],
                to: index[m.to],
                ..m.clone()
            })
            .collect();
        StateMap {
            by: self.by.clone(),
            states,
            moves,
            truncated: self.truncated,
        }
    }

    /// The map's state that a full state `c` (a test step's, say) is in: the one that says
    /// exactly what `c` does about the `by` states, or else the most specific one that holds.
    pub fn locate(&self, c: &Condition) -> Option<usize> {
        let key = c.restrict(self.by.iter().copied());
        if let Some(i) = self.states.iter().position(|s| s.cond == key) {
            return Some(i);
        }
        (0..self.states.len())
            .filter(|&i| key.is_satisfiable() && key.implies(&self.states[i].cond))
            .max_by_key(|&i| (self.states[i].cond.vars().count(), std::cmp::Reverse(i)))
    }

    /// [`StateMap::locate`] for many states at once: the exact matches are looked up in an index
    /// built once, instead of a scan of every state for each.
    pub fn locator(&self) -> impl Fn(&Condition) -> Option<usize> + '_ {
        let mut exact: std::collections::HashMap<&Condition, usize> = Default::default();
        for (i, s) in self.states.iter().enumerate() {
            exact.entry(&s.cond).or_insert(i);
        }
        move |c: &Condition| {
            let key = c.restrict(self.by.iter().copied());
            if let Some(&i) = exact.get(&key) {
                return Some(i);
            }
            self.locate(c)
        }
    }

    /// State `i` as facts, one per `by` state it pins down: "the kettle is heating".
    pub fn facts(&self, suite: &Suite, i: usize) -> Vec<String> {
        suite.vocabulary.facts(&self.states[i].cond)
    }

    /// Short names for each state's values only ("heating · off"), for a compact label.
    pub fn label(&self, suite: &Suite, i: usize) -> String {
        let c = &self.states[i].cond;
        if c.is_unconstrained() {
            return "anything".into();
        }
        c.iter()
            .map(|(v, k)| {
                let p = suite.vocabulary.var(v).predicate(k);
                ["is ", "are ", "has ", "have "]
                    .iter()
                    .find_map(|w| p.strip_prefix(w))
                    .unwrap_or(&p)
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// What doing `m` is called: the action, or for a setup the name of the section it starts.
    pub fn describe_move(&self, suite: &Suite, m: &Move) -> String {
        match m.setup {
            Some(s) => suite.section(s).name.clone(),
            None => suite.describe_trigger(&m.action),
        }
    }

    pub fn moves_from(&self, i: usize) -> impl Iterator<Item = &Move> {
        self.moves.iter().filter(move |m| m.from == i)
    }

    pub fn moves_into(&self, i: usize) -> impl Iterator<Item = &Move> {
        self.moves.iter().filter(move |m| m.to == i && m.from != i)
    }
}

fn quoted(s: &str) -> String {
    s.replace('"', "#quot;").replace(':', "#58;")
}

/// The map as a Mermaid state diagram, which GitHub renders in Markdown.
pub fn mermaid(suite: &Suite, map: &StateMap) -> String {
    let mut s = String::from("stateDiagram-v2\n  direction LR\n");
    for i in 0..map.states.len() {
        let _ = writeln!(s, "  s{i} : {}", quoted(&map.facts(suite, i).join("<br/>")));
    }
    for (i, st) in map.states.iter().enumerate() {
        if st.start {
            let _ = writeln!(s, "  [*] --> s{i}");
        }
    }
    for m in &map.moves {
        let _ = writeln!(
            s,
            "  s{} --> s{} : {}",
            m.from,
            m.to,
            quoted(&map.describe_move(suite, m))
        );
    }
    s
}

/// The map as Graphviz DOT.
pub fn dot(suite: &Suite, map: &StateMap) -> String {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut s =
        String::from("digraph states {\n  rankdir=LR;\n  node [shape=box, style=rounded];\n");
    for (i, st) in map.states.iter().enumerate() {
        let periph = if st.start { ", peripheries=2" } else { "" };
        let _ = writeln!(
            s,
            "  s{i} [label=\"{}\"{periph}];",
            map.facts(suite, i)
                .iter()
                .map(|f| q(f))
                .collect::<Vec<_>>()
                .join("\\n")
        );
    }
    for m in &map.moves {
        let _ = writeln!(
            s,
            "  s{} -> s{} [label=\"{}\"];",
            m.from,
            m.to,
            q(&map.describe_move(suite, m))
        );
    }
    s.push_str("}\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUITE: &str = "
Vocabulary:
  State: the screen is home | settings | about
  State: the volume is 0..10
  Event: the user opens settings
  Event: the user opens about
  Event: the user goes back
  Event: the user turns it up

Background:
  Given the screen is home
  And the volume is 0

Feature: Navigation
  Expectation: Settings opens from home
    Given the screen is home
    When the user opens settings
    Then the screen is settings

  Expectation: About opens from settings
    Given the screen is settings
    When the user opens about
    Then the screen is about

  Expectation: Back from about goes to settings
    Given the screen is about
    When the user goes back
    Then the screen is settings

  Expectation: Back from settings goes home
    Given the screen is settings
    When the user goes back
    Then the screen is home

  Expectation: Turning it up in settings
    Given the screen is settings
    And the volume is below 10
    When the user turns it up
    Then the volume goes up by 1
";

    fn suite() -> Suite {
        let l = expectation_language::load_sources("t", &[("t.expect", SUITE)]);
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        l.suite
    }

    #[test]
    fn one_state_per_screen_with_every_way_between() {
        let s = suite();
        let a = crate::analyze(&s);
        let map = explore(&s, &a.precedence, &[], Limits::default());
        // The volume is a number, so it's folded in: three screens, not one per volume.
        assert_eq!(map.states.len(), 3, "{:?}", map.states);
        let at = |name: &str| (0..3).find(|&i| map.label(&s, i) == name).unwrap();
        let (home, settings, about) = (at("home"), at("settings"), at("about"));
        assert!(map.states[home].start && !map.states[about].start);
        assert_eq!(map.states[about].level, 2);
        let has = |a: usize, b: usize| map.moves.iter().any(|m| m.from == a && m.to == b);
        assert!(
            has(home, settings)
                && has(settings, about)
                && has(about, settings)
                && has(settings, home)
        );
        assert!(!has(home, about));
        // Turning it up changes the volume, which the map doesn't tell apart: it stays in settings.
        let up = map
            .moves
            .iter()
            .find(|m| s.describe_trigger(&m.action) == "the user turns it up")
            .unwrap();
        assert!(up.stays() && up.from == settings);
        assert_eq!(map.moves_into(settings).count(), 2);
    }

    #[test]
    fn locates_a_full_state_and_exports() {
        let s = suite();
        let a = crate::analyze(&s);
        let map = explore(&s, &a.precedence, &[], Limits::default());
        let settings = map
            .locate(&s.background.overlay(&s.expectations[1].given))
            .unwrap();
        assert_eq!(map.label(&s, settings), "settings");
        let m = mermaid(&s, &map);
        assert!(
            m.starts_with("stateDiagram-v2")
                && m.contains("[*] --> s0")
                && m.contains("the user goes back")
        );
        assert!(dot(&s, &map).contains("peripheries=2"));
    }

    #[test]
    fn by_picks_what_tells_states_apart() {
        let s = suite();
        let a = crate::analyze(&s);
        let volume = s.vocabulary.find_var("the volume").unwrap().id;
        let map = explore(&s, &a.precedence, &[volume], Limits::default());
        // 0..10 in settings, and the volume never changes anywhere else.
        assert_eq!(map.states.len(), 11);
        assert!(
            map.states
                .iter()
                .all(|st| st.cond.vars().all(|v| v == volume))
        );
    }

    const LAUNCHER: &str = "
Section: Launcher
  Opens the app.
Background:
  Given the launcher is idle
Feature: Launching
  Expectation: Launch starts the app
    Given the launcher is idle
    When the user launches
    Then the launcher is running
    Hands over to: the app has just started
";

    const APP: &str = "
Section: App
  The app itself.
Background:
  Given the app has just started
Feature: Navigation
  Expectation: Settings opens from home
    Given the screen is home
    When the user opens settings
    Then the screen is settings
";

    const VOCAB: &str = "
Suite: Two programs
Vocabulary:
  State: the launcher is idle | running
  State: the screen is home | settings
  Event: the user launches
  Event: the user opens settings
  Phrase: the app has just started
    Given the screen is home
";

    #[test]
    fn a_hand_over_is_reached_and_not_a_start() {
        let l = expectation_language::load_sources(
            "t",
            &[
                ("root.expect", VOCAB),
                ("01-launcher/l.expect", LAUNCHER),
                ("02-app/a.expect", APP),
            ],
        );
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = l.suite;
        let a = crate::analyze(&s);
        let map = explore(&s, &a.precedence, &[], Limits::default());
        let at = |name: &str| {
            (0..map.states.len())
                .find(|&i| map.label(&s, i) == name)
                .unwrap()
        };
        let (idle, home, settings) = (at("idle"), at("home"), at("settings"));
        // The launcher is the only start; the app's own start is one launch away.
        assert_eq!(map.states.iter().filter(|st| st.start).count(), 1);
        assert!(map.states[idle].start && !map.states[home].start);
        assert_eq!(
            (
                map.states[idle].level,
                map.states[home].level,
                map.states[settings].level
            ),
            (0, 1, 2)
        );
        let launch = map
            .moves
            .iter()
            .find(|m| m.from == idle && m.to == home)
            .unwrap();
        assert!(launch.hands_over);
        // Nothing from the launcher's side is carried into the app.
        assert!(
            map.states[home]
                .cond
                .vars()
                .all(|v| s.vocabulary.var(v).subject.contains("screen"))
        );
    }

    #[test]
    fn a_section_that_follows_a_setup_is_reached_by_its_background() {
        let vocab = "
Suite: Two setups
Vocabulary:
  State: the app is closed | open
  State: the screen is home | settings
  Event: the user opens settings
";
        let closed = "
Section: Closed
  Nothing yet.
Background:
  Given the app is closed
Feature: Closed
  Expectation: Opening settings
    Given the app is closed
    When the user opens settings
    Then the screen is settings
";
        let settings = "
Section: Settings
  The settings.
Background:
  Follows: the app is closed
  Given the app is open
  And the screen is settings
Feature: Settings
  Expectation: Opening again
    Given the screen is settings
    When the user opens settings
    Then the screen is settings
";
        let l = expectation_language::load_sources(
            "t",
            &[
                ("root.expect", vocab),
                ("01-closed/c.expect", closed),
                ("02-settings/s.expect", settings),
            ],
        );
        assert!(!l.has_errors(), "{}", l.render_diagnostics());
        let s = l.suite;
        let a = crate::analyze(&s);
        let map = explore(&s, &a.precedence, &[], Limits::default());
        let starts: Vec<usize> = (0..map.states.len())
            .filter(|&i| map.states[i].start)
            .collect();
        assert_eq!(starts.len(), 1, "{:?}", map.states);
        assert_eq!(map.label(&s, starts[0]), "closed");
        let m = map.moves.iter().find(|m| m.setup.is_some()).unwrap();
        assert_eq!(map.describe_move(&s, m), "Settings");
        assert_eq!(map.label(&s, m.to), "open · settings");
        assert_eq!(map.states[m.to].level, 1);
    }

    #[test]
    fn a_hand_over_is_not_in_the_state_a_story_sees() {
        let l = expectation_language::load_sources(
            "t",
            &[
                ("root.expect", VOCAB),
                ("01-launcher/l.expect", LAUNCHER),
                ("02-app/a.expect", APP),
            ],
        );
        let s = l.suite;
        let a = crate::analyze(&s);
        let launch = s.transitions().find(|e| e.hands_over.is_some()).unwrap();
        let start = crate::roots(&s).into_iter().next().unwrap().0;
        let out = crate::semantics::perform(
            &s,
            &a.precedence,
            &start.and(&launch.given),
            &launch.trigger,
        );
        assert!(out.handed_over.is_some());
        let screen = s.vocabulary.find_var("the screen").unwrap().id;
        assert!(out.after.get(screen).is_none(), "{:?}", out.after);
    }
}
