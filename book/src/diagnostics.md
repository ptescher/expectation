# Diagnostics

Every diagnostic has a code, a place and usually a hint. Errors stop the suite loading.
Warnings don't, but most of them mean something won't be tested or documented. A warning a
team has decided to live with can be let go with an `Allow:` line where it applies (see
[Warnings a team lives with](language.md#warnings-a-team-lives-with)); errors can't.

```text
error[bad-value]: `boiling` isn't a value of the kettle
  --> heating.expect:9
   |     Then the kettle is boiling
   = help: the kettle is one of: off, starting, heating, dry
```

## The language

| Code | | Means |
| --- | --- | --- |
| `syntax` | error | A line that isn't part of the language here: a keyword in the wrong place, or a missing name. |
| `empty-suite` | error | The directory has no `.expect` files. |
| `unknown-step` | error | A step that's neither a declared state nor a declared event. The hint suggests the closest. |
| `bad-value` | error | A value the state doesn't have, a number outside its range, or a comparison that doesn't fit. |
| `bad-state` | error | A state declaration that can't be read, or one declared twice differently. Also two values where one is the other with `not` in front (`started` and `not started`). |
| `bad-event` | error | An event with no name. |
| `bad-phrase` | error | A phrase that mixes Givens and Whens, or has no steps. |
| `bad-override` | error | `Overrides:` names an expectation that doesn't exist. |
| `approval-conflict` | error | An expectation is `Approval: approved` inside a feature that is `proposed`. |
| `approval-dependency` | error | With `--approved-only`: an approved expectation overrides one that isn't approved. |
| `vocabulary-collision` | warning | The same state or event is declared in two top-level sections, so it is one word for both. Declare it once in the top directory, rename one, or turn on `Scopes: sections`. |
| `unused-word` | warning | A state, event or phrase that is declared but that no step uses (with `Scopes: sections`, a section's own word counts only its own steps). Remove it or use it. |
| `conflicting-say` | warning | The same state or event has two different `Say:` (or `Set:`) lines in different places; only the first is used. Write one that covers both, or scope the words with `Scopes: sections`. |
| `vocabulary-shadow` | error | With `Scopes: sections`: a section declares a word that is also declared in the top directory. |
| `duplicate-word` | warning | With `Scopes: sections`: two sections declare the same state the same way. If it is one word, declare it once in the top directory. |
| `duplicate` | error | Two expectations, terms or other named things with the same name, or an `Id:` used twice. |
| `two-names` | error / warning | A section named twice (error), or the suite named twice (warning). |
| `no-then` | error | An expectation with no Then. |
| `contradiction` | error | Steps in one condition that can't hold together ("off" and "heating"). |
| `misplaced-event` | error | An event in a Given or a Then. Events only happen in a When. |
| `misplaced-shift` | error | A relative step ("goes up by 1") anywhere but an expectation's Then. |
| `two-events` | error | One action with two events. Put a Then between them, or split the step. |
| `empty-story` | error | A story or scenario with no steps. |
| `trailing-comment` | warning | A `#` after the text of a line. The language only has whole-line comments, so the `#` and what follows are part of the line. In a `Say:`, `Set:`, `Shows:` or `Launch:` it takes two spaces before the `#`, so "press # to confirm" is fine. |
| `maybe-step` | warning | Description text that looks like a misspelled step ("Gvien the kettle is off"). |
| `says-nothing` | warning | A step that's true of every value ("off or heating" of a state with only those). |
| `shows-what` | warning | A `Shows:` line that doesn't say which value it's for. |
| `examples` | error / warning | An `Examples:` table that doesn't fit what it is under: a `<name>` that isn't a column, a row of the wrong length, no rows, or `Examples:` somewhere but the end of an Expectation or Story (errors); a column nothing uses (warning). |
| `reference` | error | A term's `Reference:` that isn't a label and an `http` or `https` URL, or a second one in the same term. |
| `unneeded-allow` | warning | An `Allow:` code that let no warning go on any platform: what it was for is gone, or the code is misspelled. |
| `launch-in-step` | warning | A `Say:` that holds a shell command in backticks. Starting the program is not a step: put it in `Launch:` under the `Section:`. |

## The size of the pages

These warn when the manual's pages would be badly sized. The limits are constants in
[`sizing.rs`](https://github.com/ptescher/expectation/blob/main/crates/language/src/sizing.rs).

| Code | | Means |
| --- | --- | --- |
| `many-scenarios` | warning | A story has more than one scenario. Each scenario is a tutorial page of its own. |
| `short-story` | warning | A scenario has fewer than 3 numbered steps (each `When` starts one). |
| `long-story` | warning | A scenario has more than 8 numbered steps. |
| `big-feature` | warning | A feature has more than 8 behaviours on its topic page (`Docs: hidden` ones don't count, and an `Examples:` table counts as one). |
| `small-feature` | warning | A feature has 1 expectation on its page, and its section has other features. |
| `crowded-section` | warning | A section (not counting its subsections) has more than 8 tutorials or more than 8 topics. |
| `no-tutorial` | warning | A section has 2 or more features and no story. |

## Platforms

| Code | | Means |
| --- | --- | --- |
| `unknown-platform` | error | A tag or `On:` naming a platform or group that isn't declared, any platform in a suite that declares none, or a `Platform group:` of platforms that aren't declared or with a name already taken. |
| `default-platform` | error | A tag for the default platform. Write its lines plainly. |

## Conflicts and the graph

| Code | | Means |
| --- | --- | --- |
| `conflict` | error | Two expectations can both apply and promise contradicting things. The note names where they overlap; the hint suggests which is the exception. |
| `override-cycle` | error | Overrides that go round in a circle. |
| `unneeded-override` | warning | An override between two expectations that never disagree. |
| `unreachable` | warning | No chain of expectations gets the system into this expectation's Given, so nothing can test it. |
| `no-way-in` | warning | Nothing leads from a section's parent into the section, so the docs can't say how to get there. |
| `follows-no-way-in` | error | A section `Follows:` a setup, the expectations change every state its own setup needs, and still no chain of them gets there. The route it claims is broken. |
| `follows-unreached` | warning | Nothing gets to the setup a section `Follows:`: no section's setup has it, and no chain of expectations leads there. |
| `search-limit` | warning | The search of a top-level section stopped at its limits (5000 states, 24 steps deep) before reaching some of its expectations or the setups its sections `Follows:`, so whether they can happen isn't known and they aren't reported as `unreachable`. Each top-level section has limits of its own, so the others are still checked, and a search that stopped after reaching everything (a counter makes the states endless) says nothing. Split the section into systems of their own, or give states fewer values that don't matter to the flow. |

## Stories

| Code | | Means |
| --- | --- | --- |
| `unclear-step` | error | The step might set off an expectation, and the story doesn't pin down whether. |
| `unspecified` | error | An event happens and no expectation says what it does. |
| `contradicts` | error | A Then in the story contradicts what the expectations say. |
| `clash` | error | Two expectations fire at this step and disagree. Settle the conflict first. |
| `unpromised` | warning | A Then in the story that no expectation promises. It's checked anyway. |
| `untested` | warning | No story exercises this expectation. The hint is a story that would. |
