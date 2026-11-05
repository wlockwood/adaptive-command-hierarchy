# ACH-1230 Clear factory lanes inside the defended asset leash

Status: DONE / ROOT ACCEPTED. Owner: ach-refill Codex root.

## Problem and evidence

The new, closed four-call builder-refill comparison exposes an existing mechanical
assumption. In `runs/ach-refill-20261103/comparison-v1/normal-event`, Armwar
4294967314 remains at (943,736), tangentially blocking fully built Pawn
4294967318 at (917,736) from frame 2777 through 9000. Its exact owner/epoch is
1029/2, Defend mission 1/revision 1. The passive ingress witness names
`inside_final_leash`, not a terrain or route refusal. The defended extractor is
at (768,768); being inside its 256-unit station leash does not make a factory
exit a valid parking location. This stalls the mandatory prefix and all macro
economy offers. Both normal and stressed pairs had zero native rejections.

The four-call window remains closed and results stay unchanged. Event-driven
refill remains opt-in; its normal-case metal reduction is preserved as negative
evidence, with stressed-case improvements reported separately.

## Bounded design and acceptance

Allow an otherwise eligible quiet Defend unit inside the final leash to use the
existing guarded ingress planner only when its body is inside a current owned
factory's protected release capsule. Units already at a quiet station retain
their existing refusal. Do not widen final station or parent StayWithin limits,
relax route/body/threat guards, change ownership or command engaged/held/fixed
units. No extra resource authorization is granted.

1. Reproduce with a source fixture whose defended asset is near the factory.
2. Adjust only the faulty eligibility predicate, preserving all existing gates.
3. Verify the actual allocator chooses a quiet final station within the leash
   and emits a fully guarded route; run the full Core suite.
4. Freeze a new runner; register a separate bounded comparison before any new
   native call. Require actual Pawn release/activation and downstream progress,
   not just acceptance or an issued Move. Preserve adverse economic/tactical
   outcomes. No extended campaign or policy promotion.

Source claim: `crates/ach-core/src/factory_release_ingress.rs` and
`factory_release_witness_tests.rs`; test/build/evidence under
`runs/ach-refill-20261103/`. The outpost/service/UI effort is unaffected.

## Local clearance qualified; numerical contact follow-up

The V2 four-call window is closed: 4 spent, 0 unused, 0 native rejected. The
original Pawn releases/completes/activates at tick 2785 and the strategic
bootstrap completes. All 1,318 Core tests, 28 host tests, 16 config checks and
workspace compilation passed. Later products still jam at tiny friendly origin
penetrations: normal 6.1035e-05, stress 3.372e-05 world units. Strict own-circle
geometry makes every origin-containing edge invalid. Root extended this task to
factory_release_lanes.rs and NEW factory_release_numeric_tests.rs: only an
initial separating edge from a <=0.001-unit friendly mobile overlap, never
deeper and ending fully clear. Subsequent edges, static footprints and enemy
contacts stay strict. Prior failures stay on record.

## Final acceptance

The numerical guard passed the observed RED/GREEN regression and independent
source/native review. Final V3 cases use a separate closed two-call allowance;
both complete bootstrap, have zero native rejections and no full-work product
still unreleased at tick 9000. The independent audit joins a same-run issued
proposal, accepted native feedback, exact separating geometry and actual motion,
plus the contemporaneous native factory release. It does not join raw IDs across
diverged runs or claim numerical escape was the sole release cause.

Current verification: 1,322 Core tests, 28 host tests, 16 config tests and
workspace/all-target compilation. Current source matches frozen ACH
24b4a232d8461502 / MiniBAR 30ce3010c5e17d46. The event scheduling mode is opt-in.
Economic and idle regressions remain explicit, Raid goals still fail and no
model is promoted. Ten calls across three separately registered windows are
closed; no old allowance was reopened.

[Detailed results and runnable examples](../../design-docs/ACH-Builder-Continuity-2026-11-03.md),
[independent native audit](../../runs/ach-refill-20261103/independent-native-final-review.md),
[raw final audit](../../runs/ach-refill-20261103/results-final-review.json).

A separate Raid blocker causes a 50-second earlier wait despite eventual
release. Its owner-coordination analysis is [ACH-1232](ACH-1232-raid-factory-release-waits.md).
Local-ingress settled-phase query overhead remains a nonblocking optimization;
this task does not claim universally zero factory wait or complete terrain policy.
