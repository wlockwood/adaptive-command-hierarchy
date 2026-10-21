# ACH-949: isolated non-pursuing fire-target capability

Status: **implemented and source-qualified in isolation; ownership returned to root for freeze/release qualification**. No sibling application, ACH core/adapter change, release build, native campaign, learned-model run or promotion. This adds a controlled shooting capability; it is not evidence of a casualty repair for the rejected search/pacing modes.

## Result and scope

Added `StrategyAction::SetFireTarget { entities, target: Option<EntityId> }`. A persistent World BTreeMap stores the requested enemy and issuing native side. None clears only that preference. Move/Replace preserves it; Cancel/Orders clears it. Explicit Attack retains its prior precedence and pursuit behavior. The new action validates living owned attack-capable sources, duplicate/empty selection, live enemy side and current visibility through the existing action envelope and rejection codes.

At every internal tactical tick, World prunes missing/dead sources or targets, source-team changes, newly friendly/neutral targets, and lost LOS/radar/sonar contacts. Ghost/Remembered contacts cannot retain or re-establish it. A current return requires a fresh action. A surviving target outside own feasible range retains the request but falls back to ordinary automatic targeting. Preference uses the same range/category candidate predicate as old automatic acquisition; the existing nearest-distance/ID fallback remains exact. Actual weapon availability and every native firing gate remain authoritative.

The fire selection occurs **after unchanged locomotion assembly**. It cannot supply a movement destination, throttle, queue operation, route rebuild, pursuit or temporary hull-pointing destination. The selected fire target alone feeds CombatCommand and existing combat-target evidence. Fixed/script-limited mounts may remain unable to shoot an out-of-arc priority; the capability does not turn their hull or bypass cones. `World::fire_target` is a read-only requested-priority getter, distinct from native selected target and actual launch.

The nonempty preference map has its own domain-separated World hash, including source, side, target and map size, so an accepted request changes deterministic state before the next tactical update. Empty map contributes no new hash bytes. CombatStepper is byte-identical to baseline; its existing target/destination/throttle state and native weapon/observation behavior are reused.

Only native product files `src/strategy.rs` and `src/world.rs` changed. No necessary exhaustive consumer update was found outside those files. Existing automatic selection was factored into a shared candidate predicate without changing its old filter or tie-break. All other copied source hashes match baseline.

## RED/GREEN and native checks

`runs/ach-949/red-priority.log` records the meaningful RED: after a syntactically valid action on the baseline behavior, actual native target selection remained the nearer entity rather than the requested farther one. GREEN tests check selected entity **and launched shots/physical damage**, then clear/fallback and multi-tick persistence. An initial collinear target layout was corrected because a near target could physically intercept the farther shot; the final fixture separates the firing lines and retains native collision semantics.

Final `cargo test --lib` passes **561 tests:547 existing +14 new capability/control tests**, recorded in `runs/ach-949/full-lib-tests.log`. The focused suite is native World/CombatStepper execution, not a campaign or a new AI-policy qualification.

| New check | What it establishes |
|---|---|
| Preferred target, launch/impact and clear | Farther feasible target is selected and damaged, nearer target is initially untouched; repeated native steps retain preference; clear restores nearest |
| Empty-queue no-chase plus Attack control |180 native ticks from rest preserve exact position and ordinary destination/throttle with an out-of-range preference; explicit Attack on the same target advances |
| Two-waypoint route, reverse start and exhaustion |450 ticks per heading control: actual pose/speed/heading, goals, route and route epochs remain equal through Set/Clear/re-set and genuine queue exhaustion |
| Blocked route |450 ticks around a real static wall preserve native movement and finish the queued job; preference does not add post-route chase |
| Braking and fixed-wing control | Existing ground coast and aircraft minimum-speed motion remain equal to matched controls; no snap or forced stop |
| Soft fallback, explicit Attack and Move | Out-of-range requested entity falls back to nearer feasible target; Attack wins; Move/Replace clears Attack while preserving fire preference |
| Fixed/script/manual/shield/interceptor/category/resource cases | An ordinary turret launches; preference cannot force out-of-arc/fixed hull alignment, manual fire, unsupported category, shield/interceptor or unfunded shots |
| Friendly obstruction | Preferred target remains selected but launches and damage are blocked by an owned wall; native fire resumes after its removal |
| Filtered current contact, death and ownership | Lost contact, source/target death and source/target team changes clear persistence; current return does not resurrect request |
| Radar/sonar and validation race | Unknown current sensor contacts are legal; visibility loss after accepted action but before command assembly clears it; rejected hidden re-set leaves state unchanged |
| Ghost/Remembered | Both stale representations remain non-targetable and clear old preference |
| Immediate hash, clear, Cancel and replay | Different pending requests hash differently; None restores original immediate hash;75-tick action replay reproduces every native hash; Cancel clears preference |
| Frozen default vectors | Four180-tick exact before-source native hash vectors match after the change |
| Action validation/envelope | Nonempty/duplicate, ownership, capability, enemy/neutral/live/observed target, clear and replayed sequence guards |

The raw movement-command tests reassemble the next command from the current queue before comparing its full tactical hash with an overwrite using exactly the ordinary destination/throttle and selected target. This avoids confusing a completed waypoint popped *after* physics with the prior tick's submitted command. Complete native route/pose equality is checked independently across all ticks.

Before-source default vectors were captured by temporarily restoring the exact preserved `strategy.rs` and `world.rs`, with only a measurement test appended. Candidate bytes were then restored and verified. `baseline-vectors.log` records:

| Default fixture,180 ticks each | FNV over every World native state hash |
|---|---:|
| Automatic acquisition |1694027133613147386 |
| Queued movement |7925859477029664491 |
| Explicit Attack |1694027133613147386 |
| Script-limited turret/reverse-capable movement |13843545261982778773 |

The first and third fixtures legitimately share a vector because the explicit order chooses the same already in-range target as automatic acquisition. The separate out-of-range Attack positive control proves pursuit remains active. These four exact controls supplement the547 existing tests; they are not complete replay parity over every external scenario.

## Validation limits and environment

Rustfmt edition2024 passes for both changed files. Explicit root-relative scratch patch check/apply reconstructs both candidate contents; whitespace-error reverse check passes.

Strict Clippy is **not green on this native baseline**. Exact before-source and final candidate each produce124 matching Clippy diagnostic emissions across library/test compilation, with zero additions or removals after normalizing line offsets and comparing diagnostic codes/messages/source spans. `clippy-baseline.jsonl`, `clippy-candidate.jsonl` and `clippy-comparison.json` retain this evidence. Unrelated native warnings were not fixed or suppressed. New candidate lint findings found during development were corrected before that comparison.

Tests used `runs/ach-809/target` with dev/test debug info0 and `CARGO_INCREMENTAL=0`; source/cache ownership has been released. No release binary was built. The first broad test attempt lacked one deliberately omitted runtime test fixture, producing two resource-load failures; copying only its22020-byte baseline model fixture made all561 tests pass. `test-resource.json` records its hash and reason. No model directory or large model was copied or trained for this task.

World native ownership is a team side, not an ACH controller/mission epoch. This patch does not implement a capture system or ACH authority clearing; a later adapter must clear/reissue on its own controller/mission lifecycle. The existing obstruction metric iterates Attack orders and is not expanded here; its value cannot establish a priority target has a clear fire lane. Requested/selected target and range do not prove a launch, useful impact or superior target allocation. Full-BAR compatibility and any casualty claim remain unqualified.

## Portable handoff

The scratch source is a **real directory**, `runs/ach-949/minibar`, not a junction. Before copy, source hashes matched the ACH-948 inspected sibling. `baseline-source.json` records all73 copied files and hashes; copy size was2550306 bytes. Cargo files, src, tests and exact compile-time viewer/example includes were copied. No target, .git, broad models/data, sibling runs or unrelated resources were copied. The isolated Cargo.toml appends an empty `[workspace]` to avoid discovery of the enclosing ACH workspace; this build-only change is **excluded** from the native patch. Before bytes remain in `runs/ach-949/before/src`.

Patch: `runs/ach-949/nonpursuing-fire-target.patch`,42725 bytes, SHA256 **`b02955c2af732c218fc364f821fdd90041916826609d5b250d5c24fe8065f08d`**. Machine-readable source/before hashes and checks: `runs/ach-949/candidate-source.json`. Reconstruction: `runs/ach-949/patch-check` using explicit `git apply --directory` from ACH root.

| File | Before SHA256 | Candidate SHA256 |
|---|---|---|
| `src/strategy.rs` |`398bc7c706cad232b606a216fc8d0d27365731a1f780023585cedbc219a074f2` |`1247e5af32a39aa3b7de8bd8a56f57da1dff4187004502bac198cc322599bf95` |
| `src/world.rs` |`0f30ebdb2a70f6a64409b93c56638fc3221d952eda0d4e7e03867f74393d1611` |`9583f352a4748cab5e2fb74cbb01f0981f76d689f412cc7fc28934a3229b8e75` |

Unchanged `src/engine.rs`: `15bd8500814b050321667e9a52dd5010812589f854865cb1af8c5637374452e3`. All unowned copied source and inspected sibling source hashes were rechecked unchanged at packaging. Root owns review, source freeze, release/default parity, bootstrap plumbing and any later sibling application. No ACH core or adapter emits the new action yet.
