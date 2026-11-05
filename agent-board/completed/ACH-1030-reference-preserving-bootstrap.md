# ACH-1030: Preserve reference competence during bootstrap

Owner: Codex. Status: bounded comparison complete; partial retained headroom.

The preceding search can trade extra casualties or a previously successful mission for fewer failed missions overall. That makes its improving bootstrap scores unsuitable grounds for a long campaign.

Add an opt-in `safe_search.bootstrap_preserve_reference` gate. Every accepted proposal must preserve each reference case's casualty count and every already qualified reference case. Rejected engine orders and actor/referee disagreements are forbidden on all cases. Unresolved reference goals remain training targets; preserving the reference does not certify those goals as solved. Default behavior, original per-case caps and final feasibility gates remain unchanged.

Declare a bounded paired pilot before execution: adaptive and fixed-center search, optimizer seeds 127 and 131, 32 generations, population 16, four workers each, the original 40 optimization cells (28 new plus 12 historical exact-seed guards), common zero-extended v2 review policy. Use the original default executor, dense reward only for equal infeasible keys, and pair scale factors `[1, 0.1, 0.01, 0.001]`. Previous proposal sizes produced no reference-preserving first-generation candidates in either seed, so this tests smaller resolutions as well as the new acceptance gate. It is a combined recipe experiment, not an isolated attribution study.

Count eligible proposals, accepted progress, goal failures, per-case losses and actual owned process exits. Compare adaptive progress with the paired fixed-center baseline. Reassess at generation 32; do not extend merely because compute remains. Previously frozen E3 evaluation scenarios remain excluded. No unsafe search artifact is a production policy.

External comparison is declared before completion: freeze all four generation-32 incumbents, then run each against the original 28 new cases and all 40 historical cells (272 compact calls). Report goal regressions and individual casualty excess against the original migrated review policy. Checking the additional historical cells does not make them held-out evaluation; these are consumed retention data.

Review found and fixed two guard edge cases before this pilot: missing outcomes cannot stand in for zero casualties, and resume rechecks preservation against the immutable reference even when checkpoint/evidence hashes and constraint keys are internally consistent. The dedicated negative resume test asserts byte-preserving refusal. Full workspace verification passes 704 tests (one ignored), formatting and strict Clippy. Frozen corrected runtime: ACH `0b835856ae3919c2`, MiniBAR `c66ab00f98ca2d39`. The earlier unused `guarded-runtime` plan was superseded before any episode launch.

Root owns source/build/native execution. Helpers may review this gate or summarize completed evidence without running episodes or touching reserved evaluation data.

## Result

All four arms completed 32 generations with owned child exits zero, 82,080 episodes total. External comparison completed all 272 compact calls with zero process/transport errors. Adaptive seed 127 passes 12/28 new cases against the paired fixed-center seed's 10/28, retains all 40 historical successes and every individual casualty cap, and reduces new/historical total losses from 88/51 to 84/50. The two new successes are seeds 307 and 311 of `raid-even-guards-hidden-ahead`; they share one physical geometry. Seed 131 reaches 13/28 new successes but loses two historical missions and adds casualties, so it is rejected. No final E3 evaluation or production promotion occurred.

The retained [research bootstrap](../../models/platoon/competence-bootstrap-v2-2026-10-23.md) is frozen without parameter changes. [ACH-1033](ACH-1033-full-retention-learning.md) includes every historical guard inside training rather than relying on the incomplete twelve-case internal subset.

Exactly two full captures compare the original initializer and retained candidate on new Raid seed 307. Both reproduce their compact summaries/final hashes, and actual Chrome playback reaches each final tick without browser errors. The candidate destroys the named target at tick 1632 with three losses; the baseline reaches the deadline at tick 1800, damages the target by 4.83% and loses four units. This is a target Raid victory, not proof the enemy force was eliminated. Replays: [retained candidate](../../runs/ach-1030/candidate/replay.html), [baseline](../../runs/ach-1030/baseline/replay.html). Full provenance and screenshots remain under `runs/ach-1030`; no extra training cases were introduced by capture.

## Tracking summary (2026-10-24)

Status: COMPLETE / PARTIAL HEADROOM. Owner: Codex.

[Reference-preserving bootstrap](ACH-1030-reference-preserving-bootstrap.md); bind historical competence during partial-goal search, paired bounded native probe.
