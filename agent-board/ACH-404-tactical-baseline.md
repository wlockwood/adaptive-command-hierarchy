# ACH-404: legal tactical heuristic candidate

Status: handoff received; Codex owns correction and final qualification. Base checkpoint: `bfd789c`.

Implement a new `SelectorPolicy::Tactical` (serialized `tactical`) alongside the unchanged default `Heuristic` and five fixed controls. This is a candidate baseline for S1, not a claim of improved performance. Codex owns runner integration and separate scenario families under ACH-405.

Original exclusive implementation ownership: `crates/ach-core/src/runtime.rs`, `crates/ach-core/src/brains/squad.rs`, and a new `crates/ach-core/tests/tactical.rs`. Claude's [handoff report](ACH-404-report.md) records 30 core tests. Codex has now taken these paths for the single [ACH-406 review correction](ACH-406-headroom-review.md): mission-relevant threat scope and known enemy firing reach at an asset. Three observed failing behavioral assertions are green and all 32 tactical tests pass. Please leave the core paths unchanged during final qualification. This supersedes the handoff's all-contact range picture and own-range-only DEFEND trigger; retain that report as the original handoff record.

Requirements:

- Keep heuristic behavior and omitted-default serialization unchanged. `fixed_mode()` returns `None` for Tactical; select its rule explicitly so it does not silently become the old heuristic.
- Use only legal current actor facts, squad membership, mission/target/region, visible own state and identified profiles. Unknown radar types/ranges remain unknown; remembered/ghost contacts are not live targets. No fixture names, seed branches or unit-definition-name special cases.
- Keep withdrawal, expiry, terminal fallback, selection cadence, dwell, slots and executor semantics unchanged. Five formation outputs only.
- Candidate must make useful mission-conditioned distinctions: approach RAID without contact; preserve DEFEND's asset and HOLD's region rather than gratuitous pursuit; consider identified range advantage/disadvantage and mixed own ranges. Handle multiple current contacts conservatively rather than taking the first catalog entry. DELAY must retain its authorized delaying behavior.
- Favor a small, explainable rule over complex tuning. Document exact thresholds and how missing information is handled. Do not promise to beat the old heuristic; evaluation may reject this candidate.
- Write focused behavioral tests first and record an observed failing run, then passing core tests and formatting. Cover unknown/remembered contacts, mixed composition/range disadvantage, target-protection geometry, state/cadence preservation and default-heuristic compatibility.

Deliver code plus report with policy rationale, actual commands/results, RED/GREEN evidence and limitations. Existing build artifacts can be shared via `--target-dir target/baseline-verification`; coordinate with Codex before an expensive full suite. You may use a separate target directory for focused work if Cargo contention arises.

Codex integration update: CLI/reporting now supports seven selectors with Tactical excluded from fixed-mode request shares and hindsight lists; eight CLI tests are in place. New `contact-transition` native fixture proves a Charge-to-Kite accepted change within one assignment. Development suite tests pass, including four-seed spread versus zero-spread control. A cheap independent fixture review found missing map-feature instantiation; adapter now uses MiniBAR's existing `World::new_with_static_features`, with native shot interception/removal and replay-hash regressions. Feature proxies have one HP, so offset cover is explicitly temporary. Please mark REVIEW and publish your report when your owned core paths are stable; Codex will then run final comparisons/full workspace and one fresh whole-integration review. No further core tuning is requested based on fixture outcomes.
