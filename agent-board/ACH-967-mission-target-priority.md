# ACH-967: mission-target-first diagnostic

Status: **implemented and source-tested in isolation; source/cache ownership returned to root**. Diagnostic only. No native episode, release build, training, production integration or safety qualification was performed by this task. Off remains the default. [ACH-964](ACH-964-shared-focus-regression.md) motivates the bounded priority comparison; it does not establish shot-level causality or qualify this candidate.

## Authorized scope and baseline

Worktree `runs/ach-967/wt`, branch `codex/ach-967-mission-target-first`, base `ff4bcbf0e3a39e1b31704aca4afd612e45d2d3cc`. All 149 ACH files were compared after CRLF/LF normalization before restoring the exact ACH-961 archived bytes. Archive SHA256: `f3e9e520ac20cd90ca56d564869c168831f1085b8d9f44fec91cad75b26da620`. Receipt: `runs/ach-967/baseline-source.json`.

The dependency junction `runs/ach-967/minibar` points to the actual sibling `D:/code/BAR/minibar` and was used read-only. All 74 native source hashes matched ACH-961 before work and again after testing. No sibling source or main-checkout source changed. The other 146 archived ACH files remain exact baseline bytes, including the pure focus/shooter selectors, lifecycle tracker, scheduler, adapter and physics.

## Behavior

Adds `SharedFireTarget::MissionTargetFirst`, serialized as `mission_target_first`. The existing constructor and adapter guards require the same non-Legacy, Coordinated execution scope. Off and CurrentCombatFocus retain their old paths and serialization.

Focus selection and the eligible-shooter set are unchanged. Only after a unit qualifies against the existing current CP focus does a small pure request helper choose its target. In the new mode it requests the objective when the active mission is Raid, success is exactly Destroy of `order.target`, and that target is a current LOS/radar/sonar contact, alive if health is known, inside the mission region, with position error at most 64 and distance plus error within this unit's finite positive observed range. Otherwise it requests the old CP focus. A unit that reaches only the objective cannot enter the shooter cohort. Front-limited and approach-held exclusions remain inherited from the existing filter.

No override applies to Hold, Defend, Withdraw, Delay, attrition success, mismatched target/success, Ghost/Remembered targets, missing targets or retained search coordinates. No cadence, station, parent plan, mask, movement, pursuit, range/stat, authority or timing rule changed.

Existing lifecycle bookkeeping records the actually requested target from emitted proposals. The new regression proves objective91 can be pruned on contact loss while CP focus90 stays current, followed by a fresh Set(90), then Set(91) on legal reacquisition and a standalone Clear on engagement exit. No new lifecycle state was added. Existing request evidence names actual requested target91, while the selection evidence retains CP focus90; request distance/error therefore refer to the requested objective.

Metadata contract is `mission-target-first-v1`, with an explicit diagnostic per-unit priority/fallback disclosure and unchanged base eligibility, movement and launch limitations. Only new-mode manifests receive the conditional known-limit wording. Old CurrentCombatFocus metadata bytes and Off omission remain unchanged. Config fingerprints distinguish the new value; bundle/executor identifiers remain unchanged.

## Tests and exact checks

The behavioral RED in `runs/ach-967/red-priority.log` occurs after adding only the enum: both eligible units still requested CP90 while the test expected objective91. The implemented helper makes that fixture pass.

- `cargo test -p ach-core --tests`: **382 passed**, zero failures, 35 targets (`core-tests.log`). Six new tests cover per-unit objective choice and primary/station/request evidence, old-mode decision bytes, mission/success scope, visibility/health/region/error/range boundaries, actual-target lifecycle and unchanged cohort/front-limited exclusions.
- `cargo test -p ach-runner --bin ach-runner shared_fire_target_identity_tests`: **3 passed** (`metadata-tests.log`), including new diagnostic contract/config identity and unchanged base disclosure.
- Strict `cargo clippy -p ach-core -p ach-runner --lib --bins --tests -- -D warnings`: passed (`clippy.log`).
- Owned-source edition-2024 rustfmt and scoped `git diff --check`: passed.
- Portable root-relative patch apply/check, normalized reconstruction equality and reverse-check: passed.

Before changing target selection, the fixed legal fixture captured full serialized decision digests over ticks 0, 1, 3, 4 and 6, including feedback and objective-contact loss/reacquisition. These remain exact: Off `f2b259446256b897`, CurrentCombatFocus `2e4d7f1ac462acba` (FNV-1a64). CurrentCombatFocus disclosure digest remains `f3ee960a885830d3`, independently derived from the frozen ACH-961 disclosure macro. These are bounded source fixtures, not a full native parity claim.

Builds used shared `runs/ach-809/target`, refreshed isolated source mtimes, debug info disabled and incremental compilation disabled. Cache ownership is returned. No broad native/campaign test was run. Root owns the matched C1 diagnostic and release qualification; even a C1 win would not qualify this mode for production or prove individual projectile targets.

## Portable handoff

`runs/ach-967/mission-target-first.patch` SHA256 **`8a0c799d9aa264955628ae0e8044b25ff6548768390d9384ab442e884d07739d`**. It applies to the exact ACH-961 source/ff4bcbf normalized baseline and changes only:

| Candidate file | SHA256 |
| --- | --- |
| `crates/ach-core/src/runtime.rs` | `57daa4f8f99f6cf7bf261126ce13ddd5bb29f8ab0b424a6fb8b18e4d91e9642c` |
| `crates/ach-core/src/runtime_shared_fire_target_tests.rs` | `2285c3b0eefdcd63184e5b42e5e9fdf034ccb4211d8d92e23708fa97c7889aad` |
| `crates/ach-runner/src/artifacts.rs` | `58e76f3ba34a1fd07da4a03b9a0539303aa011994a8c7497674cbcd56a3a29a8` |

Before bytes are preserved under `runs/ach-967/before`; `candidate-source.json` records scoped hashes, 149-file/74-native closure and exact checks. The source candidate is frozen for root review; no subsequent source/cache changes are planned by this helper.
