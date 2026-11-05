# ACH-993: matched constraint-first ES pilot

**Complete. Both trainers and the owned outer process exited0; exact budgets and all60 compact cells were audited. Safe tempo produced a changed faster-safe incumbent: six-Raid first-success sum6,819 versus7,077, with fewer ringed losses and no original-case regression. No extension or promotion occurred.** Root's separately authorized replay work is outside this completed compact pilot.

Each arm consumed exactly5,520 native episodes:27 safe-tempo generations versus48 legacy generations, population16, sigma.01, LR.003, seed67 and one worker each. Total optimization was11,040 episodes /14,154,161 ticks. Ten initializer controls passed before optimizers;50 final-model episodes ran only after both actual exits. All60 cases passed goals/actor completion, transport and eligible-clock checks, with zero rejects/disagreements. Five casualty-failing cells remain retained. Final228 source/archive/input/runtime/script closure passed after outer completion.

## Original ten-case result

| Artifact | Six-Raid first-success sum | All ten casualty budgets | Qualification |
|---|---:|---|---|
| Initializer control | 7077 | Pass | Unchanged baseline |
| Legacy best, generation20 | 6642 | Fail moderate7:2 losses >1 | Unsafe |
| Legacy final center | 6953 | Fail ringed31/43:3 > initializer2 | Unsafe; C1 budget3 alone is insufficient |
| Safe incumbent, generation14 | **6819** | **Pass** | **Faster-safe;258 ticks /3.65% improvement** |
| Safe raw-development best, generation9 | 6882 | Fail moderate7/19:3/4 >1 | Diagnostic only, unsafe |
| Safe final center | 7032 | Pass | Faster-safe by45 ticks; moderate7 is3 ticks slower |

The safe incumbent, not raw development-best or center, is the review candidate. It improves both ringed cases and preserves every other original case's loss count and first-success clock.

| Raid case | Initializer first tick / losses | Safe incumbent first tick / losses | Whole episode ticks, initial ->safe |
|---|---:|---:|---:|
| Ringed31 | 1229 /2 | **1096 /1** | 1231 ->1099 |
| Ringed43 | 1221 /2 | **1096 /1** | 1225 ->1099 |
| Favorable7 | 1014 /1 | 1014 /1 | 1015 ->1015 |
| Favorable19 | 1014 /1 | 1014 /1 | 1015 ->1015 |
| Moderate7 | 1276 /1 | 1276 /1 | 1279 ->1279 |
| Moderate19 | 1323 /1 | 1323 /1 | 1327 ->1327 |

Defend31/43 retain tick1800/loss0; Withdraw31/43 retain first-success827, episode1350 and loss0. Both original initializer and production C1 per-case caps are enforced. The two ringed losses saved are not used to excuse any extra casualty elsewhere. The selected safe artifact SHA256 is `9ac634f50863079c268c8f2794f207036b6a61e23f1163e320b8d556b6341b17`, at `runs/ach-993/training/safe_tempo/safe-policy.json`.

## Search behavior and comparison limits

The feasible incumbent's broader12-case timing moved11,206 ->10,969 at generation8 ->10,729 at generation14. History contains86/432 fully feasible candidates and16/27 feasible post-update centers; the final center is also feasible on all12 cases. Safe policy/evaluated rows/reference/key/generation/model hashes match their evidence artifact, and every safe history entry retains zero violation counters with nonincreasing timing. The raw-development-best artifact remains separate and demonstrates why a high development score does not establish casewise safety.

The remaining219 ticks of the477-tick internal improvement come from the two existing translated-ringed training cells: first-success1246/1229 ->1128/1128, losses3/3 ->2/1. These cells have their own initializer-derived budgets; no production C1 cap is invented for them. Original-case Raid gains remain separately measured at258 ticks. Safe mode's12-case timing includes eligible Raid/Withdraw clocks and excludes duration-only Defend timing.

Equal native cost does not mean equal generations, candidate count or exposure. Safe tempo evaluates both partitions for every candidate, legacy candidates see6 train cells and development selection sees6 more. This is a practical packaged-method comparison, not proof that lexicographic ranks alone caused the result. All twelve cases were optimization/regression data, including the original ten; no held-out generalization or robustness claim is made. This single seed establishes useful measured headroom on the fixed suite and merits independent visual/replication review, not automatic longer training.

Parallel training took299.41 seconds; the owned outer pipeline took302.92 seconds. Evidence used about2.86 MB at audit, within100 MiB and the1 GiB guard. No build/cache/main/native/model-default edit, assessment/transfer/hard/full run, restart, extension or promotion was performed by this task.

## Evidence and handoff

- [Tracked qualification receipt](../../design-docs/qualification/2026-10-21-safe-tempo-pilot.json), including every model and all60 case outcomes: `92015edf840c83cb3c9faee3858d0cdc661a40aa552301d18b3c5b2164dd4671`.
- Post-run audit `runs/ach-993/post-run-audit.json`: `9a3f4f10d359c2e95f141a44904db959fb0795a176ccad7bc9dc1467375ca2ef`.
- Closed228-member source/runtime proof `runs/ach-993/final-source-closure.json`: `7c8f8349100648438ca3157c75faefef871d3e95870b427d3157f8c543d22c4d`.
- Actual outer exit receipt: `runs/ach-993/orchestrator-process/final-process.json`; actual exit0 via owned `Popen.wait()`.

Root has the final source closure and exact artifact paths. Root separately authorized four full baseline/candidate captures on Ringed31 (largest133-tick first-success gain) and Moderate7 (casualty-sensitive control); those replay outcomes are not claimed here. No further compact/native run or automatic extension is part of993. Index/TODO ownership remains with root.

## Historical preparation and launch declaration

**ACTIVE: qualified995 release bound and root-authorized pipeline launched22:27:10UTC. Control10 parity/transport passed; both optimizers run under owned supervision. Actual exits and final60 logical cells are pending.** No main, index, TODO, model/reward/native source or build cache was edited.

The question is whether the new constraint-first safe-incumbent optimizer produces practically useful faster-safe search compared with the unchanged warm-started legacy ES. ACH-990's fixed local draws and ACH-986's PPO archive screen produced no qualified faster-safe policy. This pilot does not presume the new optimizer fixes either result.

## Root-approved matched budget

Both fresh arms use formation232, optimizer seed67, population16, sigma.01, learning rate.003, workers1, unchanged success_time_v1 reward and Nominal/Assigned/Separated body. The only parsed config difference between arms is generation count; the CLI chooses the optimization mode. The shared prepared ACH-988 bundle preserves all scenario/model/map/catalog bytes and uses train7/19 and development31/43.

| Arm | Generations | Candidate evaluations | Center evaluations | Counted native episodes |
|---|---:|---:|---:|---:|
| Safe tempo | 27 | 432, each on12 cases | 27 on12 cases | 5520 |
| Legacy pooled ES | 48 | 768, each on6 train cases | 48 train+development;48 train-winner dev checks | 5520 |

There are6 train cells (favorable/moderate/original translated-ringed families x7/19) and6 development cells (defend/ringed/withdraw x31/43). Safe tempo evaluates12 reference episodes once, then27 x17 x12: `12+27*204=5520`. Legacy counts36 scripted development baselines plus12 initializer episodes, then48 generations of16 x6 candidate episodes +6 center-train +12 development checks: `48+48*114=5520`. Total optimization budget is **11,040 native episodes**, with **11,100 maximum including60 compact control/final qualification episodes**.

This matches native cost, not generations or candidate exposure. Safe mode repeatedly optimizes all12 cases; legacy ranks candidates on6 train cases and uses6 development cases for center/winner selection. This tests the packaged practical safer-search method, not isolated ranking causality. All cases repeatedly observed by either optimizer are optimization/regression data. The original ten regression cells are semantically present in the bundle, with two additional existing translated-ringed training cells. `case-exposure-proof.json` records the match; only overwritten scenario seed, relocated byte-identical resources and omitted versus explicit All/Stable/Assigned/Nominal defaults are normalized. No disjointness bypass or new scenario was authored. No assessment/transfer input is read.

## Required sequence and gates

1. Bind qualified995 trainer, runner, source archive/receipt and qualification evidence, checking all declared archive/actual source files and executable hashes. The binder also checks source `ISSUE_TICK=0` for the external clock contract. Root explicitly confirms release qualification; binding never authorizes launch.
2. Rerun formation232 on the original ten cases with the new runner. Require exact native summaries, objective clocks and final native hashes versus the original controls, matching resources/configuration and actual embedded actor transport. A mismatch blocks both optimizers.
3. Launch two fresh owned-supervisor jobs, one worker each. Actual trainer image/hash receipts and owned `Popen.wait()` exits are required; launcher success or a vanished PID is insufficient. Both actual exits0 and coherent artifacts must precede final qualification.
4. Audit exact5520 counts per arm, final generation/history/ES state, configuration paths/settings, build/input fingerprints, selected model bindings and all safe-mode reference/evidence/incumbent hashes. Safe history must retain a feasible, nonworsening incumbent; raw development best remains separately labeled. No per-generation policy archive is promised; history reports feasible counts/incumbent changes only.
5. Qualify six logical models on the original ten cases: shared initializer control, legacy best, legacy final center, safe incumbent, safe raw-development best and safe final center. Reuse the pretraining control10 within this same bound runner only; run50 final cells after both trainers finish. Preserve all60 logical cell outcomes.

Every cell requires its requested goal and completed actor, zero rejects/disagreements, losses no greater than BOTH the original initializer and production C1 budgets, and valid Raid/Withdraw clocks satisfying `issue<=tick<=min(deadline,expires,episode_ticks)`. Clock failures remain failed outcomes, not imputed timing. Duration-only goals retain duration semantics. The external six-Raid first-success sum must be strictly below7,077 for a faster-safe claim; safe mode's broader12-case Raid/Withdraw timing objective is reported separately and is not substituted for that gate.

Each actual bot0 must use learned policy and embed the declared schema/names/architecture with every parameter f32-equivalent to its model file. Report all per-case losses/clocks, selected/raw/center failures, safe generation/count and raw development-best behavior. An internal safe-incumbent improvement that does not improve the external gate is reported as internal progress only. No scalar reconstructed score replaces casewise constraints.

If a changed safe actor qualifies, root may separately authorize full replay of the largest Raid gain and casualty-sensitive case such as moderate7 after compact audit. No full capture, extension, replication, adaptive variants, automatic larger budget or promotion is included now. A negative result stops this declared pilot.

## Preparation validation and handoff

Five scripts under `runs/ach-993` parse; all input bytes and shared settings match, both config counts independently equal5520, and case exposure is documented. Pure checks reject a wrong embedded actor and missing/preissue/after-deadline/after-episode/zero-window eligible clocks for Raid and Withdraw. No native or training process ran. Runtime identity is intentionally absent until995 is qualified; no old compiler/cache metadata is used as release evidence.

Prepared files use about0.45 MB, with32 MiB output reserve,100 MiB/task cap,1 GiB free-space floor, and at most two total trainer workers or two qualification workers sequentially. There is no training/qualification overlap. Errors preserve outputs/actual exit evidence without restart or continuation.

Input manifest SHA256: `d5a32dd32b3f58d7a9ef803763e9255ce1254fb1b0b14ba11beec89b01670365`.

- audit.py: `1b25c5e1e152c967ee89b4af1ff3f2ee1cc843c1a02ea39254a1c40b5a5f01ff`
- bind_ready.py: `c37c9b244318bc37ef82aeb4f0b0c3da9ff7776cb2edc0201997cd92e8a25234`
- orchestrate.py: `b7a08923070f662f2409b6df8a6c73de4859f0e27fd27b6a4761f44d37dce1e2`
- prepare.py: `580daf8743d55a062b33404a323b6ef15539b323f3b4c0bf21e094bb71ca3827`
- qualify.py: `7092c68b42deacbfa6772d46846d012e7fa3ef740699cba728182a681afd332f`

These are prepared hashes, not a claim of final release readiness. After actual995 qualification, bind with `python runs/ach-993/bind_ready.py --root-ready runs/ach-995/root-ready.json --qualification-receipt <qualified-receipt> --confirm-qualified-release`, then let root review the new `readiness.json` and frozen scripts. Only a subsequent explicit root authorization permits the owned outer job to invoke `orchestrate.py --launch --root-ready-trainer-sha256 <qualified-sha>`.

## Actual authorized launch

Root confirmed actual995 build/validation, default132 complete parity and new-mode72 feasible-reference smoke exits0, then explicitly authorized this exact matched pilot. All228 actual source/archive files, trainer/runner, source qualification and frozen scripts were bound before launch. Readiness SHA256: `2a94f6c89a2e94d31afeff0681f99b1c1581dd35ebd55190059ab292fc0f5590`. Source archive: `811b0a85352d34da9623a3e612beb4ccb3dec95e6d5b1d6c671b2d315741597a`.

Owned outerPID81032 started22:27:10UTC. Initializer control10 passed exact physical parity and actual actor transport before either optimizer started. LegacyPID4908 and SafePID38852 queried images matched frozen trainer `652e9cefee33a4000e116ee3186660aeb26e7c9b9b2864ba061d01becec7c906`; each uses one worker. Initial native counts48/12 match declared startup costs. This is startup evidence, not completion. No restart/extension or additional case is authorized.
