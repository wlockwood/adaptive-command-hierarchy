# ACH-1112: Final opening objective presentation

Changed only `crates/ach-runner/viewer/opening.js` and `opening.test.js` for the bounded final-objective UI. Root owns CLI population of `opening.final_sides` and `opening.referee`.

## Behavior

- Final actor objective status, reason, mission kind, platoon and exact target appear only when the playback tick reaches a finite, nonnegative `data.final_tick`.
- An actor sees only its own side. `physical_success` is explicitly omitted from the actor selector's objective projection. Referee combat totals and per-objective physical outcomes require both the final tick and strict boolean referee mode.
- Earlier ticks never substitute final results for missing historical samples. Final objectives can still be shown at the horizon when no historical economy sample exists; the missing history remains explicitly labeled.
- Construction tables distinguish current lifecycle state from recorded completion and activation history. A lost job can retain truthful earlier completion/income evidence. Individual objective results do not declare overall match victory.
- Switching perspective or scrubbing backward replaces the panel and removes final/referee content. Replay-provided strings use DOM text nodes, including malicious-looking test strings.

## Verification

Wrote five regressions first and observed RED: the original six tests passed and all five new final-outcome tests failed. After implementation:

`node --test crates/ach-runner/viewer/opening.test.js`

Result: **11 passed, 0 failed**. Coverage includes final-time gating in both perspectives; own-side filtering; physical-result stripping; explicit referee mode; malformed/missing final ticks; missing sample history; no input mutation; safe DOM rendering; completion/activation/loss labels; and backward scrub/perspective replacement.

This verifies selector/render behavior through the existing lightweight DOM test harness. No real-browser launch, native simulation, Cargo invocation or Git operation was performed.

## Integration notes and remaining presentation limits

The existing `app.js` calls the opening renderer with current tick, actor side and referee mode, so no app hook change is required. Keep opening final objectives in the new dedicated payload; the generic `summary.outcomes` presentation was not changed by this task.

Follow-up identity columns now show job, builder/producer, project and frame IDs from the same selected historical record. Null project/frame IDs stay explicitly unrecorded. A new regression demonstrated RED before the columns and GREEN afterward: **12 Node tests pass**. Later or opposing-side identities remain filtered. Factory queue visualization and clickable map links remain outside this bounded change. Historical samples remain the source of intermediate economy/job states; final results never reconstruct those states.
