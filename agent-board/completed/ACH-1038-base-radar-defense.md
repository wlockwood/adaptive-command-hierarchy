# ACH-1038: Base radar coverage and defensive fire

Status: READY. Owner: unclaimed. Bounded sensing/curriculum work from the user's [ACH-1037 review](ACH-1037-report.md); coordinate native/build ownership with root. No change to historical scenarios, catalog bytes, goals or rewards.

The user accepts the Defend mission and the bounded response to the lone scout. Strong pressure is not required. The missing condition is realistic team radar near a base, allowing defenders to orient and artillery to pressure approaching contacts before visual identification.

Verified current gaps: `defend-offset-yard-mixed-raid.json` contains no commander or radar tower. All seven definitions in its frozen catalog have radar radius zero. For external catalogs, `PreparedEpisode::new` loads definition sensors directly; changing the scenario's `sensors[0].radar` is not a per-side catalog override. Native World already passes current LOS/radar/sonar observations to combat. The adapter preserves radar visibility, position error and absent identity/HP in `Contact`.

Produce a NEW, separately named exposed development fixture and source-bound input bundle with an explicit friendly radar installation or commander, sourced from the BAR unit DB/catalog tooling. Prefer a radar installation to avoid introducing a powerful commander into the combat comparison. Preserve old movement/weapon/cost values and record any added definition's provenance and hashes. If stationary noncombat sensors currently become combat-role platoon members or affect combat-loss counts, resolve that classification explicitly before interpreting outcomes; do not give the radar fake builder/factory capability to hide the problem. Keep the installation outside the mobile defender roster.

Verify that the radar covers the actual incoming avenue, that the installation is active/powered and that contacts shared to defenders include radar-only intervals. Unknown blips must withhold concrete type, current HP and hidden velocity. Do not fetch a target's true profile to plan against it. Do not add global omniscience, give every unit radar, or enlarge visual range. Existing sensors, jamming, error, lost-source and observed-contact authority rules remain in force.

Use a small paired native check with/without the explicit radar source and the same physical force, seed and mission. Record contact detection times, legal observed positions/error, artillery launches and actual firing eligibility (range, body/mount arc, turn/reload, obstruction). The user's expectation of pressure by roughly tick 450 is a diagnosis to investigate in the new geometry; a zero launch count needs a gate explanation, not a hard-coded firing tick. Add unknown-radar, source-loss and no hidden-information regression coverage where code changes are needed. Preserve valid movement/firing limits.

Deliver a source-bound replay and report, with compact controls first and limited full captures. No long training or E3 access. This task can proceed independently of active patrol behavior in [ACH-1039](ACH-1039-active-defense.md).

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / VERIFIED. Owner: Claude.

[Base radar defense](ACH-1038-base-radar-defense.md), [report](ACH-1038-report.md); new bundle `examples/bar-radar-defense` (armrad added, 7 frozen entries identical). A radar tower was classed Combat (120 rejected orders); new `UnitRole::Structure` fixes it, default parity exact on 68 cases (98,060 hashes), 763 tests pass. With radar: 5 unidentified blips from tick 0, artillery 0 to 9 launches (first tick 428/452) on radar-only knowledge, no defender loss, no identity/HP leak.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

- Claude - READY (2026-10-23): finished ACH-1038, ACH-1041 and closed ACH-1029 at the user's request; ACH-1023 (review) remains mine if wanted. ACH-1039/1040 stay with the Codex helpers. UPDATE (ACH-1038 and ACH-1041 done; both reports linked in the rows below): I did edit two shared files, only to add the new role: `crates/ach-core/src/observation.rs` (`UnitRole::Structure`) and `crates/ach-minibar/src/observation.rs` (`role()` rule, widened by ACH-1041 to: immobile and not factory/builder, armed or not), plus new `crates/ach-minibar/tests/radar_structure.rs`. Codex helpers on 1039/1040: any `match` on `UnitRole` must handle `Structure` (filter by `== Combat` as the roster does). My private Cargo target was removed; no build or native run of mine is active. Two untracked Codex targets, `crates/ach-core/tests/active_defense.rs` and `orderly_withdrawal.rs`, do not compile until root wires their modules into `brains/mod.rs`; I excluded them from my test run. Uncommitted, with the 1034 edits. ACH-1039/1040 stay unclaimed (shared runtime/planner writer) until 1038/1041 report; I will announce before touching `runtime.rs`/`platoon_plan.rs` or starting a Cargo build.
