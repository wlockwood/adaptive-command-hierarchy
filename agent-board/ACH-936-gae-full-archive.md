# ACH-936 matched GAE full archive screen

Status: **all1290 cells completed; no changed GAE actor passes all safety gates, and no faster-safe actor qualifies.** This is exploratory development screening, not sealed evaluation, a promotion or new training.

| Full raw-archive result | Initial-reference arm, ACH-924 | Matched GAE arm, ACH-936 |
| --- | ---: | ---: |
| Archived actors / ten-cell evaluations | 129 /1290 | 129 /1290 |
| All requested goals + actor completion | 46 actors | 102 actors |
| All fixed safety gates | 4 actors, including initializer | **initializer only** |
| Learned faster-safe | 0 | **0** |
| Requested-goal failure cells | 215 | 62 |
| Initializer casualty-regression cells | 302 | 481 |
| Production casualty-regression cells | 257 | 481 |

The GAE arm completes more goals but pays for many with disallowed casualties. Its changed actors do not establish the requested faster wins within the original per-cell loss budgets. This is one matched run per arm on repeatedly used development cases; the comparison does not establish broad statistical superiority of either estimator.

The complete258-row cross-arm table is `all-actors-comparison.csv`; all outcomes and individual safety reasons remain in `result.json`. Among actors meeting **every** per-cell safety gate, the descriptive time/total-loss frontier contains two distinct policy contents: shared initializer (Raid sum7077, all-ten ticks13392, eight total losses) and reference3136 (8864,15186, seven losses). The same initializer is labeled in both arms but is one shared content identity. Reference224 (9467, seven losses) and864 (9862, eight losses) are dominated on those two metrics. No GAE update adds a safe frontier point, and reference3136 remains slower than7077, so this frontier grants no promotion or new full-capture candidate.

Fast unsafe GAE examples are retained: raw160 has Raid sum5677 but both ringed seeds lose4 versus initializer2/production3, and both moderate seeds lose2 versus both budgets1. Raw1088 takes6657 but both ringed seeds lose4. Endpoint4096 has all ten goals, Raid sum6674/all-ten ticks13002, but loses4 in each ringed seed and3/2 in moderate7/19 versus budgets1. These are rejected casualty trades; their shorter clocks are not safe gains.

One completion disagreement is retained at raw1120/ringed43: referee success with target destroyed, actor failed`evidence_unavailable`, losses5. It fails completion and both casualty budgets. All1290 cells have zero native rejected orders. Actor-not-completed failures total63, including that disagreement; missing objective clocks/requested-goal failures total62.

Actual execution: **1134 new compact native episodes**, each explicit return code0, plus **156 exact reuses**, totaling1290. New work is1603041 native ticks and27.0MiB output/logs. No full capture, broader case, training or observer mutation occurred. Two own workers and the1GiB guard remained active; final verified free disk was1.221GiB.

Post-run closure rehashed all GAE bound inputs/archive pairs, all1290 metric references, runner, manifest and execution script without mismatch. Cross-arm ten scenarios were independently normalized only for resource paths, then all other JSON fields and actual map/catalog bytes were verified identical. All cells retain native MiniBAR `6425aad742f1fb46`; older ten initializer cells keep the documented ACH-905 source/native parity closure rather than a false identical-build claim.

Root's prelaunch cosmetic reuse-reason label correction produced execution script SHA256 `ef26b89620fcf3f1cfc6adfd6fa0ff51bfa274f7ee8a170c6b49d88bec7f364a`; original preparation version remains `ca0da367a7732ea002a6b1e1f85cc64dfb6d6fd744355ac600ea0de6b4500df4`. No population, mask or outcome/gate logic changed. `execution-handshake.json` freezes both identities and the original manifest; `completion-receipt.json` binds verification. Result SHA256 `1ec84f3651af2a871d85cb4bf53955e489208bb9c0e40a2ab40d936147a13ee4`; cross-arm comparison SHA256 `c0c1b33155b7db12d08708b5e773fdeaed3a20337410e5afdfd2e0127669d88e`.

## Frozen preparation record

The immutable `runs/ach-936/manifest.json` declares all129 native archive actors, exactly0..4096 every32, across the same ten ordinary cells (**1290 cells**). Manifest SHA256: `12e44b02d6148332c7114dc8970a67ef9ad1850acb39f2a38f88fc80d77568ea`. It was written before outcome-cache loading. Coherent ACH-926 actual4096 checkpoint/history/cohort hashes and every raw model/metadata pair bind iteration, build, fingerprint and bundled inputs before reuse or evaluation.

Arm identity is verified from actual GAE configuration, checkpoint and metadata. `actor_advantage_baseline` is omitted, no initial-reference table is present, and removing only `actor_advantage_baseline: initial_reference` from the original ACH-910 frozen config produces the exact GAE parsed config. Existing cosmetic `reference-selected` IDs in ACH-926 observer files do not identify an initial-reference actor; no label-based arm assumption enters the new manifest or cache.

| Cost snapshot | Count |
| --- | ---: |
| Declared / distinct actor contents | 129 /129 |
| All ordinary cells | 1290 |
| Exact reusable cells | 156 |
| Genuinely new compact native cells | **1134** |
| Actor contents with missing cells | 127 |
| Conservative new output at40KiB/cell | **44.3MiB** |
| Free disk at preparation | 1.797GiB |

The reuse inventory includes ten initializer cells and146 compatible ACH-926 milestone cells. Completed reference screens ACH-920 and ACH-924 are fully checked for possible reuse: result/manifest/completion receipts, bound input files, archive model identity and every metrics hash must match. Cache keys use full parsed actor-content SHA and exact case, then validate normalized resolved configuration, native MiniBAR identity and map/catalog fingerprints. The reference screens supply compatible initializer evidence; no different GAE actor is reused merely because its iteration, label or architecture matches. Every reuse path/hash is retained in `preparation-cost.json`.

Native scope remains qualified v3 nominal Assigned stable All with separated surround transit, original C1 Off and initializer casualty budgets, unchanged opposition/goals/stats, runner SHA256 `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`, source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12` and native MiniBAR fingerprint `6425aad742f1fb46`. ACH-934 Screen-search flags and ACH-919 TurnChecked are absent. Absolute arm bundle paths/fingerprints legitimately differ and are bound to ACH-926 rather than falsely equated to ACH-910.

The standalone `screen.py` defaults to preparation only; execution requires explicit reviewed runner hash. It caps work at two native workers, checks >=1GiB before every new cell, preserves all per-cell failures, covers all ten cells for every actor without guard-based early omission, and performs final immutable input closure. Safety requires retained requested goal plus actor/referee completion, no native rejection/disagreement, and each cell's losses<=both initializer and actual production C1 Off budgets. Learned faster-safe requires six-Raid first-success sum<7077 only after all safety cells pass; whole-episode timing remains separate.

Preparation and Python syntax checks passed; `readiness.json` binds script/manifest/cost identities. No source/build/native execution, full capture, training, prior evidence or observer mutation occurred. No GAE efficacy result is asserted before authorization and complete screening.
