//! The flow DAG: how far each expectation is from the start, and what leads to it.
//!
//! Starting from the Background (and the state each story arranges), it searches breadth
//! first: in each state, take every transition that can apply and see what state it leaves.
//! An expectation's *level* is the fewest steps before it applies, and its parents are the
//! expectations that take the last step on those shortest routes. Levels only grow along
//! edges, so the result is a DAG even though the system's behaviour loops (start, run dry,
//! reset, start again). Each expectation also gets a shortest *route*, which is a ready-made
//! test for it.

use crate::precedence::Precedence;
use crate::semantics::{perform_among, settle};
use expectation_model::{Condition, EventId, ExpId, Expectation, SectionId, Suite, VarId};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Node {
    Start,
    Exp(ExpId),
}

/// A way to reach an expectation: arrange `start`, then take each transition in `steps`.
#[derive(Clone, Debug)]
pub struct Route {
    pub start: Condition,
    pub steps: Vec<ExpId>,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub depth: u32,
    pub states: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            depth: 24,
            states: 5000,
        }
    }
}

#[derive(Debug, Default)]
pub struct Flow {
    /// Per expectation: the fewest steps from a start before it applies, if it ever does.
    pub level: Vec<Option<u32>>,
    /// (parent, child) edges of the DAG.
    pub edges: BTreeSet<(Node, ExpId)>,
    /// Per expectation: a shortest route to it.
    pub routes: Vec<Option<Route>>,
    pub states: usize,
    /// The search hit its limits somewhere, so "unreachable" isn't conclusive everywhere.
    pub truncated: bool,
    /// Per section: the search of its top-level section hit its limits, so "unreachable" isn't
    /// conclusive there. Each top-level section has limits of its own, so one large section
    /// doesn't stop the others being checked.
    pub cut: Vec<bool>,
    /// Per section: some state the search got to has the setup its `Follows:` names in place.
    pub followed: Vec<bool>,
}

impl Flow {
    pub fn parents(&self, e: ExpId) -> impl Iterator<Item = Node> + '_ {
        self.edges
            .iter()
            .filter(move |(_, c)| *c == e)
            .map(|(p, _)| *p)
    }

    pub fn children(&self, n: Node) -> impl Iterator<Item = ExpId> + '_ {
        self.edges
            .iter()
            .filter(move |(p, _)| *p == n)
            .map(|(_, c)| *c)
    }

    /// Whether the search that would reach `e` stopped at its limits, so not reaching it says
    /// nothing.
    pub fn cut_for(&self, suite: &Suite, e: ExpId) -> bool {
        self.cut
            .get(suite.section_of(e).id.0 as usize)
            .copied()
            .unwrap_or(self.truncated)
    }

    fn record(&mut self, e: ExpId, level: u32, from: Node, route: impl FnOnce() -> Route) {
        let i = e.0 as usize;
        match self.level[i] {
            None => {
                self.level[i] = Some(level);
                self.routes[i] = Some(route());
                self.edges.insert((from, e));
            }
            Some(l) if l == level => {
                self.edges.insert((from, e));
            }
            _ => {}
        }
    }
}

struct State {
    cond: Condition,
    /// The section whose root it grew from: only that part of the suite applies.
    section: SectionId,
    level: u32,
    parent: Option<usize>,
    via: Option<ExpId>,
    /// What to arrange to get here: the root's state plus whatever the route assumed.
    start: Condition,
    /// States some step on the way has changed (assumptions about them can't be arranged up front).
    touched: BTreeSet<VarId>,
}

impl State {
    fn from(&self) -> Node {
        self.via.map_or(Node::Start, Node::Exp)
    }
}

fn steps_to(states: &[State], mut i: usize) -> Vec<ExpId> {
    let mut out = vec![];
    while let (Some(p), Some(v)) = (states[i].parent, states[i].via) {
        out.push(v);
        i = p;
    }
    out.reverse();
    out
}

/// The expectations that apply in a section: everything under the same top-level section, so
/// an app section can use the rest of the app's expectations but not the API's. In the root, everything.
pub fn in_scope(suite: &Suite, section: SectionId) -> Vec<bool> {
    let mut scope = vec![false; suite.expectations.len()];
    let chain = suite.chain(section);
    let top = chain.get(1).unwrap_or(&chain[0]).id;
    for s in suite.subtree(top) {
        for &f in &suite.section(s).features {
            for &e in &suite.feature(f).expectations {
                scope[e.0 as usize] = true;
            }
        }
    }
    scope
}

/// Search from each root state (each section's start, and each story's arranged start),
/// taking only the expectations in scope for the root's section.
pub fn explore(
    suite: &Suite,
    prec: &Precedence,
    roots: &[(Condition, SectionId)],
    limits: Limits,
) -> Flow {
    Explorer::new(suite).explore(prec, roots, limits)
}

/// What every search of a suite shares, worked out once: its transitions, the ones each might
/// set off along with it, and each top-level section's scope. Searching many sections one at a
/// time (as generated tests do, from each section's own start) then costs each search its own
/// area, not the whole suite again.
pub struct Explorer<'a> {
    suite: &'a Suite,
    transitions: Vec<&'a Expectation>,
    companions: Vec<Vec<usize>>,
    /// Per expectation, its index among the transitions, if it is one.
    transition_of: Vec<Option<usize>>,
    /// Per top-level section, the scope of the sections under it.
    scopes: std::cell::RefCell<HashMap<SectionId, std::rc::Rc<Scope>>>,
}

/// The expectations a section's search may take: those of its top-level section's subtree.
struct Scope {
    members: std::collections::HashSet<ExpId>,
    /// Indices into the transitions, in suite order.
    transitions: Vec<usize>,
}

impl Scope {
    fn has(&self, e: ExpId) -> bool {
        self.members.contains(&e)
    }
}

impl<'a> Explorer<'a> {
    pub fn new(suite: &'a Suite) -> Self {
        let transitions: Vec<&Expectation> = suite.transitions().collect();
        let companions = companions(&transitions);
        let mut transition_of = vec![None; suite.expectations.len()];
        for (t, e) in transitions.iter().enumerate() {
            transition_of[e.id.0 as usize] = Some(t);
        }
        Explorer {
            suite,
            transitions,
            companions,
            transition_of,
            scopes: Default::default(),
        }
    }

    /// The scope of `section`, as [`in_scope`] says, from the expectations of its top-level
    /// section's subtree alone.
    fn scope(&self, section: SectionId) -> std::rc::Rc<Scope> {
        let suite = self.suite;
        let chain = suite.chain(section);
        let top = chain.get(1).unwrap_or(&chain[0]).id;
        self.scopes
            .borrow_mut()
            .entry(top)
            .or_insert_with(|| {
                let mut members = std::collections::HashSet::new();
                for s in suite.subtree(top) {
                    for &f in &suite.section(s).features {
                        members.extend(suite.feature(f).expectations.iter().copied());
                    }
                }
                let mut transitions: Vec<usize> = members
                    .iter()
                    .filter_map(|e| self.transition_of[e.0 as usize])
                    .collect();
                transitions.sort_unstable();
                std::rc::Rc::new(Scope {
                    members,
                    transitions,
                })
            })
            .clone()
    }

    /// As [`explore`].
    pub fn explore(
        &self,
        prec: &Precedence,
        roots: &[(Condition, SectionId)],
        limits: Limits,
    ) -> Flow {
        let suite = self.suite;
        let n = suite.expectations.len();
        let followed = vec![false; suite.sections.len()];
        let mut flow = Flow {
            level: vec![None; n],
            routes: vec![None; n],
            followed,
            ..Flow::default()
        };
        let follows: Vec<(usize, &Condition)> = suite
            .sections
            .iter()
            .filter_map(|s| s.follows.as_ref().map(|f| (s.id.0 as usize, f)))
            .collect();
        let mut states: Vec<State> = vec![];
        // By top-level section: two systems can be in the same state (both signed out) and
        // still each have their own way on from there.
        let mut seen: HashMap<(SectionId, Condition), usize> = HashMap::new();
        // How many states each top-level section's search has, and whether it stopped short.
        let mut sizes: HashMap<SectionId, usize> = HashMap::new();
        let mut cut: std::collections::HashSet<SectionId> = Default::default();

        let mut scopes: HashMap<SectionId, std::rc::Rc<Scope>> = HashMap::new();
        for (root, section) in roots {
            let scope = scopes
                .entry(*section)
                .or_insert_with(|| self.scope(*section));
            let (cond, invariants) = settle(suite, prec, root, &[]);
            let top = suite.top_of(*section);
            if !cond.is_satisfiable() || seen.contains_key(&(top, cond.clone())) {
                continue;
            }
            for inv in invariants.into_iter().filter(|e| scope.has(*e)) {
                flow.record(inv, 0, Node::Start, || Route {
                    start: root.clone(),
                    steps: vec![],
                });
            }
            seen.insert((top, cond.clone()), states.len());
            *sizes.entry(top).or_default() += 1;
            let section = *section;
            states.push(State {
                cond,
                section,
                level: 0,
                parent: None,
                via: None,
                start: root.clone(),
                touched: BTreeSet::new(),
            });
        }

        let (transitions, companions) = (&self.transitions, &self.companions);
        let mut i = 0;
        while i < states.len() {
            for &(s, f) in &follows {
                flow.followed[s] |= states[i].cond.implies(f);
            }
            let scope = scopes[&states[i].section].clone();
            // Only the transitions in the state's own scope are tried.
            for &t in &scope.transitions {
                let e = transitions[t];
                let s = &states[i];
                if !s.cond.overlaps(&e.given) {
                    continue;
                }
                // Take the part of this state where `e` applies. Assumptions about states nothing
                // has changed yet can be arranged at the start.
                let pre = s.cond.and(&e.given);
                let out = perform_among(
                    suite,
                    prec,
                    &pre,
                    &e.trigger,
                    companions[t].iter().map(|&c| transitions[c]),
                );
                if !out.fired.contains(&e.id) {
                    continue;
                }
                let assumed = s
                    .cond
                    .unproven(&e.given)
                    .restrict(e.given.vars().filter(|v| !s.touched.contains(v)));
                let start = s.start.and(&assumed);
                let route = || {
                    let mut steps = steps_to(&states, i);
                    steps.push(e.id);
                    Route {
                        start: start.clone(),
                        steps,
                    }
                };
                let (level, from) = (s.level, s.from());
                for &f in &out.fired {
                    flow.record(f, level, from, route);
                }
                if !out.after.is_satisfiable() {
                    continue;
                }
                for &inv in out.invariants.iter().filter(|e| scope.has(**e)) {
                    flow.record(inv, level + 1, Node::Exp(e.id), route);
                }
                let top = suite.top_of(states[i].section);
                let key = (top, out.after);
                if seen.contains_key(&key) {
                    continue;
                }
                let size = sizes.entry(top).or_default();
                if level + 1 > limits.depth || *size >= limits.states {
                    cut.insert(top);
                    continue;
                }
                *size += 1;
                let (_, after) = key;
                let mut touched = states[i].touched.clone();
                touched.extend(e.trigger.changes.vars());
                for &f in &out.fired {
                    touched.extend(suite.exp(f).sets());
                }
                seen.insert((top, after.clone()), states.len());
                let section = states[i].section;
                states.push(State {
                    cond: after,
                    section,
                    level: level + 1,
                    parent: Some(i),
                    via: Some(e.id),
                    start,
                    touched,
                });
            }
            i += 1;
        }
        flow.states = states.len();
        flow.truncated = !cut.is_empty();
        flow.cut = suite
            .sections
            .iter()
            .map(|s| cut.contains(&suite.top_of(s.id)))
            .collect();
        flow
    }
}

/// For each transition, the transitions its own trigger might also set off.
pub(crate) fn companions(transitions: &[&Expectation]) -> Vec<Vec<usize>> {
    // An action only sets off transitions with its own event, so only those are tried.
    let mut by_event: HashMap<Option<EventId>, Vec<usize>> = HashMap::new();
    for (t, e) in transitions.iter().enumerate() {
        by_event.entry(e.trigger.event).or_default().push(t);
    }
    transitions
        .iter()
        .map(|e| {
            by_event[&e.trigger.event]
                .iter()
                .copied()
                .filter(|&c| e.trigger.may_fire(&transitions[c].trigger))
                .collect()
        })
        .collect()
}

/// A short chain of transitions from `from` to a state where `goal` certainly holds, if one
/// is within `limits`. How a section's setup is reached from its parent's.
///
/// It only takes transitions that change something relevant: a state the goal needs changed,
/// or one some relevant transition's Given or trigger needs. Among those it expands first the
/// state with the fewest steps taken plus half the goal states still wrong, so it reaches deep
/// setups (sign in, open a project, pick a tool, start drawing) without trying every other button
/// on the way.
pub fn route_to(
    suite: &Suite,
    prec: &Precedence,
    from: &Condition,
    goal: &Condition,
    limits: Limits,
) -> Option<Route> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    // Relevant: the states the goal needs changed, and whatever the transitions that change
    // them need. A transition that only touches states that are already right can only undo them.
    let (start, _) = settle(suite, prec, from, &[]);
    let mut relevant: BTreeSet<VarId> = goal
        .iter()
        .filter(|(v, g)| !start.get(*v).is_some_and(|x| x.within(g)))
        .map(|(v, _)| v)
        .collect();
    // Followed out from the states that are relevant, by the transitions that set each, so a
    // section's route costs what is relevant to it, not the whole suite.
    let mut chosen: BTreeSet<ExpId> = BTreeSet::new();
    let mut queue: Vec<VarId> = relevant.iter().copied().collect();
    while let Some(v) = queue.pop() {
        for &id in suite.setters_of(v) {
            if chosen.insert(id) {
                let e = suite.exp(id);
                for w in e.given.vars().chain(e.trigger.changes.vars()) {
                    if relevant.insert(w) {
                        queue.push(w);
                    }
                }
            }
        }
    }
    // In declaration order, as the suite lists them.
    let transitions: Vec<&Expectation> = chosen.iter().map(|&id| suite.exp(id)).collect();
    let companions = companions(&transitions);
    let wrong = |c: &Condition| {
        goal.iter()
            .filter(|(v, g)| !c.get(*v).is_some_and(|x| x.within(g)))
            .count() as u32
    };

    // (state, parent, via, steps taken)
    let mut states: Vec<(Condition, Option<usize>, Option<ExpId>, u32)> =
        vec![(start.clone(), None, None, 0)];
    let mut seen: HashMap<Condition, usize> = HashMap::from([(start.clone(), 0)]);
    let mut queue = BinaryHeap::from([(Reverse(wrong(&start)), Reverse(0usize))]);
    // Ordered by 2 × steps + wrong states, i.e. steps + wrong / 2, in whole numbers.
    while let Some((_, Reverse(i))) = queue.pop() {
        if states[i].0.implies(goal) {
            let mut steps = vec![];
            let mut at = i;
            while let (Some(p), Some(v)) = (states[at].1, states[at].2) {
                steps.push(v);
                at = p;
            }
            steps.reverse();
            // The search isn't exact: drop any step the route works without.
            let replay = |steps: &[ExpId]| {
                let mut state = start.clone();
                for &id in steps {
                    let t = transitions.iter().position(|e| e.id == id)?;
                    let e = transitions[t];
                    if !state.implies(&e.given) {
                        return None;
                    }
                    let candidates = companions[t].iter().map(|&c| transitions[c]);
                    let out = perform_among(suite, prec, &state, &e.trigger, candidates);
                    if !out.fired.contains(&e.id)
                        || !out.uncertain.is_empty()
                        || !out.after.is_satisfiable()
                    {
                        return None;
                    }
                    state = out.after;
                }
                Some(state)
            };
            let mut k = 0;
            while k < steps.len() {
                let mut fewer = steps.clone();
                fewer.remove(k);
                if replay(&fewer).is_some_and(|end| end.implies(goal)) {
                    steps = fewer;
                } else {
                    k += 1;
                }
            }
            // Where the order doesn't matter, keep the suite's: the way its authors would tell
            // it (arm, then AUTO). Swap neighbours that are out of order if the route still works.
            let mut swapped = true;
            while swapped {
                swapped = false;
                for k in 1..steps.len() {
                    if steps[k] < steps[k - 1] {
                        let mut other = steps.clone();
                        other.swap(k - 1, k);
                        if replay(&other).is_some_and(|end| end.implies(goal)) {
                            steps = other;
                            swapped = true;
                        }
                    }
                }
            }
            return Some(Route {
                start: from.clone(),
                steps,
            });
        }
        let depth = states[i].3;
        if depth >= limits.depth {
            continue;
        }
        for (t, e) in transitions.iter().enumerate() {
            // Only from states where it certainly applies: the route has to work as written.
            if states.len() >= limits.states || !states[i].0.implies(&e.given) {
                continue;
            }
            let out = perform_among(
                suite,
                prec,
                &states[i].0,
                &e.trigger,
                companions[t].iter().map(|&c| transitions[c]),
            );
            if !out.fired.contains(&e.id)
                || !out.uncertain.is_empty()
                || !out.after.is_satisfiable()
            {
                continue;
            }
            if !seen.contains_key(&out.after) {
                let n = states.len();
                seen.insert(out.after.clone(), n);
                // Half the wrong goal states: most steps put right one or two.
                queue.push((Reverse(2 * (depth + 1) + wrong(&out.after)), Reverse(n)));
                states.push((out.after, Some(i), Some(e.id), depth + 1));
            }
        }
    }
    None
}
