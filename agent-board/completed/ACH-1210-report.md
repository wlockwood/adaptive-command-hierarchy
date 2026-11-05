# ACH-1210 report: mechanical opening evidence, separated from normal decisions

Written for: root and the training/terrain agents who decide the next qualification contract. Status: delivered for review. Files (all NEW): `tools/opening_mechanical_evidence.py`, `tools/test_opening_mechanical_evidence.py`, `runs/ach-1210/mechanical-evidence.json`, this report. Pure offline: no Cargo, executable, preview, World, optimizer or network; no existing tool, input or result was edited; the shared index was not touched. The 20 frozen AR-06 refusals are copied unchanged and are neither relabelled nor promoted.

## Command and hashes
`python -I tools/opening_mechanical_evidence.py --qualification runs/ach-1208/curriculum-qualification-v2 --out runs/ach-1210` (writes a NEW directory; an existing one is refused).

| Artifact | SHA256 |
|---|---|
| `tools/opening_mechanical_evidence.py` | `443b7a4adb02008bdbf8d26eeae8035458d8c2fcb401b7cd052c32022e1e5c36` |
| `tools/test_opening_mechanical_evidence.py` | `b2633e1fc81051110e3246f238459e7d42d21b5f16cf637a5ac47aaa05b11955` |
| `runs/ach-1210/mechanical-evidence.json` (532,795 bytes) | `4fbc1c619470b096dfe5aa805b57b006a1d2a323c455eeb5a1616343a913e82e` |
| consumed `review-readonly.json` | `9d9256ac0d9e68f005b0e835725779af59dbf3193267392a52b0d27982916e46` (matches the diagnosis) |

## What it classifies (each finding says `recorded_fact`, `source_backed_inference` or `unknown`)
| Class | Meaning | Engine failure? |
|---|---|---|
| `predispatch_deferral` | `site admission:` NeedsReposition / NoRoute / UnsafeThreat (and any other non-admitted text, and `factory egress deferred:`), grouped per job with first and last tick | **false** by construction: a decision before dispatch |
| `submitted_native_rejection` | job rejected or a `rejected` event; ticks, requested position and facing, whether it was accepted; `native_reason` is always `unknown` because the compact result carries none | true |
| `full_work_unreleased_product` | `progressing`, progress >= 1, no Completed/Activated history at the horizon; plus a labelled inference listing own active bodies at or inside contact distance of the inactive product from the pinned catalog radii (the producer is excluded) | true |
| `exact_history_witness` | exact side/job/project/frame/tick Placed, Completed (at the job's completed tick) and Activated history; `factory_release` when the builder is a factory in the egress corridors, else `construction_completion` | false |
| `later_loss_after_release` | a lost job that has the exact witness: the release stands | false |
| `censored_pre_release_loss` | lost with no exact history: cause unknown | unknown |
| `completion_without_exact_history` | a `completed`/`activated` flag with no exact history, which is therefore **not** counted as a completion | unknown |
| `censored_or_absent` | unresolved evidence, missing jobs or egress proof, in progress at the horizon, no job with exact history | unknown |
| `identity_mismatch` / `malformed_input` | consumed identities not verified (all mechanical findings are then withheld) / unusable result; never an exception | unknown |

## Identity binding
For each orientation the review's recorded hashes of the consumed files are re-verified. The World and static input receipts (config, map, catalog, wind contract) and the prepared-plan hash must agree; the static result must be bound to that case's own `static-contract.json`; the case scenario, world-contract scenario, static source scenario and consumed World copy must be the same hash; and the registration contract must equal the review's. The World executable path and recorded identity are recorded, but the World binary and the static path tool are different executables, so their hashes are never compared, and the bytes found now are not proof of the bytes that ran (that needs root's frozen build receipt).

## Result on the 20 retained orientations (read-only)
Class totals: `censored_or_absent` 36, `censored_pre_release_loss` 1, `exact_history_witness` 868 (438 factory releases, 430 construction completions), `full_work_unreleased_product` **1**, `later_loss_after_release` 52, `predispatch_deferral` 37 (NeedsReposition 25, NoRoute 8, UnsafeThreat 4), `submitted_native_rejection` **2**. All 20 orientations verify identity.
- The one full-work product is orientation-05, side 0, job 14. The blocker inference names the tangent active armpw 4294967329, matching the diagnosis; no Completed/Activated history exists.
- The two native rejections are orientation-08 jobs 44 (side 0) and 1000044 (side 1), both with `native_reason: unknown`. Each carries a separate, labelled occupancy inference pointing at the opposite side's already-completed extractor at that exact position.
- The 37 predispatch deferrals are reported apart from these three real failures. This reproduces, from recorded events, the diagnosis's point that the blanket site-status rule mixes decisions with failures; it changes no frozen verdict.

## Discipline and its proof
The reader copies a whitelist of mechanical fields before any classification code runs. A test mutates economy, temporal, referee, objectives, health, shots and cost fields (synthetic data and the real orientation-05 result) and requires identical output. No layout is ranked, selected or promoted; orientations stay in review order; every entry has `qualification_receipt: null` and `fitness_access: none`.

## Verification
`cd tools && python -m unittest test_opening_mechanical_evidence`: **18 tests OK** (about 1 s). They cover synthetic actual-schema rows for exact factory release, later loss, loss without history, progress-1 unreleased product (with and without catalog or pose), predispatch deferral and admissions, native rejection without a reason (with and without occupancy inference), generic completion, truncated or wrong-tick or wrong-frame history, absent and unresolved evidence, malformed input and fitness immutability; a synthetic qualification directory for identity (changed result, swapped scenario, different registered contract, static result for another contract, World/static disagreement), report discipline and the CLI; and four read-only checks on the real retained results.

A mutation check with 12 deliberate breakages is **12 of 12 killed**: completed-tick equality, activation requirement, a manufactured native reason, deferral counted as failure, a fitness field copied, identity not withholding, the full-progress branch, a completed flag counted as completion, producer listed as blocker, frozen status overwritten, a later loss erasing the release, and the occupancy inference promoted to a reason. During development two of my own identity assumptions were wrong (the static result's contract hash is per case, and the static and World executables differ); the tool failed closed on the real data, which is how they were found.

## Limits
The blocker and occupancy findings are inferences from final-state geometry and retained history, not recorded reasons. Per-tick factory-power and release-state history is not retained, so no claim is made about earlier ticks. Raw native rejection text and the actor's contact snapshot at the rejection tick are not in the compact results, so whether the opposite extractor was legally knowable cannot be decided here. The tool classifies one qualification layout (World `result.json` plus manifest and static result); other result shapes need a reviewed adapter. It supplies no qualification, ranking or teaching label.
