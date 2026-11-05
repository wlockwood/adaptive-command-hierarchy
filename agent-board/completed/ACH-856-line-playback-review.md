# ACH-856: visible Line pilot review

Status: DONE bounded playback and measurement, 2026-10-21. Owner: Codex playback helper. No source, build or training changes.

The seed-31 Line pilot preserves a wider physical front longer and shows fewer lateral order crossings and idle ticks than the same-model Assigned control. It still contracts into a compact formation before the main engagement. It is not a rigid six-unit row, and not all six main units fire.

## Playback and common-window comparison

Captured continuous 4x playback of [Line seed 31](../../runs/ach-851/handoff/nominal-line1-31/replay.html), 32 sequential samples from tick 30 through terminal tick 1,297. Inspected six screenshots spanning initial advance, staging, approach, combat and completion. [Capture evidence](../../runs/ach-856/ach856-line/playback.json). Also captured the Assigned control at continuous 4x, 36 samples through tick 1,435, and inspected three early/staging frames for visible comparison. [Control capture](../../runs/ach-856/ach856-assigned/playback.json). Direction arrows visibly change as the compact force approaches and surrounds; arrows alone are not firing evidence.

Compared actual referee positions at every tick in the common 0..700 window against [same-model Assigned seed 31](../../runs/ach-851/handoff/nominal-line0-31/replay.html). Both use the selected iteration-6,479 weights. The motion population is the six original main units, excluding the detached Flea. All six remain alive throughout this measurement. Width is maximum minus minimum world z, the lateral axis for this eastward raid; crossings count reversed initial z order with a 0.001-unit tolerance. Idle means actual per-tick displacement <=0.1 world unit, not an inferred Stop command.

| Physical measurement, ticks 0..700 | Assigned | Line |
| --- | ---: | ---: |
| Initial lateral width | 825.0 | 825.0 |
| Width at tick 200 | 549.5 | 690.0 |
| Width at tick 300 | 360.1 | 602.0 |
| Width at tick 400 | 205.5 | 351.2 |
| Width at tick 700 | 225.2 | 223.7 |
| Maximum simultaneous initial-order inversions | 9 | 5 |
| Frames with any initial-order inversion, of 701 | 504 | 337 |
| Inverted pair-frame count | 2,392 | 1,155 |
| Idle unit-ticks, of 4,200 intervals | 108 | 73 |
| Sum absolute lateral travel, world units | 2,800.5 | 2,355.1 |
| Sum absolute forward-axis travel, world units | 7,740.4 | 7,959.6 |
| Sum actual path distance, world units | 8,679.8 | 8,907.7 |

These are observed physical positions, not preferred station coordinates. Line reduces lateral travel but increases total path distance in this window; no general path-efficiency claim follows. The window includes Shellshocker's first launch at tick 663, so it is an early-advance comparison rather than entirely precombat.

The observer audit, including alive combat units on side 0, finds no pair below 80 units and no two centers covered by one radius-37.5 disk in either 0..700 replay. Minimum observed pair distances are 80.49 Assigned and 82.08 Line. Those are sampled center geometry measures, not damage predictions or proof of projectile safety. Full-run Line eventually has two-center disk exposure for 130 tick intervals (4.33 seconds); the clean early window does not extend to the entire engagement.

## Actual firing and yaw

Native cumulative launch counters in the Line replay show:

| Original main unit | First observed launch tick | Observed launch events through 1,297 |
| --- | ---: | ---: |
| Pawn 4294967296 | none | 0 |
| Blitz | 953 | 39 |
| Rocketeer | 840 | 4 |
| Centurion | 938 | 36 |
| Pawn 4294967300 | none | 0 |
| Shellshocker | 663 | 5 |

Thus four of six main units launch weapons, while both Pawns survive without a recorded launch. The detached Flea launches three events and is the sole side-0 casualty. A launch event is not a hit or a kill; no damage attribution is inferred.

The catalog-backed audit checks actual Shellshocker weapon-heading relative to hull-heading across all 1,298 frames. Maximum absolute relative yaw is 89.908 degrees against its 90-degree physical halfwidth, with zero violating samples. This validates the exported actual yaw on this replay, not every mount or other unit's unspecified limits.

## Outcome and scope

Line seed 31 wins at tick 1,297 with one loss and all six main units alive, versus same-model Assigned 1,435/one loss and previous-user-model Assigned 1,327/one loss. The coordinator's seed-43 pilot is Line 1,375/two losses versus same-model Assigned 1,405/one loss. The improvement is therefore not globally casualty-safe. This old-weight execution experiment does not demonstrate a gain caused by the new time-only reward; any newly trained profile must earn its own matched improvement.

Evidence: [motion calculation and definitions](../../runs/ach-856/measure.py), [paired physical measurements](../../runs/ach-856/matched-motion-0-700.json), [Assigned window audit](../../runs/ach-856/assigned-audit-0-700.json), [Line window audit](../../runs/ach-856/line-audit-0-700.json), [Line full firing/yaw audit](../../runs/ach-856/line-full-audit.json). Audit files retain input and analyzer hashes. No promotion or uniform tactical gain is established.
