# ACH-871 report: next bounded experiment for the 60-tick plan cycle

Status: DONE (read-only design/review). Owner: Claude sub-agent. No source, config, model, campaign, replay or Git file was changed; no build, no training, no native episode. Small read-only analysis lives in `runs/ach-871/` (65 KB). No transfer/assessment data was read.

## Recommendation (exactly one experiment)

**Inference-only qualification of a progress-aware assault-staging latch, with no new flag, against matched All-input baselines.** Add one value to the existing `raid_plan_mask` option (for example `assault_staging`). While a free Raid (no protected asset) is in Direct/Approach or Pincer/Staging, the actor mask keeps only that plan and Regroup. The hold ends as soon as the planner itself leaves that stage: lead squad within 1.5 reach (Direct), all squads within 80 of anchors (Pincer), contact selected (Engaged), `STAGING_TIMEOUT_TICKS` = 240, or the 150-tick urgency (`platoon_plan.rs:1066-1077`). The latch has zero new constants and zero weights. Screen is never removed: it stays legal at tick 0, after Commit/Engaged (so retreat and stand-off remain available), when Screen is already the plan, and at every lifecycle mask.

Do not train first. Training (teacher/DAgger or PPO credit) is justified only if this probe passes; if it fails, the cycle is not the bottleneck and no training variant aimed at it is worth running.

## Causal evidence

### Measured

1. **The geom6479 selector cycles, mostly before Commit.** Census over 10 existing nominal Raid runs (`runs/ach-871/cycles.py`, reading `platoon_plan` events): 208 of 237 plan runs last 66 ticks or less; 71 of 120 Direct/Pincer runs end before Commit/Engaged; 17-28 plan switches per run. Matches ACH-861 (Pincer abandoned 25/25, Screen anchors 470-553 from the lab versus 180 Pawn range). Fixed Direct/Pincer win the same favorable cells in 889-985 ticks (ACH-861).
2. **Removing Screen outright is not the answer (ACH-865 native, re-read).** Geom6479 NoScreen switches once or three times, reaches Commit at tick 118-200, holds Pincer 504-816 ticks on favorable and 1000+ ticks elsewhere, wins favorable 7/19 (1051/943), but loses ringed-nest dev31 (5 losses, fail) and dev43 (4 losses). Turn520 NoScreen: Direct committed at 163-176, dev31 4 losses, dev43 fail 5 losses. In both models a *committed* ringed-nest assault costs 4-5 units, while the All runs win with 1 loss: geom6479-All never reaches Commit there (stand-off), turn520-All commits at 140-142 and then holds Screen for 420 ticks.
3. **Good Screen is a long hold, not a flip.** Low-casualty winners hold Screen 366-660 ticks (turn520 420; formation232 366; geometric-24 660 per ACH-846, where leaving Screen coincided with `mean_squad_quality` crossing 0.75). Cyclers have maxima of 60-66 per Screen/Pincer visit (actor1530: 92 of 100 plan runs last 60-66 ticks).
4. **The cycle is not only Screen/Pincer.** The live actor1530 flips Direct/Pincer/Screen every 60 ticks too, but only 13 of its 87 assault runs end before Commit (its casualties 9 -> 18 come from post-Commit resets). The proposed latch is therefore expected to bind on geom6479 and barely on actor1530. This is a scoped, honest limit.
5. **Architecture and features are not the discriminator.** Every model here is the same 43-feature, hidden-8 MLP (388 parameters), and the features already contain current plan, plan age, stage, stage age, dwell remaining and squad quality (`platoon_policy.rs:342-372`). The same architecture produces cyclers (geom6479, actor1530) and holders (turn520, formation232, geometric-24). No bigger-model claim is supported.
6. **Scripted teachers are worse than the learned policy on the metric that matters.** Development baselines in the live report (`training/report.json`, 6 episodes): Coordinated 9 losses, Direct 11 (2 fails), Pincer 9 (1 fail), versus 2 losses for the learned turn520 start. Coordinated never picks Screen on a free Raid (`platoon_plan.rs:36-41`).
7. **PPO cannot see this cost.** In the running turn-aware success-time campaign (iteration 2507, last row of `training.jsonl`): raw eligible-advantage std 0.370, critic MSE 0.110 against return std 0.497 (about 55 percent explained). Per-loss survival is `12/N/1000` = 0.0024 and the maximum time bonus 0.0006 in PPO units (`reward.rs:325-355`; terminal reward `/1000` at `gradient_training.rs:859`), roughly 150x and 600x below the advantage noise. With gamma = lambda = 1 the advantage telescopes to `R - V(s_t)` for every decision in an episode (`gradient_training.rs:277-282`, pinned by the test at `:1464`), so a 60-tick flip is credited exactly like any other decision in that episode. Roughly 41-46 percent of eligible actor samples come from the two training Raids that never succeed (crossfire, open road: 0/400 in each 200-iteration window), whose advantage is `-V(s)` noise. Over 2500 iterations the favorable training Raid shows no trend (1188 -> 1255 -> 1241 ticks, 1.56 -> 1.47 losses) while Direct share rose 0.43 -> 0.76 and Screen fell 0.20 -> 0.06; no updated actor has ever beaten the initial development score (`best_iteration` 0; 981 later rows exceed the first row's score, none exceed 1020.844).
8. **Development selection is nearly one trajectory.** Dev = Defend + Raid + Withdraw at seeds 31/43; Defend and Withdraw are identical for every candidate and the two Raid seeds give identical ticks in several models (1327/1327, 1213/1213). Candidates differ by about 2 points of 1020 (`dev_hist.py`). ACH-866 stands: ordinary per-case qualification, not the dev scalar, decides.

### Inferred (labelled; not simulated gains)

- Offline logit probe (`persistence_probe.py`, 106 real favorable-Raid vectors from ACH-861 traces, only current-plan/stage inputs overridden): chance a free decision repeats the current plan is geom6479 Direct 0.5 percent, Pincer 4.7 percent; turn520 Direct 41, Pincer 22; formation232 Direct 64. This shows geom6479 weights actively reject persistence; it predicts nothing about outcomes.
- That reaching Commit under the latch fixes favorable but may re-create the ringed-nest commit casualties is a prediction, not a result (see Risk).

## Option comparison

| Option | What the evidence says | Verdict |
| --- | --- | --- |
| Teacher/DAgger phase | Infrastructure exists (`GradientAlgorithm::Imitation`, `teacher` coordinated/direct), but both teachers lose 9-11 units on the dev Raids versus 2 and have no Screen. Imitating them removes the protective behavior (ACH-865 NoScreen shows the cost). | Reject as primary. |
| PPO credit/features (plan-age, stage features, gamma=lambda, normalization, capacity, roles) | Plan age/stage/dwell/quality features exist. Gamma = lambda = 1 gives zero within-episode credit contrast; casualties/time sit 150-600x under advantage noise; lowering gamma/lambda only shortens an already terminal-only credit horizon. Any fix (per-scenario baseline, dropping never-winnable Raids from actor batches, rescaling) is a trainer change plus a long run that the dev scalar cannot evaluate. | Defer; candidate follow-up only if the latch passes. |
| Finite progress-aware commitment | Targets the measured mechanism (pre-Commit abandonment, stage/anchor reset in `start()`, `platoon_plan.rs:720-728`), parameter-free, default-parity testable, per-case gateable in about 36 native episodes with no training. | **Recommended.** |

## Concrete bug search

No source-proven defect was found. Checked and consistent: mask dwell vs planner dwell (`platoon_policy.rs:208-214` vs `platoon_plan.rs:531-541`); single mask site feeding greedy/sample/teacher/PPO (`runtime.rs:811-816`); plan/stage index mapping vs `INPUT_NAMES` (`runtime.rs:915-929` vs `platoon_policy.rs:132-143`); forced steps stay in GAE but are excluded from actor loss (`gradient_training.rs:887-890`, test at `:1601`); masked probabilities, ratio and entropy (`gradient.rs:113-176`); advantage normalization over eligible samples only (`gradient_training.rs:1149-1165`); strict `>` dev replacement (`:651`). Observations that are design properties, not bugs: `x[42]` (dwell remaining) is always 0 in actor-eligible states because eligibility implies the dwell ended (`platoon_policy.rs:348-355`), so the actor never trains that weight; re-selecting the same plan does not reset `plan_started`, so after the first dwell every 6-tick decision is free and persistent plans contribute many more correlated samples; `start()` clears stage, slots and anchors on every plan change, so each flip discards staging progress. Offline logits are mechanism evidence only.

## Exactly what would change (for the later implementer; not done here)

- `crates/ach-core/src/runtime.rs:144-158`: add enum value (`assault_staging`, snake_case) to `RaidPlanMask`; default `All` and its omission from serialization unchanged.
- `crates/ach-core/src/platoon_policy.rs:222-238` `action_mask_with_raid_plan_mask`: for the new value, Raid kind, not `ProtectUntil`, more than one legal action, `context.plan` in {Direct, Pincer}, `context.stage` in {Approach, Staging}: keep only that plan plus Regroup if legal. Context already carries plan/stage (`:149-155`, set at `runtime.rs:940-943`), so planner code, features, weights, reward and trainer are untouched.
- `crates/ach-runner/src/artifacts.rs:290-316`: scope text for the new value (`active` for Learned, inert for fixed policies); `tools/prepare-motion-experiment.py` pass-through only if the preparer is used.
- Tests in `crates/ach-core/tests/raid_plan_mask.rs`: default bit-identical; hold binds only in the two stages; released at Commit/Engaged, at planner timeout 240, and under every lifecycle/asset/Withdraw mask; Regroup legal; never an empty or newly enabled mask; protected-asset Raid and non-Raid unchanged.
- Frozen campaign sources, checkpoints, run directories, transfer and assessment: untouched. Result is an ablation, not a promotion or old-weights equivalent.

## Experiment, gates and baselines

Subjects (weights byte-fixed, side 0 only changed, Assigned travel, original scenarios, deadlines and side-1 Legacy opposition resolved identical per pair; at most 2 native jobs; delete or avoid retaining `replay.json/html` of about 40 MB each, because D: has about 1.7 GB free):

| Subject | Motion mode | Cases (seeds) | Matching All-input baseline (same build, `raid_plan_mask` omitted) |
| --- | --- | --- | --- |
| A geom6479 `8b744f46...` | nominal | favorable open road (7,19, deadline 1800), ringed nest (31,43, 1980), moderate crossfire (7,19, 1980) | Existing: favorable 1800 fail/2, 1800 fail/1; ringed 1435/1, 1405/1; moderate 1819/1, 1711/1 |
| B turn520 `bf5d63e0...` | turn-aware | same six | 949/1, 979/1; 1279/1, 1285/1; 1387/1, 1351/4 |
| C actor1530 snapshot `30a4253f...` | turn-aware | same six | 1129/1, 1069/2; 1327/4, 1327/4; 1303/4, 1303/3 |

Run the All baseline from the *same new executable* and confirm byte parity (state hashes, actions, config fingerprint) on at least four existing controls plus four non-Raid cases, as ACH-865 did. Defend (1800) and Withdraw (1350) runs must keep identical hashes under the option. Hard open-road/crossfire raids are report-only.

Per-case gates (no averaging across cases; every cell must pass):

- G0 parity and integrity: default hashes/fingerprint identical; 0 rejected orders; 0 actor/referee disagreements; manifest `action_set_overrides` active on side 0; model/exe hashes recorded.
- G1 mechanism: zero Direct/Pincer plan runs that end before Commit/Engaged (excluding episode end and lifecycle); switches at most half of the All baseline; Screen still used somewhere (ticks greater than 0 in at least one ringed-nest run), not banned.
- G2 subject A favorable 7 and 19: success within the original 1800-tick deadline, losses at most 2, ticks at most 1231 (1.25 x the slowest fixed Direct/Pincer control, 985).
- G3 subject A ringed nest 31/43 and moderate 7/19: success; losses not above the All baseline (1/1 and 1/1); ticks at most 1.05 x baseline.
- G4 subject B (benign control): success in all six, losses not above baseline per case, ticks at most 1.05 x baseline. Subject C: report-only, with prediction "casualties not materially reduced" (post-Commit flips).

## Invalidation (what falsifies the hypothesis)

- G1 fails (latch not binding or still abandoning pre-Commit): measurement or implementation invalid; stop and fix before reading outcomes.
- G1 passes but G2 fails: the favorable stall is caused by post-Commit Screen retreat, not by pre-Commit abandonment; the staging-abandonment hypothesis is false.
- G3 fails (ringed nest or moderate gains casualties): forcing arrival/Commit is itself the casualty cause, and the All-mode "cycle" there is protective stand-off; the latch is not a general fix. Evidence for this risk is already present (item 2: committed ringed-nest assaults cost 4-5 units in two models). I consider a G3 failure for subject A a real possibility, not a remote one.
- G4 fails: the latch is not neutral for a non-cycling model, so it does not preserve beneficial Screen.
- All gates pass: only then run a separate, new-bundle PPO continuation under the same mask (not resuming any All bundle), judged per case against these baselines with the ACH-866 qualified-incumbent idea; this report does not authorize it.

Anti-overfit note: favorable and moderate Raids are training cases, so a pass is a qualification result on known cases, not generalization; ringed nest is the repeatedly used development case. The latch has no tuned parameter, which limits (not eliminates) fitting. Transfer/assessment stay untouched until a candidate is locked.

## Limits

Census counts come from `platoon_plan` events, which record changes only; "pre-Commit abandonment" means no `commit` or `engaged` stage event during that plan run. Baseline runs come from three different executables (ACH-855, ACH-865, ACH-869/870); the experiment must regenerate them from one build. Sampled-policy training behavior (turn520 actor in training: favorable 1241 ticks, 1.47 losses) differs from greedy evaluation. Row 7's signal-to-noise figures use `N = 5` for the favorable Raid (ACH-858 credited 4 of 5 at one loss).

## Artifacts

`runs/ach-871/`: `cycles.py/.json` (plan-run census over ACH-855/865/869/870 outputs), `train_stats.py/.json` and `credit_snr.json` (per-scenario training statistics), `dev_hist.py/.json` (development score distribution), `persistence_probe.py/.json` (offline logit probe). All read existing outputs in place.
