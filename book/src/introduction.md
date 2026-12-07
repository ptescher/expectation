# Introduction

Expectation is a spec for how a system behaves, written so a tool can check it, run it and
publish it.

## What it is for

- **Spec-driven development.** The spec is a checked artifact, not a document that drifts.
  Behaviour can be written before it is built (`Status: pending`) and what is agreed is marked
  (`Approval:`), so a suite says what is decided, what is built and what is proven. Conflicts
  surface while you write the spec.
- **Keeping agents on task.** A step that names no declared state or event is an error, and a
  story can't rely on behaviour the spec doesn't give, so an agent can't quietly invent
  behaviour. Done is defined by commands (`check`, `plan --coverage`, a run) that exit non-zero
  and give per-test verdicts. "Not supported yet" is reported apart from "failed", so a run that
  bound nothing doesn't read as a pass. See [For AI agents](agents.md).
- **Deterministic results.** Tests are derived from the model by an algorithm, not written or
  sampled at run time: the same suite gives the same plans in the same order. A test starts
  where the last one ended only after observing that the system is there, and otherwise resets.
  Runs are saved with ids, timings and evidence, and the manual can be rebuilt from them.

You describe a system as **expectations**: given some state, when something happens, then the
system ends up in some state. Every step is written in a shared **vocabulary** of states and
events, so expectations can be compared with each other mechanically, not just run.

```gherkin
Expectation: Turning the dial up starts the kettle
  Given the kettle is off
  When the dial is above 55 %
  Then the kettle is heating
```

From a suite of expectations, Expectation:

1. **finds conflicts.** Two expectations that both apply, and promise incompatible things, are
   an error. It names the situation where they clash and suggests which one is the exception.
   You settle it with `Overrides:`, and overrides must form a DAG.
2. **builds a flow DAG** from the starting state. It shows what leads to what, warns about
   behaviour nothing can reach, and gives every expectation a shortest route from the start.
3. **compiles user stories into acceptance tests.** A story only describes the journey. At each
   step, the expectations it passes through supply the checks. A story that relies on
   unspecified behaviour, or contradicts an expectation, is rejected before anything runs.
   Generated tests reach whatever no story does.
4. **runs those tests** against your system through a small driver, and keeps what each step
   saw: a screenshot, or the HTTP requests it made. It also lists the controls (buttons,
   fields) no test used.
5. **writes the documentation**: a manual where stories are step-by-step tutorials and features
   are topic pages, with the test evidence folded away under "How this is tested", plus a full
   test report. For an HTTP API the evidence is each step's request as a `curl` command and
   the response, see [APIs](api.md).

```text
.expect files ─language─▶ Suite ─graph─▶ conflicts · override DAG · flow DAG
                            │                         │
                            └────────story────────────┴─▶ plans (acceptance tests)
                                                             │
                                          harness + driver ──┴─▶ report + screenshots ─docs─▶ HTML + Markdown
```

Writing a suite that also reads as good documentation takes some care: see
[Feature docs that explain](feature-docs.md), and its [generated feature page](../smart-kettle/site/feature-boiling-when-it-is-cheap.html).

## Why

Most acceptance tests are scripts: do this, check that. Nothing connects one script to the
next, so two tests can quietly assume opposite things, and nobody notices which behaviour is
never tested at all. Gherkin made scripts readable, but its steps are free text bound to
code with regular expressions, so a tool can't tell what they mean.

Expectation makes the steps mean something. Because every step is a fact about a declared
state, or a declared event, the suite is a model of the system. That model can be checked
before any test runs. A story doesn't have to restate every outcome, because the expectations
already promise them. And the same model, written in the user's words, is good enough to
publish as the user manual.

## What it is not

- It doesn't drive your UI for you. You write a **driver** (usually a dozen closures) that
  sets states, makes events happen and reads states back. Anything you can control from Rust
  can be tested: a library, a game loop, a web app through its API or a browser, a device
  over a serial line. A driver can also be JavaScript or Swift, in the app or in a
  browser-automation test, talking to the runner over HTTP.
- It doesn't model data. States are named values and numbers, not strings or records;
  [Modelling an app with data](modelling.md) says how a product full of records is written.
- It isn't a property-based tester. Generated tests follow the shortest routes through the
  flow graph to cover every expectation; they don't search for counterexamples.

## Where to go next

- [Getting started](getting-started.md) runs a whole suite in five minutes, from a Rust test.
  [Getting started without Rust](getting-started-node.md) does the same with a JavaScript
  driver.
- [Spec first](spec-first.md) is the workflow for a feature that isn't built yet.
- [A worked example](kettle.md) walks through conflicts, exceptions, stories, coverage and a
  failing run.
- [The language](language.md) is the reference for `.expect` files.
- The [example manual](../example/site/index.html) is what the generated docs look like.
