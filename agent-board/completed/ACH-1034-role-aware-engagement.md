# ACH-1034: Scout service and coordinated mixed-force commitment

Status: IMPLEMENTED / EVALUATED, opt-in and default off; see [report](ACH-1034-report.md). Owner: Claude (user assignment). Codex preserves this implementation scope and works on independent measurements/trainer preparation. User tactical review of the retained successful Raid, especially tick 508.

## User requirements

- A reconnaissance Flea preserves useful team line of sight while avoiding armed threats. It does not join the assault as another cheap damage unit. Attacking undefended economic targets and explicitly screening heavier forces are distinct permitted jobs, not automatic scout behavior.
- Damage opportunity is evaluated against the unit's resource value and expected loss risk. Reconnaissance also has information value for other units, so damage exchange alone cannot price a scout's contribution.
- A mixed force uses its capabilities together: the Rocketeer supplies a ranged opening shot, the Warrior provides the durable fighting front, and fragile short-range damage units take useful flanks when the force can support their engagement. Preserve separation, firing lanes and the existing guard against committing into overwhelming force. Do not stop an already exposed unit in enemy fire merely to satisfy synchronization.

## Verified replay and source facts

The reviewed recording is `runs/ach-1030/candidate`, frozen runtime ACH `0b835856ae3919c2`, seed 307, retained model subsequently qualified under current default runtime. The actual forward pair is a Pawn and a Flash. Both launch first at tick 509; the Rocketeer first launches at 624 and Warrior at 881. The Pawn dies at 568, before either support unit fires. At tick 508 the Pawn/Flash are approximately 176/180 from their current enemy Pawn (weapon range 180); the Warrior is approximately 943 away with range 325 and the Rocketeer 767 away with range 475. These are measured center distances, not a complete native firing-gate proof.

The replay uses Coordinated execution, without the optional approach pacer or explicit reconnaissance jobs. Initial ordinary squad membership is assigned in pairs by enumeration; plan roles derive from squad slot. Effective own sight is available in the adapter and v2 inputs, but the reviewed Flea is routed through the ordinary combat pipeline. The current reward scores mission completion, unit-count survival, protected asset, named Raid damage, time and order burden; it has no explicit resource-value exchange or useful sensing component.

Slots are initially ranked by squad health: Warrior/Rocketeer are Spearhead and Pawn/Flash are Support in this case. The earlier distant Flea engagement is lost at tick 137; the planner unconditionally changes Engaged to Commit, without checking support readiness. Direct/Commit then charges the nominal Support squad. Current combat positioning assigns independent range stations and does not enforce a heavy-front/ranged-support/flanker dependency. The Pawn/Flash separation is approximately 96.4 at tick 508, with minimum spacing 96 and no positioning blocks reported. The exposed problem is engagement ordering and role cooperation, not an observed station-allocation jam. At tick 522 the policy requests Screen, after the light units have already committed.

Native commands can arrange movement and firing opportunities, but do not currently guarantee opening-volley timing or force enemies to target the heavy unit. A proposed role contract must state what execution can enforce, rather than promising those effects from role names alone.

## Bounded next design

1. Trace the Flea's assignment, movement, firing and loss; identify which observed contacts it could usefully provide for the main force. Preserve the distinction between geometric sight reach and actual per-observer visibility/unique information.
2. Define explicit parent-issued jobs for recon, durable front, ranged opening support and flanking damage. Use declared jobs and capability facts rather than spawn order or unit-ID heuristics. Keep the full legal team observation for neural sensing features, and the appropriate member roster for combat geometry.
3. Replace unconditional collective commitment with a measurable readiness contract: opening weapon/target eligibility, durable front position, support arrival/firing feasibility, safe flanking approach and finite release conditions. Evaluate before light units enter hostile envelopes; preserve emergency escape, deadlines, authority and spacing. Inspect the existing approach pacer before proposing a replacement, since it deliberately releases exposed units and was not previously qualified as a general fix.
4. Reproduce this failure in focused tests and a declared matched replay comparison. Review participation timing, exposure before support, useful contact service and resource losses together with mission results. A target kill alone does not establish acceptable mixed-force behavior.

Do not change frozen scenarios, old reward/checkpoint semantics, source unit statistics or mission goals. E3 remains excluded. The next short implementation specification should follow this verified cause and the user's tactical requirements before restarting gradient or day-scale training.

## Claude read-only trace (2026-10-23)

See [ACH-1034-claude-trace.md](ACH-1034-claude-trace.md): Flea timeline, commit trigger at `platoon_plan.rs:574-581`, pacer limits and matched-replay metrics. Source-free trace. Implementation, tests and the 68-case evaluation are in [ACH-1034-report.md](ACH-1034-report.md).

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / EVALUATED, DEFAULT OFF. Owner: Claude.

[Role-aware engagement](ACH-1034-role-aware-engagement.md), [report](ACH-1034-report.md); opt-in `engagement_readiness: gated` stages non-front squads at a speed/range-parity standoff once outweighing defenders are observed and gates the engagement-end commit. Default-off parity exact on 68 cases (98,060 state hashes); 760 tests, fmt, strict Clippy pass. Cuts light-unit exposure before long-range fire 26%, but alone raises metal lost 12%; with an explicit recon job (Flea lost 54 to 0) vs recon alone: +3 goals, losses 106 to 99, metal -13%. No arm keeps 40/40 historical successes; not promoted. Receipt: [battery-summary](../../design-docs/experiments/ach-1034/battery-summary.json).

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

- Claude - ACH-1034 DONE for now (2026-10-23): no build or native run is active; my private Cargo target was removed. Source touched: `crates/ach-core/src/brains/platoon_plan.rs`, `crates/ach-core/src/runtime.rs` (opt-in `engagement_readiness`), new `crates/ach-core/tests/engagement_readiness.rs`, `tools/engagement-order-metrics.py` + test. Uncommitted in the working tree alongside Codex's gradient edits; nothing committed by me. Frozen evaluation runner: `runs/ach-1034/frozen/ach-runner.exe`.
