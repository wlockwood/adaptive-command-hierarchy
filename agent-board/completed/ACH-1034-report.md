# ACH-1034 report: scout service and readiness-gated commitment

Owner: Claude (handed over by Codex, 2026-10-23). Status: **implemented, tested, evaluated; opt-in, default off, not promoted.** E3 untouched. Frozen scenarios, rewards, checkpoints, unit stats and mission goals unchanged.

## What changed (all default off)

- `BotConfig.engagement_readiness: off | gated` ([runtime.rs](../../crates/ach-core/src/runtime.rs); omitted from serialization when off, so default manifests and fingerprints keep their bytes). Passed to `PlatoonPlanner::update_with_options`; `update_with_execution` is unchanged and delegates with Off.
- [platoon_plan.rs](../../crates/ach-core/src/brains/platoon_plan.rs), Direct Raids only (named-target Destroy, `Reposition` permitted, at least two squads):
  1. **Standoff staging.** A non-front squad (anything but the strongest squad, slot 0) is held at a distance from the objective at which it reaches its own weapon range when the front reaches its own: `standoff = squad_range + squad_speed * (commit_distance - front_range) / front_speed`, with `commit_distance = 1.5 * longest range` (the existing lead-close distance). Inputs are legal own-unit range and speed only. In the reviewed Raid this is about 893 units against the old 160 trail.
  2. **Trigger.** Staging applies only after armed defenders outweighing that squad's health have been legally observed (peak of current armed contacts' profile health times health fraction, kept for the plan, so it survives the observer's death). No observed defense, no staging.
  3. **Commit.** When a shared engagement ends, the old code always committed. Gated, it commits only if the front is within commit distance, the gate released, or no non-front squad is outweighed; otherwise the stage returns to Approach/Staging. The gated Approach timeout becomes the 45 s cap instead of 240 ticks.
  4. **Finite release.** Front within commit distance, deadline within 150 ticks, 1,350 ticks (45 s, the pacer cap) of staging, or a squad with a member already inside a known armed contact's range plus 40 (never stopped in fire). Release is latched for the plan.
- Reconnaissance needs no new code: ACH-1032's explicit scout jobs (named spawn `recon-side-0`, evasive policy, fixed-orbit control) already keep the Flea out of the assault. This task only measured them with the gate.
- [tools/engagement-order-metrics.py](../../tools/engagement-order-metrics.py) (+ [tests](../../tools/test_engagement_order_metrics.py)): offline per-run exposure, first long-range fire, exposure before long-range fire, resource losses. Analysis-time unit classes only.

## What execution can and cannot enforce

Enforced: where non-front squads wait and when they are released (anchors, formation mode, stage), with the unchanged positioner, spacing, authority and emergency paths. **Not enforced:** opening-volley timing, which enemy targets whom, and a flank lane. Squad membership is still the existing enumeration pairing; "front" is the strongest squad by live health, not a declared per-unit job. Declared per-unit jobs for opening support and flanking damage and a real flank geometry are **not implemented**; the gate only delays the fast squad until it can arrive with the front.

## Verification

- 11 new planner tests ([engagement_readiness.rs](../../crates/ach-core/tests/engagement_readiness.rs)) reproduce the failure (ungated end of engagement commits with the front far away) and cover parity standoff, latched defense, exposure release, finite hold, urgency, missing speed facts, non-Raid/non-Direct plans, default serialization and Off equal to the original planner. A mutation that disabled the exposure release failed its test.
- Workspace: 760 Rust tests pass, 1 ignored (one unrelated `ach-runner` baselines test collided on a temp directory name in the first run and passed on rerun), `cargo fmt --check`, strict `clippy -D warnings`, release build. Cargo used a private target directory.
- **Default-off parity exact:** on the 68 exposed cases the new build and the frozen HEAD runtime (ACH 048df901e0af2dcd) give identical per-tick state hashes (98,060 entries), summaries and engine actions.
- Frozen evaluation runner: `runs/ach-1034/frozen/ach-runner.exe`, SHA256 in [battery-summary.json](../../design-docs/experiments/ach-1034/battery-summary.json).

## Evidence: 68 consumed exposed cases, retained model, four arms

Full captures, zero process/transport errors, zero rejected orders. Same cases, only opt-in fields differ. Descriptive; there is no noise-floor control and small perturbations visibly cascade (the first gated variant on the reviewed Raid lost 2 units, the final one 4).

| Arm | Goals | Unit losses | Metal lost | Short-unit exposed ticks before long-range fire | Fleas lost |
| --- | --- | --- | --- | --- | --- |
| Off (retained) | 52 | 134 | 7,786 | 38,240 | 54 |
| Gated | 54 | 148 | 8,720 | 28,168 | 54 |
| Recon (fixed orbit) | 50 | 106 | 9,048 | 32,887 | 0 |
| Recon + Gated | 53 | 99 | 7,900 | 27,196 | 0 |

New 28 / historical 40 splits: Off 12 and 40; Gated 15 and 39; Recon 14 and 36; Recon + Gated 17 and 36. Metal lost, new 28 / historical 40: Off 5,468 / 2,318; Gated 5,036 / 3,684; Recon 5,606 / 3,442; Recon + Gated 4,348 / 3,552.

Reading:

- **The mechanism does what it is built to do.** Gating cuts light-unit exposure before long-range fire by 26% (lower in 34 cases, higher in 9). With a recon job it is 29% below Off.
- **A declared recon job saves the Flea in all 54 cases that have one** (54 lost without, 0 with). Contact freshness and unique-information value are ACH-1035's measurement, not shown here.
- **Reducing early exposure does not reduce losses on its own.** Gated alone loses more metal (+12%), almost entirely on historical Raids where fast units arriving early were rewarded (Pawn deaths 12 to 26; for example ringed-nest zplus128 went from 1 loss to 5). The gate is only a net gain in combination with a recon job: against Recon alone, Recon + Gated has +3 goals, 99 vs 106 losses, 13% less metal, 17% less exposure; lower metal in 14 cases, higher in 10, equal in 44.
- **Historical retention fails.** Recon itself loses 4 of the 40 historical successes (ACH-1032 already flagged this), and Gated alone loses 1. No arm keeps 40/40, so none can replace the retained default.
- Reviewed seed-307 Raid (tick 508 case), one run each: Off 185 metal, 3 losses, done tick 1633, 266 short-exposed ticks before long-range fire; Recon 284, 3, 1453, 0; Gated 305, 4, 1225, 70; Recon + Gated 110, 1, 1369, 0. Low-sight Raid is not fixed by any arm (goal fails in all four; Gated worsens the recon variant, 2 to 3 losses). One compact gated run reported a completion disagreement (actor vs referee).

## Conclusion and next step

The unconditional commit and the early fast-squad arrival are real and measurable, and the gate removes much of the exposure-before-support. But a fixed parity standoff applied to every outweighed case costs the cheap units the early-arrival benefit they have in other Raids. Recommended: keep `engagement_readiness` off by default and unpromoted; do not restart gradient or day-scale training on it. Next candidates, in order: (1) make the gate a learned or per-case choice (a policy option or an explicit order field) so it is used when the front is the damage dealer; (2) test ordering-only variants (release at front's firing range rather than commit distance) against the same 68 cases; (3) declared per-unit jobs and a flank lane, evaluated with the same metrics. Any extra evaluation should use new, separately frozen cases because these 68 are consumed.
