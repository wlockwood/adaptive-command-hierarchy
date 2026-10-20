# ACH-205: Replay inspector one-pass review

Date: 2026-10-19. Base HEAD: `8e0df61`. Reviewed the working filesystem, including untracked replay capture, inspector, viewer assets, tests, and design/plan. No implementation changes made. Root owns browser qualification and final integration validation.

## Critical

None found.

## Important

### I1. Identifier references are rounded before feedback and hierarchy joins

Location: `crates/ach-runner/src/inspector.rs:46-59`; consumers at `crates/ach-runner/viewer/model.js:38`, `:58`, and `:108-110`.

`stringify_identifiers` handles `id`, `unit`, `factory`, and `owner`, but leaves other identifier-valued members numeric. In particular, `CommandResult.proposal` refers to the stringified `CommandProposal.id`, and `SquadReport.squad` is used to derive an owner ID with BigInt. JavaScript rounds numeric JSON values above its safe integer limit before either join runs. BigInt cannot recover the original value afterward.

Reproduced against `runs/inspector-reinforcement/replay.json` using the real model with in-memory mutations only:

1. Set the first side-0 issued proposal ID to string `9007199254740993` and its matching feedback reference to the numeric JSON value `9007199254740993` (the shape currently emitted by Rust). Parse the numeric reference with `JSON.parse`, prepare the model, snapshot tick 1, and select the proposal's factory. The feedback reference becomes `9007199254740992`; selection returns `result: null` despite recorded acceptance. The UI therefore says no feedback was recorded. A rejected command can likewise lose its rejection association.
2. Set a tick-zero squad report's numeric squad ID to `9007199254740993` and the corresponding unit's string owner to `9007199254741003`. The model creates an empty squad with report under owner `9007199254741002`, plus a separate occupied squad under the correct owner with no report.

Fix the serialization boundary for identifier references consumed or displayed by the inspector, including at least `proposal` and `squad`; audit numeric `target`, `job`, `parent`, and `recipient` references at the same boundary. Preserve numeric ticks and measurements.

Required regression: construct real typed decision records containing values above 2^53, produce the actual Rust inspector payload/embedded HTML, then verify string preservation and model lookup after JSON parsing. Assert both accepted and rejected feedback remain attached to the matching proposal and large squad reports join the exact ownership record. Current JS fixtures already provide their large references as strings, so they cannot catch this producer/consumer mismatch.

## Checks and scope

- Ran `node --test crates/ach-runner/viewer/model.test.js`: 10 passed, 0 failed.
- Ran the two focused in-memory reproductions above. Both demonstrated the mismatch.
- Compared final model mission status/reason to recorded actor outcomes for both sides in the existing reinforcement, raid, and radar inspector artifacts: all six agreed. No referee outcome was used to fill actor status.
- Inspected the original runner observation schedule against capture reconstruction, including final observations, consecutive hash verification, action bounds, initial/final frames, and the 2,001-frame retention bound.
- Inspected actor supplement ownership checks, redacted contacts, time-bounded decisions, backward lookup, selection clearing, offline embedding, script terminator escaping, output creation ordering, legacy source resolution, and viewer inclusion in build/worktree identities. No additional Important issue found in this pass.
- Rust capture/CLI suites were read but not rerun here; root owns their current execution and full validation. Browser screenshots and visual behavior were not qualified by this review.

## Minor limits

- With sampling enabled, unit existence, position, resources, and contact disclosure come from the preceding sampled frame while ownership and decisions come from the requested tick. The UI discloses both times; this can temporarily show a sampled unit with no current ownership or omit a newly created unit until the next frame. Treat this as the documented presentation limit.
- Hash verification proves reconstructed native states against recorded hashes. It does not authenticate free-form decisions or referee summary text; the existing escaping regression intentionally demonstrates that decision text can be changed without affecting world hashes. Do not broaden the verification claim to authenticated recording contents.

One-pass assessment: address I1 with focused regressions before declaring the large-identifier acceptance criterion complete. No second review loop requested.
