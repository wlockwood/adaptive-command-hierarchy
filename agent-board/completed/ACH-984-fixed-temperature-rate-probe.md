# ACH-984: fixed-temperature learning-rate diagnostic

**Complete: both trainers and the owned outer process exited 0. Both overall and late sampled mechanism gates pass; no faster-safe actor qualifies. No extension or promotion.**

Exactly two fresh 64-update jobs completed **1,638 native training episodes / 2,235,221 ticks**. All **80 logical greedy cells** were retained (60 new compact native exits 0,20 exact within-runner reuses). All requested goals and actors completed, with zero rejects/disagreements. Qualification began after both actual trainer exits; all ten initializer physical controls matched. Final225-member source, input, binary and frozen-script closure passed. Temperature stayed .0625; only learning rate changed .0003 to .00001875 against ACH-983.

| Arm | Overall switches / qualified failures | Last16 switches / failures | Overall AND late gate |
|---|---|---|---|
| GAE | median6;0/384 (0%) | median6;0/96 | Pass |
| InitialReference | median6;2/384 (0.5208%) | median6;0/96 | Pass |

Chosen-action switches do not measure physical stops or accepted-plan transitions. Sampled qualified failures and greedy casualty safety are separate. First16 Reference had1/96 failures (1.0417%); the declared gates are overall and last16, so that diagnostic remains visible without redefining the gate.

| Actor | Six-Raid first-success sum | Greedy casualty result |
|---|---:|---|
| Both raw0 | 7077 | Safe unchanged initializer |
| GAE raw32 | 7193 | Moderate7 loss2 > cap1 |
| GAE raw64 | 7080 | All ten safe;3 ticks slower than initializer |
| GAE selected0 | 7077 | Safe unchanged initializer; no learned selected improvement |
| Reference raw32 | 7072 | Moderate7 loss2 > cap1 |
| Reference raw64 | 7307 | All ten safe;230 ticks slower |
| Reference selected17 | 6933 | Moderate7 loss2 > cap1 |

The two changed raw64 actors now retain all ten per-case casualty budgets, unlike ACH-983. Neither improves the strict six-Raid sum below7,077. The faster Reference selected17 is unsafe. All original cell goals, losses, caps and clocks remain in `qualification/results.json`; aggregate losses do not excuse a case failure.

## Comparison with ACH-983

| Measurement | GAE:983 ->984 | Reference:983 ->984 |
|---|---:|---:|
| Overall switch median | 10 ->6 | 9 ->6 |
| Sampled qualified failures /384 | 1 ->0 | 5 ->2 |
| Mean update approximate KL | .007531 ->.000453 | .006291 ->.000361 |
| Mean update clip fraction | 4.716% ->.522% | 3.884% ->.467% |
| Raw64 parameter L2 from initializer | 1.02662 ->.16786 | 1.10358 ->.05580 |
| Overall deviations / unforced decisions | 3.857% ->1.681% | 2.855% ->1.571% |
| Overall weighted sampled entropy | .10283 ->.04719 | .07792 ->.04198 |

Lower update displacement and more stable sparse behavior were observed in this matched short run. This supports the tested diagnostic direction; it does not prove a general learning-rate fix or long-run improvement. Default controls reuse the completed978 exact64-row/raw0/32/64 legacy proof and initializer native parity, with actual completed983 evidence bound.

The first/last16 windows below were predeclared for984 (96 sampled episodes per window). Parameter snapshots exist only at0/32/64 and selected; no parameter movement within1-16 or49-64 is invented.

| Arm / window | Switch median | Deviations/unforced | Weighted entropy | Mean KL / clip |
|---|---:|---:|---:|---:|
| GAE first16 | 6 | 227/13691 (1.658%) | .04857 | .000515 / .552% |
| GAE last16 | 6 | 231/13405 (1.723%) | .04822 | .000565 / .440% |
| Reference first16 | 6 | 216/13834 (1.561%) | .04462 | .000490 / .521% |
| Reference last16 | 6 | 226/13877 (1.629%) | .04027 | .000307 / .490% |

ACH-983 late medians were11.5/14, deviation ratios5.789%/4.972%, entropy.15100/.12322 and KL.005441/.005400. In984 late behavior stayed near its early window.

GAE had54,188 eligible samples, all raw-nonzero; Reference had54,464/55,628 nonzero (97.9075%). Neither had an empty-eligible or all-raw-zero update. Raw64 changed235/388 parameters in both arms; maximum absolute change was.06006/.01562. GAE selected0 changed none; Reference selected17 L2 was.01122. Learning signal was not absent, while the retained GAE selected actor remains the initializer.

The frozen-initial-reference zero-credit case remains uncommon:7/384 sampled episodes had exact-zero reference delta (1.823%);135 positive and242 negative. Reference raw-zero advantage samples were1,164/55,628 (2.093%); standardization made812 positive and352 negative. GAE had no raw-zero samples. This records the centering hazard without establishing it as the dominant limit; no E2b, reward or source change was made.

[Tracked qualification receipt](../../design-docs/qualification/2026-10-21-fixed-temperature-rate-probe.json), SHA256 `d177f308429ce9ed60dab752f4172fa5b95f2df22f4dfd1ca9f09d6f99865a84`. Immutable `runs/ach-984/post-run-audit.json` SHA256 `b60f99ce523d7e79a47559052d80509b89883107c6a8f823de0d2cb1369d0e72` binds observed exits, checkpoint/selected/history hashes and final closure.

This remains exploratory single-seed familiar-family rehearsal, not held-out generalization. No hard/full/assessment/transfer runs, source edits, extra temperature changes, extension or promotion occurred.

## Historical preparation declaration (before root launch)

**ACTIVE: root review passed; the authorized two trainers are running under owned supervision. Actual exits and all80 cells remain required.** Exactly two fresh64-update PPO jobs, same source/binaries and GAE/initial_reference bundles as completed ACH-983. Only parsed change: `learning_rate: .0003 -> .00001875` (base rate times T=.0625). Temperature, critic rate, rewards, initial policy, seeds, masks, native execution and original ten greedy cells remain fixed. No temperature sweep or automatic longer run.

Motivation: ACH-983 first rollout was sparse (median5 chosen-action switches,1–4 greedy deviations/episode) but last16 update medians grew to11.5/14. Mean KL increased versusT=.25, and raw64 actors moved L2 about1.03/1.10; all changed assessed actors violated a casualty cap. This supports testing milder updates, not a claim of a proven bug. Adam is approximately gradient-scale invariant, while logit displacement is first-order proportional to LR/T. LR*T is a diagnostic compensation, not exact policy equivalence; measured KL did not increase16-fold and gradient directions/clipping/sampling also change. Lower LR may simply undertrain.

Bind completed983 actual receipts, inputs, scripts, results and completed978 exact-default/native control proofs. Use the unchanged qualified frozen trainer/runner/source. Two workers, >=1GiB free floor, <=100MiB task. Expected1638 training episodes; after both owned trainer exits0 and coherent64 artifacts, eight raw0/32/64/selected actors × ten original ordinary cases=80logical compact cells. No hard/full/assessment/transfer runs, source/native edits, changed goals or relaxed casualty caps. No old metrics reused across unverified identities.

Predeclare overall AND last16-update switch medians<=6 and qualified sampled failures<=1%; report both arms even if one fails. Retain early/late deviation/unforced ratios, entropy, update KL/clip, raw/selected parameter deltas and zero/nonzero advantages. Greedy safety remains every original goal+actor/zero reject+disagreement and both per-case casualty caps; faster-safe requires six-Raid first-success sum<7077. Retention without speed gain is reported as retention, not learned improvement. No extension/promotion follows merely passing sampled gates. Root decides next step from completed evidence and Claude982's independent review.

## Readiness and frozen identities

All six Python scripts parse. Full225-member actual source/archive/binary/input/script closure passes. Configuration proofs show only `learning_rate` .0003 to .00001875 against each matching completed ACH-983 arm; T=.0625, all other parsed settings and scenario/model/resource bytes remain fixed. The actual completed983 trainers/outer receipts and its 80-cell closure are bound, together with inherited978 default/native controls. No fresh outcomes have been produced.

Pure read-only checks against completed983 reproduced last16 switch medians11.5/14, the expected96-episode denominators, and all64 dynamic-temperature rows in each arm. Both overall384-episode and last96-episode mechanism gates are emitted, with overall AND late required. A late window allows zero qualified failures:1/96 exceeds1%. Parameter movement is available from initializer to raw32/raw64/selected; no archive16/48 exists, so within-window parameter movement is unavailable and will not be inferred. No archive/source change is added to obtain it.

The task currently uses about0.56 MB; future outputs forecast15 MiB, with100 MiB task cap/1 GiB free-space floor. `used_bytes` tolerates transient vanished atomic-replacement files, and fails closed for other OSError. The unchanged owned supervisor must record both actual trainer exits0 before any compact qualification; outer helper exit0 alone does not prove completion. Errors preserve evidence without restart.

Manifest: `70896ea3e17677dfe74960334d6c0b10f9412f4dca85319d1f028f13ab528183`. Readiness: `848c4deda13ad271b4b43073de53414f889cec3c69867a612aa88e9de5dbfc61`.

- prepare.py: `40d24b3b134b37fb36a44233aaacdf26ce9482c2a97bcf61f2c1705a6d1a2da8`
- bind_ready.py: `504c01f183ccd2702f28b409eb54866105de91d87790c1eebafe74891ca16d0b`
- orchestrate.py: `fdd0c44572ff109bacac33d9e0bc94a37506ae3ba10e0de0aa710f689c37fc3f`
- qualify.py: `ceed14dc857e563bb83f78d68a2a0b08f5a77dacf6d010c413dcb5e83ed8c4b2`
- temperature_checks.py: `9ac813ccb6b0644bfeaefd7ad76ba1d4c3d01a5fe43785b99f4ac788b0a35382`
- extra_monitors.py: `0a5afc43ca32aeb0479b96b2be236f277bf4506a805f762275306af466041d82`

Trainer SHA remains `e6619efa060636509c018f2fb7fb0a2f56864e828a3b93f50a9320afb3ecbe15`; runner remains `48bef74aefa27145e5f160ac8d59121f281cde3238a5275a3f7be3496e47a477`; source archive remains `4fc928ae013a7955dd8623e2859e98db21d89235c6b95c528541a586a7a82ae8`. Detailed closure and preparation checks are in `runs/ach-984/readiness.json` and `preparation-validation.json`.

Only after root review and explicit authorization, the outer-owned supervisor job should invoke `python runs/ach-984/orchestrate.py --launch --root-ready-trainer-sha256 e6619efa060636509c018f2fb7fb0a2f56864e828a3b93f50a9320afb3ecbe15`. Preparation does not authorize execution. No learning-rate efficacy or equivalent-policy claim is made before outcomes.
