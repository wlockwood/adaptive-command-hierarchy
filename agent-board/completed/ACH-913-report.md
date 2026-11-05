# ACH-913: candidate-local stationary-peer turn check

Status: **isolated candidate ready for root freeze and first native qualification**. No native episode or release build was executed by this task. No main-checkout source or MiniBAR source was edited. Root retains promotion/integration decisions.

The candidate adds explicit `travel_prediction: "turn_checked"`. Nominal and TurnAware retain their existing code paths; focused separated v3 transit retains its existing physical detours and useful firing yields. The new checker operates only on an already proposed no-focus nominal avoidance whose nominal chord clears an observed stationary peer but whose actual hull turn predicts a spacing conflict.

## Baseline, ownership and packaging

- Isolated worktree: `runs/ach-913/wt`, prepared by root at base `619163c` with all 141 qualified source/fixture bytes restored from ACH-912. Baseline archive SHA256 `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`.
- Exactly eight owned paths: three core implementation files (`runtime.rs`, `combat_positioning.rs`, `travel_separation.rs`), `tests/motion_config.rs`, runner `artifacts.rs`, both motion-preparer Python files, and new `crates/ach-core/tests/fixtures/ach909-close-pass.json`.

```text
crates/ach-core/src/combat_positioning.rs
crates/ach-core/src/runtime.rs
crates/ach-core/src/travel_separation.rs
crates/ach-core/tests/motion_config.rs
crates/ach-runner/src/artifacts.rs
tools/prepare-motion-experiment.py
tools/test_prepare_motion_experiment.py
crates/ach-core/tests/fixtures/ach909-close-pass.json
```

- All unowned baseline source/fixture hashes remain unchanged. The MiniBAR dependency junction is read only and was not followed for writes or deletion.
- Patch: `runs/ach-913/turn-checked.patch`, SHA256 **`be1cd0c1063540f5d43f6b887c39616d2fa45ad15ccaf46108b2e9830192a7a0`**. Exact per-file before/after hashes and base receipt are in `runs/ach-913/candidate-source.json`. `package.py` verifies the frozen baseline and creates the focused patch without Git mutations.
- The complete legal-own tick375 fixture is copied into the owned tests directory and included by a relative source-tree path. It is 18,759 bytes, SHA256 `ede3a7a2bfe8df0dd5ec9ca9469a40338f42875aa0834682cd6b5d7b7e78fdc7`. Compilation does not depend on ignored `runs` evidence.

## Mechanism and bounds

1. Existing nominal allocation, avoidance search and outer waypoint extension run unchanged. If no nominal waypoint exists, the checker invents no route.
2. The positioner then assembles the **actual outgoing** stop/goal for every reservation from the current proposal, station arrival/stop latch, owner/epoch and final nominal waypoint. A protected or `r.fixed` member with an outgoing Move remains a moving reservation. Unknown outgoing commands disable the check rather than becoming fictitious stationary peers.
3. All reservations need valid legal own heading, adjacent realized velocity and ground catalog movement facts. A primary stationary peer additionally needs an outgoing stop and **exactly zero observed velocity**. Slow creep and a braking/coasting cancel are not classified as stationary. Aircraft or missing facts retain nominal output.
4. The check activates only when the emitted nominal chord would meet the unchanged desired clearance while its physical turning path would miss it around such a peer. It uses the existing 1.25-second collision-free forecast. The positive actual execution cadence must fit inside that bound (1–37 ticks at 30 Hz); zero or longer cadences retain nominal output. No interval is silently clamped or claimed covered.
5. The same ten existing angle candidates are evaluated against **every actual outgoing reservation**. Candidate length uses the existing extended-goal bound. A checked point ends at its closest projection toward the original station; both endpoint and predicted physical endpoint must strictly reduce station distance. Existing authority, map/body margins, movement/forward limits, threat chord and curved-path guards apply.
6. A replacement must improve the existing physical all-peer `Score` (minimum normalized clearance, then future deficit exposure). It cannot introduce another peer's desired-spacing deficit or worsen an existing deficit. Sorted accepted paths reserve their actual replacement before later IDs are checked.
7. The checker runs **after the outer extension**, and no later extension follows. The tested and issued destination is therefore the same point. Stations, parent-plan logic, squad ownership, authority/lifecycle, goals and resources are unchanged. No new stop, wait, hold lease, timer or hysteresis is introduced.

If no candidate improves the bounded score under those guards, the nominal waypoint remains. This is a local search-quality experiment, not a complete safety planner. Terrain, routing topology and collision impulses remain outside the motion model. Desired clearance is unchanged; a best available improvement may still miss it.

## Captured fixture and RED/GREEN

The portable fixture preserves every own reservation and its observed pose, motion, station, command, ownership and mission authority. It reconstructs the no-focus positioner from recorded stations, not merely a two-unit geometry helper.

RED (`red.log`): the actual positioner emitted the captured Shellshocker nominal goal `(1503.9624,1192.4387)` and source physical forecast clearance **79.2945** against the parked Blitz. ACH-909's approximate 79.4853 port used the residual near-goal Move; this test correctly uses the positioner's actual outgoing Cancel and zero observed velocity. An initial fixture-ID string parsing failure was corrected before recording this behavioral RED.

The first strict ≥96 candidate attempt revealed that **no existing-angle progress-bounded candidate satisfies all peers**. The opposite-side pair-only candidate that clears the Blitz creates a Centurion crossing. Root explicitly approved reranking by the existing bounded Score rather than inventing a lower acceptance floor. The final test asserts actual improvement, unchanged stations/ownership, strict emitted station progress, and preservation of every peer's current deficit. Reverting the check would retain the baseline clearance and fail the improvement assertion.

GREEN (`actual-375.log`): actual emitted goal **`(1414.7920,1048.4435)`**, clearance **79.2945 → 90.0182**. Original station distance **342.4426 → 330.7741** at the issued endpoint. Normalized minimum score improves approximately **0.82598 → 0.93769** against the unchanged 96-unit target. This is a partial forecast improvement, not a 96-unit guarantee and not native evidence.

| Shellshocker against actual outgoing peer | Before | After | Desired |
|---|---:|---:|---:|
| Pawn 4294967296 | 230.2018 | 222.7154 | 96 |
| Blitz 4294967297 | 79.2945 | 90.0182 | 96 |
| Rocketeer 4294967298 | 282.3127 | 281.5411 | 96 |
| Centurion 4294967299 | 115.1565 | 114.9376 | 96 |
| Pawn 4294967300 | 322.8001 | 323.3329 | 96 |

The helper guard test independently exercises authority, map margin, movement bound, forward plane, curved threat avoidance, protected own unit, fixed-but-moving peer, coasting cancel, unknown outgoing goal, missing motion and absence of a proposed avoidance. Positioner tests also cover terminal/lost-authority state, unknown extra live member, supported nondefault cadences, and exact nominal output retention when the narrow gate is unavailable.

## Configuration and evidence disclosure

`TurnChecked` is a strict serde enum option. Default Nominal remains omitted and byte stable; historical execution rejects the new nondefault option. Runner configuration fingerprints bind its serialized value. Existing executor/bundle identities are preserved and the manifest explicitly discloses **`stationary-peer-turn-check-v1`**, per side, alongside `surround-transit-v3` when selected. Existing Nominal/TurnAware override disclosure stays unchanged. The preparer accepts `--mode turn-checked`, changes only the learner's prediction plus Stable ordering, preserves opponent/resources and records effective flags.

## Validation and next gate

Used shared ACH-809 debug target with dev/test debug symbols disabled, touched isolated Rust files before cache reuse, and serialized Cargo invocations. Source/fixture checks passed:

- Core library: **80 passed**; includes existing Nominal/TurnAware physical helper tests and all v3 regressions.
- Public motion configuration: **5 passed**, now covering the third mode and historical rejection.
- Public separated-transit suite: **11 passed**, including ordinary no-focus byte identity and prior successful crossing/hold/lifecycle tests.
- Runner identity unit tests: **4 passed**, including all existing executor combinations, default identity bytes, v3 disclosure and new mode fingerprint/disclosure.
- Motion-preparer tests: **15 passed**, including learner-only new-mode freezing and existing modes.
- Strict core Clippy (`--lib --tests -- -D warnings`) and rustfmt checks on changed Rust files passed. `cargo fmt --all` cannot resolve the nested read-only dependency junction as a workspace member, so formatting was applied/checked directly to the owned files; no dependency/source workaround was made.

Logs are under `runs/ach-913`. Final available disk at packaging was approximately 1.26 GiB. No native or release evidence is claimed.

Root's next authorized sequence remains: freeze this exact source; run **one native C1/ringed43 TurnChecked + separated v3** against the frozen Nominal v3 control, preserving Stable/Assigned/All/model/opposition/goals/resources. Require all pre930 pairs >75 or a clearly reported cohort improvement, **no added casualty and no slower retained objective**. Report rejection before any broader matrix if that first gate fails. The rejected global TurnAware result in ACH-909 remains a warning that better local geometry alone does not establish a better mission outcome.
