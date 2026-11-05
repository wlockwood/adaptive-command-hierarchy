# ACH-884: bounded preserved actor postselection

Status: COMPLETE bounded external review. **No candidate qualifies.** Fifteen raw actors fail positive safety guards; the sole guard-passing actor fails development qualification. No promotion or full captures.

Owned paths: `runs/ach-884/` and this report only. No shared source/build/trainer-config/optimizer/raw-best/board-index/Git changes. Archived actors are copied byte for byte; their float parameters are not rewritten by Python JSON serialization.

## Measured result

The root-ready runner SHA-256 is `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100`, copied byte for byte into this review after explicit authorization. Its source archive/receipt are the root's `runs/ach-882/ach-source.zip` and `source-receipt.json`; their hashes are captured in [root-ready.json](../../runs/ach-884/root-ready.json). All evaluation uses coordinated, turn-aware, stable ordering, Assigned, All, surround_transit Off, with no override enabling its new transit behavior.

The fixed review completed **80 metrics-only native episodes**: ten reference cells, 64 positive-guard cells for all sixteen raw actors, and six development cells for the one guard-passing actor. Maximum concurrency was two native workers. The 1 GiB disk guard remained satisfied. There were zero native order rejections and zero actual actor/referee completion disagreements; four requested goals failed. No full replay or participation/spacing claims follow from these compact measurements.

The newly run turn520 reference passes all ten cells. Its Raid first-success sum is **7207 ticks** across favorable7/19, moderate7/19, and development Raid31/43. These are first referee-success times, not total episode length:

| Reference case | Seed 7 or 31 first success / losses | Seed 19 or 43 first success / losses |
|---|---:|---:|
| Favorable training Raid | 948 / 1 | 974 / 1 |
| Moderate training Raid | 1383 / 1 | 1347 / 4 |
| Development Raid | 1276 / 1 | 1279 / 1 |
| Development Defend | 1800 / 0 | 1800 / 0 |
| Development Withdraw | 837 / 0 | 837 / 0 |

The Withdraw episodes still last 1350 ticks because the opposition continues. Their clock837 is not a new-model improvement: it is the reference's side-specific success time under this metrics run.

All sixteen raw actors are rejected. The following table lists every failed guard cell; cells not listed passed their per-cell guard. `F` means favorable, `M` moderate, suffix is seed, and `+N` means additional combat losses relative to its same-cell reference.

| Raw iteration | Guard rejection cells | Development disposition |
|---|---|---|
| 2477 | F7 +1; M7 +1 | Not run |
| 2688 | F7 +1 | Not run |
| 2854 | None | Raid31 +3; Raid43 goal fails and +5 |
| 2977 | M7 +3 | Not run |
| 3115 | F19 +1; M7 +1 | Not run |
| 3239 | F7 goal fails | Not run |
| 3399 | F7 +1; F19 +2; M7 +3 | Not run |
| 3520 | F7 +1; F19 +1; M7 +2 | Not run |
| 3656 | F7 +1; F19 +1; M7 +3 | Not run |
| 3782 | M7 +1 | Not run |
| 3947 | F7 +1; M7 +1 | Not run |
| 4064 | F7 +1; F19 +1; M7 +1 | Not run |
| 4201 | F7 +1; F19 +1; M7 +3 | Not run |
| 4322 | F7 goal fails; F19 goal fails; M7 +1 | Not run |
| 4490 | F7 +1; F19 +1; M7 +2 | Not run |
| 4618 | M7 +3 | Not run |

There are **31 extra-loss cells** and **12 faster-but-costlier cells**, all rejected. For example raw3656 finishes favorable7 at clock762 versus reference948, but loses two units versus one. Raw4618 finishes favorable7/19 at 766/772 with one loss each, but moderate7 costs four lives versus the reference's one, so its favorable speed cannot buy qualification.

Raw2854 is the only actor to pass all four positive guards. Its favorable7/19 clocks regress by +78/+54 with equal casualties; moderate7 improves by24 with equal casualties and moderate19 improves by33 with three fewer losses. It then adds three casualties in development Raid31 (clock1753 versus1276, +477) and fails development Raid43 at the episode1980 deadline, with six losses versus one. Defend and Withdraw clocks/losses remain equal to reference. Its partial safety gains therefore do not establish a usable or faster candidate. No missing failed-goal clock was replaced by the episode horizon to manufacture a speed total.

The complete [guard clock/loss table](../../runs/ach-884/guard-table.md), [all per-cell results, deltas and rejection reasons](../../runs/ach-884/result.json), and [per-actor assessments](../../runs/ach-884/assessments) preserve every observed slowdown and casualty change. The raw reason label `actor_referee_disagreement` in four failed-goal rows means the both-completed eligibility check failed; in those rows both actor and referee are incomplete, so it is **not** a literal disagreement. [verification-after.json](../../runs/ach-884/verification-after.json) explicitly records the corrected literal-disagreement count of zero.

## Fixed cohort and inputs

Preparation at 2026-10-21 14:22:18 UTC froze 16 evenly spaced archive-index selections from the 65 complete actor/receipt pairs then present in ACH-875's **turn-aware-success-time** archive. The deterministic rule includes first/last and rounds equally spaced indices to the nearest integer, half up. Later archive arrivals will not change the cohort.

Chosen completed iterations: **2477, 2688, 2854, 2977, 3115, 3239, 3399, 3520, 3656, 3782, 3947, 4064, 4201, 4322, 4490, 4618**. These are periodic raw actors, not trainer-selected incumbents. The explicit turn520 initializer/reference has SHA-256 `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1`.

The cohort, complete enumerated source population, selected indices, actor hashes, and criteria are recorded before outcomes in [cohort.json](../../runs/ach-884/cohort.json), SHA-256 **`b1c5cf757ee40e82cedb83f62d83c219552ff09e40878c3deee3de5587eb4f43`**. Every selected actor hash matched its archive receipt, and each receipt's run/launch identity matched the source run. All 48 frozen evidence/input files passed a fresh SHA-256 closure check after preparation.

The task copies the source run's frozen favorable/moderate training Raid scenarios and three development scenarios, plus map/catalog bytes, original source copies, launch receipt, original preparation receipt and PPO config. Scenario/map/catalog/model hashes are checked against the frozen launch and output receipts. Effective scenarios change only input locations and explicit side-zero mode defaults: coordinated, turn-aware, stable ordering, Assigned, All, surround_transit Off. Side one's source configuration is unchanged. The current-source executor is deliberately separate from the original archived training executor.

## Frozen preparation and execution protocol

[review.py](../../runs/ach-884/review.py) supports `prepare` and `execute`. Preparation refuses to replace an existing cohort. Native execution required an explicit JSON receipt with `root_ready: true`, `runner: ABSOLUTE_PATH`, and `sha256: EXACT_HASH`. It verified/copied that executable into this task's frozen directory, bound the script/cohort/authorization hashes, and launched at most two metrics-only native jobs concurrently. The 1 GiB free-space guard ran before execution and before each native job. No runner was copied or launched during the preparation phase.

The reference must first qualify on all four positive Raid cells (favorable/moderate seeds7/19), then six ordinary development cells (Defend/Raid/Withdraw seeds31/43). If its requested retained goals or actor agreement fail, this review stops rather than claiming old-runtime competence transfers automatically.

Each raw actor receives all four safety guards first. Only an actor passing all four proceeds to the six development cells. Every cell requires matching requested retained goal success, actor/referee completion agreement, an available first-success clock, zero rejected orders, and combat losses no greater than the matching current-runtime reference cell. CLI failures abort as invalid evidence; resolved opposition/build identity must match the reference. No mean can offset a failed goal or extra death in another cell.

The results retain per-case episode/first-success time deltas, casualty deltas and rejection reasons, including explicit faster-but-costlier rejection labels. External candidate eligibility requires all ten cells safe and a strictly smaller sum of the six Raid first-success ticks than the reference. The deterministic final ranking is summed Raid ticks, then actor ID. None reached that ranking. An eligible result would remain an **unpromoted external review candidate**, never a replacement raw training winner. Full replay/participation/spacing follow-up needs root approval after metrics.

## Preparation verification and limits

- `python runs/ach-884/review.py prepare`: completed, sixteen raw models plus reference frozen; no native process launched.
- Python AST parsing and explicit cohort/input SHA closure checks passed; four guards and ten total cells confirmed.
- Before authorization, `python runs/ach-884/review.py execute` correctly refused with `execute requires --root-ready-receipt`; no metrics output existed at that stage.
- After authorization, `python runs/ach-884/review.py execute --root-ready-receipt runs/ach-884/root-ready.json` completed all eighty bounded jobs. [execution-receipt.json](../../runs/ach-884/execution-receipt.json) binds the exact cohort/script/root authorization and executable hashes.
- `python runs/ach-884/summarize.py` independently verified frozen input/model/receipt/source hashes, eighty metrics files, zero rejections, the unchanged cohort and original archived model/receipt bytes, original frozen launch/input/receipt/PPO bytes, and root source archive/receipt. It wrote the final verification receipt and full guard table without native execution.

This is ordinary postselection on exposed positive-training/development regression cases, not sealed transfer evidence. No assessment/transfer inputs were read. Only this prespecified sixteen-actor cohort was reviewed; failure to find a safe faster candidate does not prove that no other preserved or future actor could qualify. Original training/RNG/optimizer/raw-best artifacts were not changed, and no production defaults or model were promoted.
