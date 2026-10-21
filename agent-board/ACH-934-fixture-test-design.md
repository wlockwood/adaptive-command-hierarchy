# ACH-934: prepared legal-state fixture and test design only

Prepared the portable fixture while the ACH-933 supplement/final specification is pending. **No enum, planner, runtime, runner, preparer or production-source implementation has started. No Cargo test/build or native episode was run.** All141 qualified baseline source hashes still match `runs/ach-934/baseline-source.json`; no rejected929 mask or913/919 turn changes are present. MiniBAR remains read only.

## Artifact

Owned future-test asset:

```text
runs/ach-934/wt/crates/ach-core/tests/fixtures/ach905-screen-search.json
SHA256 3a1834c68765ed2339ee188484ebf2a57e86fb12236f47590e7c19b07ae43ba6
```

`runs/ach-934/prepare_fixture.py` and `fixture-receipt.json` reproduce/check the data. The asset is2,127,342 bytes and self-contained:306 legal-own frames0..305, a deduplicated seven-definition profile table, original actual BotConfig/model, per-tick actor resources/units/contacts/own heading and adjacent realized velocity, recorded adapter feedback, observed ownership/live squad membership, parent-plan changes and detailed checkpoints0/60/155/305. It uses no enemy referee state. Full history is retained so a future runtime test need not fake previous mean quality, plan dwell, role reservation or factory-search acquisition.

Profiles are a source-mapped projection of the frozen catalog, matching the adapter's UnitProfile fields, f32 paper-DPS arithmetic and primary-mount restriction rule. Each frame contains `snapshot.profiles={}` plus an exact `profile_names` list; the Rust loader must populate those names from `profile_table` **before deserialize/validate/step**. The table and raw catalog/evidence/source hashes travel with the fixture; no compile-time read from ignored `runs` evidence is needed. Python structural/finite-value, roster uniqueness, contact-state, factory-role/speed and baseline-preservation checks passed. **Actual Rust adapter equivalence/ActorSnapshot validation has not yet been run** under this prepare-only scope.

The fixture includes exact replay/actions/decisions/manifest hashes for qualified905 C1 ringed43, catalog SHA2567fe015..., qualified runner2e29...2691, qualified source archive identity and the source hashes of observation mapping, own-motion history, planner and runtime. New fixture paths must be included in any later source archive union.

## Proposed positive regression, pending final specification

The root proposal has three explicit modes: Off (omitted by default), Advance (blind Screen geometry), Coordinated (Advance plus the specified Screen/Engaged execution-intent handoff). The earlier933 review described a boolean geometry entry point; the final API/enum should follow root's supplement rather than treating that earlier boolean recommendation as final authorization.

Planner replay setup: start with recorded0 Direct to establish mission/search observation/initial role ordering, then recorded60 requested Screen and155/305 Screen. Use real mission, known profiles and observed live members. Public state should establish retained stationary-factory search via the actual current factory observation; never seed a fabricated remembered target as live. The checkpoint reports carry exact known plan/stage/anchor/target-state expectations.

- At60, current LOS Pawn and factory exist, stage is Screen/Engaged. Off, Advance and Coordinated must retain ordinary current-contact geometry. Existing primary Screen squad2 anchor is `(1648,768)`.
- At155 and305, no contacts are current, the exact ordered factory is ghost, Screen/Screen remains selected, the Raid Destroy target still matches and search point `(2400,768)` came from prior legal observation.
- For Advance/Coordinated under the complete proposed gate, the desired primary Screen anchor is `(2400,768)` rather than old `(1648,768)`. With reach710, old center1548 =2400−852; proposed center2300 =2400−100, then existing Screen front offset100 returns2400. Covers keep the existing20-forward/lateral formulas around that center. Consequently their absolute anchors also shift752: “unchanged cover roles/spread” does not mean unchanged world coordinates.
- Before implementation, write the anchor expectation against the old source and record the behavioral RED1648 versus2400. Then implement only after root confirms the supplement; GREEN must preserve selected plan, stage, plan/stage ages, mission, target identity/state, role slots, authority and existing fitting.

## Runtime comparison and separate handoff test

First load the306 recorded legal inputs/feedback into a fresh original-config bot and prove Off reproduces the recorded checkpoints; the original model/weights and input cadence are part of the fixture. Compare actual anchor/mode/intent/station/command fields, excluding build/profiling artifacts. If a projection differs, fix the fixture/loader before attributing a failure to the proposed behavior.

Advance must isolate only the blind geometry. Coordinated needs a distinct Screen/Engaged test where a **current actually exchanging legal contact** is present: verify the specified all-cohort existing Engage intent permits the qualified combat positioner to use its existing local current-target/range/authority gates. A Screen Engaged stage alone is insufficient proof of actual fire: the existing stage can be triggered by any current in-scope contact. Current unknown/far contacts must not become invented armed targets, and native launch checks remain necessary.

Current60 is a geometry-negative control even though a current armed Pawn exists: no own unit is yet exchanging its range. Later captured current-engagement cases or small source-legal translated/mirrored cases should separately test Coordinated handoff without changing parent plan/action/stage or forcing fire.

## Independent negative gates and reversals

Tests to write after approval should independently retain ordinary output for Off/wrapper calls, wrong mission, wrong/missing Destroy target, protected-asset/asset-loss and lifecycle, missing Reposition, missing legally acquired search, remembered mobile target, current target, unrelated current LOS/radar/sonar including unknown/factory, wrong plan/stage, Historical and Synchronized execution. Current contacts anywhere disable blind geometry; do not add identity/range/region filters or new parameters.

A return/flicker sequence should restore actual current60-like geometry, then lose contacts again. Measure the expected752-unit anchor reversal and all-squad re-anchoring, while preserving plan/stage/age except their existing contact-driven transitions. Existing `adopt` may move the whole formation because this exceeds48; do not hide that with a timer. Add boundary fitting/authority tests and make clear that clamped points need not equal the raw factory coordinate.

Default omission, old All/NoScreen semantics, learned policy actions/features/weights/rewards, authority/lifecycle, qualified v3 firing holds and fixed/scripted plan behavior should remain controls. No action-mask change is proposed here.

## Native gate remains unexecuted

Root owns release/native qualification and proposes the same first C1 ringed43 **three-way Off/Advance/Coordinated** gate, preserving models/scenario/resources/goals and exact Off closure. Source fixtures prove only intended planner/runtime mechanics on recorded observations. They cannot establish the new movement/contact trajectory, native launches, casualty parity, progress, or safety under contact reversals. Record actual no-fire waits, all-unit participation, objective clock, casualties/damage, plan/stage and current-contact/anchor reversals. No default or model promotion is implied.
