# Overnight results and implementation progress — November 1, 2026

The corrected trainer ran to its October 31 07:00 PDT deadline. Training and retention worked, but the selected learned actor has not demonstrated an improvement on fresh encounters. The starting actor remains the incumbent; nothing was promoted.

## Training evidence

Campaign: `runs/hybrid-training-20261031T064441800615Z`. All 93 frozen inputs still match. The batch branch completed 40 updates and the pipeline 144; all 144 consumed exactly their declared 32-member cohort, with zero discarded experiences. Pipeline PPO consumed 4,608 episodes; batch PPO consumed 3,840 sampled training episodes. The batch's 10,240 committed episodes also include evaluation work and must not be described as 10,240 PPO rollouts.

All 144 pipeline updates retained actual optimizer diagnostics. No non-finite probability ratios or demonstrated PPO arithmetic defect was found. Gradient norms and policy entropy remain unavailable. The cohort fix and sampling-temperature change were introduced together, so this run cannot isolate their individual effects.

The three reported failed jobs were deadline cancellations, not mid-campaign crashes. The controller had reconciled its children and saved `stopped/deadline`; the wrapper later returned 124 while cross-session disk accounting was still running. Claude traced the delay to repeated filesystem-ancestor checks: 118.7 seconds for one 87,621-file campaign, reduced to about 17.9 seconds after preserving lexical/reparse checks. The new source defers post-stop cross-session maintenance to mandatory next-launch preflight; 172 focused Python checks pass. A separate, bounded live controller check exited zero at its new deadline with all owned children reconciled, unchanged plan, and a durable deferred-maintenance receipt about 0.08 seconds after cutoff. Next-launch maintenance still refuses an exceeded budget or incomplete archive. Historical receipts are unchanged.

Automatic compaction reclaimed 6.16 GiB and retained approximately 0.95 GiB in the session. No additional run cleanup was needed during this review.

## What the policies learned

The exposed 32-case panel selected pipeline version 9: 25 successes versus the initializer's 23; mean score 801.49 versus 737.67. The last completely evaluated pipeline version, 142, had 21 successes and mean 672.89. About 99% of adjacent-version score movement was whole-case success flips. This panel was repeatedly used for selection; its maximum is not an independent generalization estimate.

Root independently verified the recovery comparison's 414 input hashes, all 260 valid results and the following 64-case paired metrics:

| Actor | Fresh successes | Mean score |
| --- | ---: | ---: |
| Starting actor | 46/64 | 736.16 |
| Selected pipeline v9 | 45/64 | 720.77 |
| Best batch v24 | 42/64 | 672.81 |
| Late pipeline v142 | 42/64 | 671.57 |

The v9 score difference is -15.39, with a paired 95% bootstrap interval of [-77.99, 33.01]. The sample establishes neither improvement nor reliable harm. Defend was saturated for the initializer and v9 (32/32); their Raid outcomes were 14/32 and 13/32. The exposed old armfast raid regression still fails under all three overnight-trained actors and succeeds under the initializer.

The first comparison attempt had an output-parent setup error. Its 260 charged attempts remain on record, including publication failures and four missing terminal receipts. A separately authorized recovery used entirely new cases, validated output readiness and the first serial result before parallel dispatch, and produced the complete paired comparison above. Partial original outcomes were not used to choose actors or tune the recovery cases.

## Bounded mini-training

ACH-1180 compared actor learning rates 0.0003 and 0.000075, keeping critic rate 0.001, sampling temperature 1 and identical initial actor/critic/Adam/RNG state. Four exact eight-episode cohorts per arm produced eight updates. All 259 physical episodes and 269 total CLI operations completed successfully; 429 frozen input hashes matched. Both selection winners were frozen before the final panel was unlocked.

On the 16 untouched final cases, both selected arms and the baseline achieved 11 successes. The actual-rate arm selected update 1 and gained only 0.15295 mean score, with interval [-0.00106, 0.41574]. The quarter-rate arm selected its unchanged initializer. Both preserved the exposed raid control. This does not establish that quarter-rate learning improved anything or that either configuration is stable over a day. It demonstrates a functioning controlled evaluation/update workflow and independent incumbent retention.

## Implementation and remaining gates

- Fixed a downstream guard-authority escape: per-unit narrowed assignment regions now survive combat station allocation, travel spacing and exported terrain route guards. Seven full-runtime regressions and the complete 890-test core suite pass. This is source/runtime correctness, not a claim of improved combat outcomes.
- Qualified profiler neutrality with four preregistered native calls: every state hash, action, decision, final hash and outcome matched between off/on runs on two finite synthetic cases.
- Measured one dense 159-versus-228 encounter with two additional matched native calls. The world scope took 147.04 seconds, total controller work 41.10; within the controller, combat positioning took 36.02 seconds inclusive, split mainly between slot allocation (19.48) and travel steering (15.65). Profiling added about 0.42 seconds in this one pair. World stepping dominates overall; controller optimization alone cannot remove most runtime.
- Real construction calibration found a factory-exit deadlock: route spacing rejects every forward chord around an inactive release frame, then labels the unit's own pose as a usable waypoint. The movement guard constrains possible recovery steps but is not the cause: the pure failure also reproduces without it. ACH-1181 adds bounded, checked sidesteps for this specific release-frame deadlock and truthful waiting status. A separately frozen native run on unchanged scenario/input bytes confirms that the second pawn now completes at tick 2631. ACH-1185 then corrected escort allocation without changing source costs, thresholds or priorities: a third separately frozen calibration now assigns both 69-value pawns to the 70-value guard. That exposed a second route deadlock around stationary active builders: the builders wait for their guards while the guards spacing-wait behind the builders. The additional bounded sidestep repair passes 11 pure factory regressions and is awaiting a new physical calibration. All three existing calibrations remain unsuitable for the intended construction-pressure comparison; no pressure case ran.
- The same calibration exposed typed-f32 versus JSON-value rounding differences between the standalone preview and native manifest. Root reproduced the exact mismatch in two pure tests and corrected the manifest serialization without weakening Python equality or changing plan hashes. A separately preregistered one-tick World now passes exact preview/manifest equality.
- Opening learning still needs native path qualification for every public node and real executor/reference/update/resume qualification. ACH-1182 implements the missing path diagnostic, with independent review and 16 pure checks after correcting disk/segment clearance and deadline result retention. Raw static path reports retain explicit factory-yard and synchronous deadline limitations. ACH-1183 fixed reproduced executor restart/integrity findings; all 124 fake-child checks pass, with independent review of its final three repairs. No layout-qualification receipt has been invented and no opening training has been launched.

The four-hour plan and live board allocate the remaining work to these implementation gates. Another large training campaign is lower priority than making construction functional and measuring competence independently of candidate selection.

## Evidence

- [Four-hour plan](ACH-Post-Overnight-2026-11-01-Plan.md)
- [Fresh policy comparison](../agent-board/completed/ACH-1174-recovery-v2-report.md)
- [Overnight learning audit](../agent-board/completed/ACH-1175-report.md)
- [Conservative update probe](../agent-board/completed/ACH-1180-conservative-update-probe-report.md)
- [Dense native profile](../agent-board/completed/ACH-1184-dense-native-profile-report.md)
- [Core test log](../runs/ach-1179/core-integration.log)
- [Native profiler qualification](../runs/ach-1179/profile-qualification-result.json)
- [Opening calibration gate](../runs/ach-1179/pressure-v2/calibration-acceptance.json)
- [Exact native preview binding qualification](../runs/ach-1179/binding-qualification/qualification-result.json)


## Verification incident and test isolation

A Claude helper ran the full adapter suite despite a pure-test-only task scope. It included real simulator tests and tests that append to historical qualification ledgers. The current legacy ACH-1104 ledger has 41 entries, following its documented stage-D call 32. With no before-run byte snapshot, the complete tail cannot be attributed to that one suite. The ledger and incident snapshot are preserved; no call was refunded, deleted, or treated as prospectively qualified. The completed campaign's separate frozen input hashes remain unchanged.

ACH-1186 now marks the nine default-on fixed-ledger tests ignored and adds four passing static inventory regressions. This prevents ordinary test selection from silently spending those old ledgers; it does not make the entire adapter suite pure. At least 116 default-on tests still construct Worlds without ledger registration, so further source checks use explicit pure filters. Historical ignored tests hard-code old exhausted contracts; do not invoke them merely by adding --ignored. Fresh native qualification uses its own current frozen executable and newly registered harness/contract.


## Final four-hour work: real opening pipeline

The construction tests now complete the exact forward extractor at tick4028 with first income4029, using unchanged original scenario/map/catalog/wind and initial programs. Separate native qualification found a rocketeer trapping a full-work pawn at the factory. A parity-checked capture proved its exact body/guard deadlock; a first correction moved only partway and then deadlocked again. The corrected Builder-only recovery rule treats idle builder tactical spacing as soft throughout partial movement while retaining physical clearance and existing overlap debt. Combat peers, mission authority, terrain/static bodies and short-step limits remain enforced. Nine independent partial-movement regressions,14 factory tests and focused guard/navigation suites pass. A new frozen runner releases the pawn at8327; all six selected train/selection/heldout orientations pass finite native construction/egress checks. All prior failures remain intact.

Native path evidence now contains408/408 exact actual-radius verified static routes across all eight orientations, including84 heldout geometry-only routes. Search uses an explicitly wider planning radius; unit collision radii are unchanged. Static factory occupancy remains a conservative solid-footprint model, with live occupancy checked separately by finite native opening runs. The six orientations used by the pilot cover288 verified paths. Heldout inputs received validity checks only; no heldout economy/combat/temporal score was used for selection.

The real opening reference/learning/update/resume pilot PASSED:6/6 episodes, two sampled learning episodes, one optimizer update, paired selection evaluations, and an exact resume with zero additional native or optimizer calls. Ledger, deadline, actor and checkpoint hashes are unchanged by resume. The update had11 trainable decisions and143 forced decisions. Both sampled rewards exactly matched their independent Teacher references: the margin16 starter chose the Teacher with probability above 99.9999%, and its actor change was entropy-driven. This proves the pipeline mechanism, not reward-driven improvement.

A separately registered margin2 initialization preserves the same greedy baseline but permits sampled alternatives. That pilot stopped after4 charged calls: orientationA converted, orientationB was refused for unknown casualty evidence. The unpaired A episode was explicitly abandoned; both optimizer slots remain spent, no update or retry occurred. The native report had0 rejected/unresolved orders. Investigation found that unmatched neutral-feature destruction was being counted as an unidentified unit loss. ACH-1193 now classifies only full-ID, pre-step, owner255 Feature deaths separately, while retaining every destruction and continuing to refuse actual unknown/newborn unit losses. Six pure regressions and independent source review pass. Fresh native qualification and the corrected exploratory pilot are separate contracts; old data is never repaired retroactively.

## Platoon credit follow-up

The32 additional greedy references all passed, with600 immutable bindings verified. Matching them to the64 saved sampled experiences confirms822 raw-zero reference-credit samples become positive after global mean centering; all4273 Defend samples also become positive. This is not a claim that standardization is generally an invalid policy-gradient estimator. It shows that the intended exact-zero/sign interpretation does not survive this finite-batch transform.

The new opt-in RMS scale-only mode for ordinary InitialReference batch training preserves measured zeros/signs without changing critic return targets or default behavior. Nine focused original numeric/config checks plus a new temperature1 history-counter regression pass across the two deliveries. Actual batch-history output now records raw/normalized counts for RMS at temperature 1; the fused pipeline explicitly refuses this unsupported mode. A rebuilt trainer has a different build identity even though omitted/default config bytes remain identical. No native RMS performance ablation or promotion has been performed.

The next useful training work is a matched, fresh-case standardize-versus-RMS ablation and a small diverse opening curriculum with actual exploratory credit. Another day-scale run should follow those measurements, rather than repeat the saturated Defend panel or near-deterministic opening initializer.


## Corrected exploratory pilot completed

The neutral-loss fix passed independent source review, six pure accounting regressions, and a NEW six-episode native layout qualification. A NEW margin-2 pilot then completed all six calls, both sampled episodes, one reward-informed optimizer update, and both paired evaluations. Its exact resume consumed no additional native or optimizer calls and left actor, checkpoint, deadline and global ledger unchanged. The prior failed pilot remains charged and closed with both optimizer slots spent.

The valid exploratory batch contained 10 trainable decisions, including two defer choices, and 144 forced steps. Orientation A matched its Teacher reward; orientation B scored 3.40895 points below its Teacher, providing nonzero negative credit. Mean actor advantage was -1.70447; the actor changed, with four actor and twenty critic optimizer steps. Approximate KL was 0.09751. This is proof of reward-informed optimization through real construction output, not economic improvement or a stable training-rate recommendation. No candidate was promoted.

The formerly refused B rollout has identical seed, ticks, sides, events, issued actions, rejections, samples and decisions under the corrected runner. Its one proven neutral wreck destruction at tick 7896 is now separate; unknown casualties are empty and all eight owned casualties remain priced. No physical outcome or old record was edited to obtain acceptance.

Next: calibrate the opening learning rate/exploration on new whole layouts, run a matched fresh-case platoon normalization ablation, and redesign construction-pressure teaching cases that actually start before pressure arrives. Extended opening training can now exercise a real learning path, but a day-scale campaign still needs a diverse bounded qualification rather than assuming this two-episode pilot demonstrates benefit.
