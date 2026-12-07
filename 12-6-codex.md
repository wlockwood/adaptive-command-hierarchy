# Strategy v3 results — December 6–7

## Outcome: A3 NO-GO

The first preregistered Strategy v3 scout completed all 56 games: eight cases across four regimes and two terrain families, with baseline, identity, and five fixed doctrines for every case. The full matrix was independently re-audited. Its A3 gate failed, so no v3 training, development evaluation, sealed qualification, or promotion was performed. One of the two allowed scout iterations remains unspent: the first exposed several independent failures, and no validated change justified another 56 calls on the registered cases.

The subsequent instructions in `12-6-neon.md` made Scout 2 conditional on demonstrated multi-doctrine separation or a clear, fixable actuation block. Scout 1 met neither continuation condition, so that iteration cannot be run under the new goal. The next authorized branch is Phase B.

| Gate | Result | Requirement |
| --- | --- | --- |
| Baseline–identity parity | 8/8 exact | 8/8 exact |
| Full causal integrity | 46/56 arms | 56/56 |
| Regime oracle vs best fixed doctrine | +0.000 | At least +4.0 |
| Regime oracle vs baseline | +15.674 | At least +5.0 |
| Oracle objectives vs baseline | 49 vs 54 | At least baseline |
| Best leave-geometry-out classifier | 50% | At least 75% |

`fortify_defense` won the mean in all four regimes, so the per-regime oracle offered no improvement over that single fixed doctrine. All eight cases had early free polls, but neither fortified case showed a turret in any free identity poll. Of the ten integrity failures, nine had incomplete delivery audits and one other arm had a rejected extractor action at `(1504, 2672)` in `scout1-energy_crunch-01 / fortify_defense`; the saved record does not identify its placement cause.

The doctrine preferences did change realized production. Across the eight cases, `siege_push` completed 83 `armrock` units versus 38 for identity, while `fortify_defense` completed 59 `armwar` units versus 21 for identity. These totals count completed jobs even if the units were later destroyed; they do not overcome the failed scout gates.

The fortified fixtures also failed to produce the intended observation conditions. In `fortified_front-01`, two enemy turrets completed at ticks 2453 and 3198, but the identity actor never recorded a turret-bearing free poll. In `fortified_front-02`, the enemy's first extractor was deferred because the planned factory apron was blocked, and no enemy turret job was dispatched. The saved evidence does not establish why the first case lacked a disclosed turret contact.

The old Scout 2 placement issue received a separate previously exposed schema 2 diagnostic. It had zero rejections, but the extractor job at the old problem site was canceled before placement, so the same attempt was not reproduced and its cause remains unknown.

## Implementation and boundaries

- Added opt-in v3 typed hostile observations and five doctrine actuations across Strategy, Quartermaster, Factory, and Operations while retaining schema 1 and legacy policy paths.
- Added a pinned preregistration and seven-arm scout runner, plus independent evidence and NO-GO audits. The numerical six-arm v3 fitter is implemented and tested. The v3 training-capture CLI is not wired; A4 was gated on a passing scout and exhaustive preregistration of three new panels.
- The prior-input audit checked recorded manifest seeds and physical layouts, including the active registry, historical run inputs, archived data, retained worktrees, and review/build caches. Native seed derivations never retained in historical records remain unknown.
- The original 93 protected-file hashes matched after the scout. There were zero sealed calls. No disposable Cargo target was created; the shared E: Cargo target was retained.
- All task changes were committed on `main`; the pre-scout runner commit is `65f5ff04b` and the final independent-audit commit is `4bda0499c`. Unrelated pre-existing working-tree changes were preserved.

## Verification and handoff

- Locked offline Rust workspace tests: **3,553 passed, 14 ignored, 0 failed**. Log: `E:/ach/runs/hierarchical-strategy-v3-20261206/workspace-tests-wip.log`.
- Focused Python checks after the scout: **121 passed**. Log: `E:/ach/runs/hierarchical-strategy-v3-20261206/focused-python-post-scout-v3.log`.
- Full stop receipt: `E:/ach/runs/hierarchical-strategy-v3-20261206/A3-NO-GO.md`.
- Scout gate and native receipt: `E:/ach/runs/hierarchical-strategy-v3-20261206/v3-scout-1-native/gate.json` and `receipt.json`.
- Independent audit: `E:/ach/runs/hierarchical-strategy-v3-20261206/v3-scout-1-no-go-audit-v4/receipt.json`.
- Phase B proposal: `E:/ach/runs/hierarchical-strategy-v3-20261206/PHASE-B-PROPOSAL.md`. It recommends calibrated fast-sandbox PPO as a conditional first option, with matched MiniBAR transfer checks. At the time of that proposal, controlled unit-versus-turret exchange ratios had not been measured; whole-game losses were not presented as direct trade ratios.

## Phase B progress

The later `12-6-neon.md` instructions selected Branch B. The complete scout table is saved at `E:/ach/runs/hierarchical-strategy-v3-20261206/SCOUT-1-REPORT.md`, and the static-opening NO-GO is recorded in that run's `SUMMARY.md`.

The preregistered physical calibration spent 20 combat calls and four delivery calls, with zero sealed calls. Its machine receipt and report are `E:/ach/runs/hierarchical-phase-b-20261207/calibration-matrix.json` and `CALIBRATION-REPORT.md`. Each combat matchup has one seed on each of two synthetic terrain profiles; defending mobile units hold position. Delivery samples are censored when no assembly is witnessed, and two construction traces plus one release trace reached their capture limits.

For example, on the flat synthetic profile, four `armpw` cleared one `armllt` at tick 244 while losing 108 metal, and four `armrock` cleared it at tick 168 with no attacker metal lost. These are individual controlled observations, not stable trade rates: the one-seed 95% Wilson interval for each observed win is approximately 0.21–1.00. The delivery captures also showed wide observed release-to-assembly times; for `armpw`, 13 witnessed arrivals had a median of 30 ticks and a p90 of 2,569 ticks.

At the end of the initial attempt, the schema 3 prototype **had not passed the requested native smoke gate**; the later continuity follow-up below passed a fresh paired smoke. The corrected, instrumented four-style matrix is recorded in `E:/ach/runs/hierarchical-phase-b-20261207/reactive-smoke-v6/receipt-v2.json`: all four cases completed bootstrap, had exact baseline–identity physical-state parity and deterministic replay, and had zero rejected actions or resource-conservation failures. The parity comparison excludes policy telemetry and the arm name; identity polls made no overrides. The first three styles applied their defining doctrines; siege never had a legal opportunity to apply its defining doctrine. Candidate-side delivery audits were verified in two of four baseline cases, while the other two candidate audits and all four opponent audits were incomplete. The uninterrupted matrix measured 5.11 games per minute on the synthetic diagnostic layouts; this is not a training or transfer qualification.

A preregistered closer-start follow-up is saved in `reactive-smoke-v7/receipt-v2.json`. It produced a legal siege action and a verified candidate-side audit in the siege case, but the raider had no defining action and the delivery audits were otherwise incomplete. Its measured throughput was under concurrent Rust-test load. These cases were selected after earlier diagnostics and do not constitute held-out evidence.

Initial smoke batches exposed a raider selection bug, which was fixed with a regression test. Those batches and their spent-call ledgers remain under the Phase B run folder. The completed exposed legacy controls matched two schema 1 and two schema 2 reference results byte for byte. Final verification passed 3,553 Rust tests (14 ignored) and 142 focused Python tests; all 93 protected hashes matched. The receipt is `E:/ach/runs/hierarchical-phase-b-20261207/verification-final-v1.json`.

The scoped follow-up commits on `main` are `a183c24b5` for physical calibration, `15faa7748` for the scout-report generator, and `ff18aa268` for the experimental reactive opponent. At that point the foundation had a failed native smoke gate; the later continuity follow-up passed a paired diagnostic, not a qualification panel.

Four unreferenced discovery scratch databases and the task-owned Cargo target were removed. The discovery database and benchmark file referenced by retained evidence were preserved so the scout receipts remain reproducible.

## Schema 3 continuity follow-up

The failed smoke evidence exposed a request-revision mismatch: paid units kept their original admitted bindings while their still-live requests advanced to newer revisions. A schema 3-only path now accepts a fresh actor-visible delivery across a verified continuation of the same request, preserves the original binding for audit, and checks cancellation and the tighter deadline. Schemas 1 and 2 retain their prior path; passive combat-capture history is not used to choose the delivery.

The new, separately registered [paired smoke receipt](E:/ach/runs/hierarchical-phase-b-20261207/reactive-smoke-continuity-v1/receipt.json) **passed all gates**: four defining doctrines actuated, 4/4 physical-state identity comparisons and deterministic replays matched, both sides' delivery audits verified in all 12 runs, and there were zero rejected actions or resource-conservation violations. Throughput was approximately 4.69 games per minute. These were previously exposed diagnostic layouts and seeds selected for a paired comparison, not a held-out qualification panel; the earlier failed receipts remain intact.

Four exposed legacy controls again matched their schema 1 and schema 2 reference results byte for byte. Eleven focused Python suites passed 144 tests. The locked offline Rust workspace suite passed **3,556 tests, with 14 ignored and zero failures** across 312 test binaries. All 93 protected hashes matched, and the four changed runtime files matched the pinned native build. The final receipt is `E:/ach/runs/hierarchical-phase-b-20261207/continuity-followup/verification-final.json`.
