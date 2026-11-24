# ACH-1304 report: development selection versus final generalization

Author: Claude board_1304. Date: November 13, 2026. Status: analysis and
experiment design delivered from existing records; nothing was launched.
Campaign `E:/ach/runs/resilient-20261113T072353960401Z`, lanes 0 and 1 (lane 0:
120 committed updates, selected iteration 75; lane 1: 146 updates, selected 91).
Lanes are independent studies and are never pooled below; the ACH-1303 facts
(three lane-1 final regressions) are reused, not redone.

Evidence classes: **KNOWN** (read from a recorded file), **DERIVED** (arithmetic
or source reading on KNOWN facts), **INFERRED** (needs a stated assumption),
**UNKNOWN** (no recorded file speaks to it). Numbers come from
`tools/analyze_development_generalization.py` (section 9) unless stated.
No unit-name lookup was needed: the analysis uses only manifest design attributes
and codenames, never unit balance data.

## 1. Bottom line

1. **The recorded development gains do not establish out-of-sample improvement
   for either lane.** The two selected checkpoints are 1.0 and 2.1 development
   cases above the initial policy (31.6 and 64.7 points; one case is 31.25
   points), they are the maximum of 120 and 146 greedy evaluations of a series
   whose typical step is about one case, and 93 percent (lane 0) and 74 percent
   (lane 1) of all iterations scored below the initial policy. A stationary-noise
   series with the observed spread typically shows a best-minus-initial of 128
   (lane 0) and 142 (lane 1) points, two to four times the observed gains. Model-
   selection optimism is therefore sufficient to explain the development gains
   (DERIVED, crude null; sections 4.2 and 4.3).
2. **Distribution mismatch is not established, and is not needed.** The three
   panels are disjoint at content level, from one generator, with identical
   mission balance; the numeric distributions are indistinguishable at this size;
   2 of 42 (lane 1) and 1 of 42 (lane 0) uncorrected composition tests reach
   p<0.05 against about 2.1 expected by chance. One difference has a mechanism
   and is worth stratifying for: lane 1's final panel is ridge-heavy (19 of 32,
   against 35 percent of train and 13 of 32 development) and all three
   regressions are ridge cases (section 3.3).
3. **The training run itself shows no sustained learning on its own objective.**
   The sampled train score changes by +0.036 +- 0.040 (lane 0) and -0.031 +-
   0.034 (lane 1) points per iteration, i.e. +4 and -5 points over the whole run
   against an iteration-to-iteration sd of 15 and 17 points, with no sign of a
   trend. Training and
   development scores are essentially uncorrelated (section 4.4). This is a
   warning about the training signal, not a located optimizer or reward defect.
4. **Longer training is not supported as the next step.** Nothing recorded shows
   a rising trend that more iterations would extend. The smallest decisive next
   step is evaluation-only: re-score the existing archive on a fresh, stratified,
   larger panel with a fixed selection rule, then compare on a second fresh final
   panel (section 7). No training is proposed until that result is read.
5. Not recorded, so not claimed: policy entropy, forced versus total decision
   counts, per-case development outcomes, any trajectory (section 5).

## 2. Panel audit (KNOWN)

Method: every one of the 384 used scenarios (2 lanes x 128 train, 32 development,
32 final) was hashed, joined to its manifest row and compared across all six
panels. The trainer's own guard (`validate_resolved_partitions`, frozen source
`lib.rs`) compares canonical scenario **paths** only, so content disjointness
below is an independent check.

| Check | Result |
| --- | --- |
| Scenario file SHA-256 vs manifest `outputs` | 0 mismatches, 0 unlisted, all panels |
| Used rows | the leading `train/0000..N-1` rows of each manifest; unused rows 42/11/11 per lane (never evaluated) |
| Shared scenario sha256, seed, name, row generation seed | none across all six panels; none repeated inside a manifest |
| Shared structural fingerprint (mission, terrain, both force rosters) | none |
| Shared map content | 6 map contents appear in more than one panel, all `flat` terrain (identical by construction); no ridge or choke map is shared |
| Generator | one generator SHA (`1f47f5a0...`) for all six panels |
| Panel seeds | `...904024, 905048, 906072` (lane 0) and `...912216, 913240, 914264` (lane 1); consecutive differences 1024 four times, 6144 once |

Ancestry reading (DERIVED): panels come from one generator with arithmetically
adjacent seeds. Neither seed arithmetic nor the absence of shared content proves
statistical independence; this audit establishes the reported content disjointness.
Both lanes also start from **the same initial policy
bytes** (`initial-actor.json` SHA `ff1c0ba67127d0d9...` in both), so "independent
studies" means independent panels and training seeds, not independent starting
points.

## 3. Composition and difficulty

### 3.1 Composition (KNOWN; counts from manifests and scenarios)

Mission is exactly 50/50 in every panel (64/64, 16/16, 16/16). Terrain, our side:

| Lane | Panel | flat | ridge | choke |
| --- | --- | ---: | ---: | ---: |
| 0 | train / dev / final | 41 / 14 / 11 | 39 / 9 / 9 | 48 / 9 / 12 |
| 1 | train / dev / final | 49 / 10 / 5 | 45 / 13 / 19 | 34 / 9 / 8 |

Force-value ratio, own value, own unit count and horizon medians are within a
few percent of each other (lane 1 own-value median 4163 train, 5623 dev, 5328
final); two-sample KS permutation p-values for own value, own count and horizon
are all above 0.13 (lane 0) and 0.75 (lane 1). Seeded permutation tests over 7
categorical and 7 numeric variables x 3 panel pairs: lane 0 1/42 below 0.05
(train vs final `faction_own`, p=0.011, cortex 17 of 32 against 28 percent), lane
1 2/42 (train vs development `regime`, p=0.026; train vs final `terrain`,
p=0.019). Expected by chance: 2.1. Panels of 32 have little power, so this is
description, not equivalence.

### 3.2 Headroom is asymmetric (KNOWN)

The initial policy wins **every Defend case** it saw (train 64/64 in both lanes,
final 16/16) and only a minority of Raids: train 17/64 (lane 0) and 26/64 (lane
1); final 5/16 and 4/16. Positive primary credit and any measurable gain can
come only from Raid cases (37 percent and 30 percent of train cases; about 11 to
12 per 32-case panel), while the 20 to 21 initial successes per panel can only be
lost. Raid wins are terrain-concentrated: lane 1 train Raid wins are ridge 10/23,
flat 16/26, choke 0/15; lane 0 are ridge 3/19, flat 12/20, choke 2/25.

### 3.3 Panel difficulty is not anomalous, with one exception (DERIVED)

Composition-expected initial mean (mission x terrain strata of the train
initial reference rows) against the actual initial mean:

| Panel | Actual | Expected | SE | z |
| --- | ---: | ---: | ---: | ---: |
| lane 0 development | 802.1 | 697.0 | 54.4 | +1.93 |
| lane 0 final | 673.1 | 638.1 | 49.3 | +0.71 |
| lane 1 development | 673.2 | 709.2 | 55.6 | -0.65 |
| lane 1 final | 641.7 | 686.3 | 55.9 | -0.80 |

The same initial policy scores 802, 673, 673 and 642 on the four 32-case panels
(sd 71, close to the roughly 83 a binomial 32-case mean predicts), 649 and 721 on
the two 128-case train panels. Lane 0's development panel is the one easy
outlier: INFERRED (assuming the initial policy wins all 16 Defend cases there,
as it does elsewhere) it wins about 9 of 16 development Raids against 27 percent
on train and 31 percent on final. That leaves little room above the initial
score (a ceiling effect) and makes lane 0's selected 26/32 a small step on an
easy panel. Lane 1's final is the ridge-heavy panel: 19 ridge cases and every
lane-1 regression (Raid/ridge 2 lost of 4 initially won, Defend/ridge 1 of 8).
That is 3 flips in 19 cases with no gains, uncorrected p=0.019 on one composition
test. It is a plausible amplifier of the observed -95.5, not an established
cause.

## 4. What the recorded histories establish (KNOWN / DERIVED)

### 4.1 Selection mechanics (source: frozen `gradient_training.rs`)

Development is 32 fixed (scenario, seed) cases evaluated **greedily** after every
update; the incumbent changes on a strictly greater mean score. Training is 128
fixed (scenario, seed) cases per iteration, **sampled** at temperature 1.0 with
credit `(sampled episode score - frozen initial greedy score on the same
case)/1000` shared by every eligible decision. Each development evaluation is
therefore (assuming engine determinism, section 5) a deterministic function of the
weights: there is no re-roll noise, and
the selection effect comes from taking the maximum over many nearby weight
settings on one finite panel. One development case is 31.25 points. The selected
iteration equals the strict-greater scan of the recorded scores in both lanes.

### 4.2 The development series

| | Lane 0 | Lane 1 |
| --- | ---: | ---: |
| Initial development score (successes) | 802.09 (about 25) | 673.18 (21) |
| Selected iteration, score, successes | 75, 833.65, 26 | 91, 737.92, 23 |
| Selected minus initial | +31.57 = 1.01 cases | +64.74 = 2.07 cases |
| Latest minus initial | -0.85 | -31.82 |
| Series mean (sd) | 752.3 (50.9) | 620.1 (55.3) |
| Iterations above / below initial | 8 / 112 of 120 | 38 / 108 of 146 |
| Success counts (min to max) | 18 to 26 | 15 to 23 |
| Lag-1 autocorrelation | 0.44 | 0.66 |
| Mean adjacent-iteration change | 1.09 cases (sd 1.70) | 1.04 cases (sd 1.45) |
| Runs of equal success count | 77 of 120 | 96 of 146 |

- A single update changes greedy development outcomes by about one case on
  average, and the first update of lane 0 moved development by **-64.4 points (two
  cases, 25 to 23)**. ACH-1303 found near-tied logits (margins 0.004 to 0.1 in
  synthetic probes), so argmax plans flip with tiny weight changes
  (CANDIDATE, not shown to be the cause). The consequence is measured: the
  selected "improvement" is about the size of one routine step.
- The selected iteration is a local peak. Selected minus the mean of its
  neighbours is +31.7 (+-1), +31.9 (+-3), +66.9 (+-5), +76.7 (+-10) for lane 0
  and +48.4, +69.6, +95.9, +126.0 for lane 1.
- Post hoc, descriptive only (windows were not fixed before the outcomes were
  known): neighbour mean minus initial is -0.3 (lane 0, +-3) and -4.9 / -61.3
  (lane 1, +-3 / +-10). The smoothed development level sits at or below the
  initial level, which is consistent with final deltas of +0.2 and -95.5 (+-104.2),
  but does not validate any window.
- Lane 0 has a 37-iteration plateau (iterations 72 to 108, one dip to 22) at 24
  to 26 successes, i.e. about the initial 25, after an earlier dip; lane 1 has a
  low basin at 15 to 16 successes during iterations 99 to 111. The dips and plateaus are discrete
  behaviour modes, not smooth progress.

### 4.3 How much optimism is expected? (DERIVED, crude)

Stationary AR(1) null with the observed spread and autocorrelation and no true
change (4000 simulations, seed 20261113; the observed spread also contains slow
drift, so this is an illustrative assumed model):

The model is fitted after inspecting the series; the simulated initial value is
also a stationary draw rather than conditioning on the actual observed initial
score. Its tail fractions are descriptive simulation results, not calibrated
selection p-values, a proof of no improvement, or a bound on true optimism.

| | Lane 0 | Lane 1 |
| --- | ---: | ---: |
| Effective independent looks | 46.5 | 30.3 |
| Observed best minus initial | 31.6 | 64.7 |
| Null best minus initial: median / p95 | 128.2 / 219.9 | 142.0 / 241.4 |
| P(null >= observed) | 0.97 | 0.89 |
| Observed best minus series mean | 81.3 | 117.9 |
| Null best minus series mean: median | 126.3 | 137.7 |

A structural cross-check agrees in order of magnitude: the paired standard error
of a 32-case panel is about `1000*sqrt(q/32)` = 31 to 56 points for discordance
q between 0.03 (the adjacent-iteration rate) and 0.10 (the lane-1 final rate),
and the expected maximum of 30 to 47 effectively independent looks is 2.0 to 2.2
sigma, i.e. 63 to 123 points of expected optimism. The observed gains (32 and 65)
are inside that range. What this does **not** show: that the true effect is zero.
It shows the records cannot distinguish a small true gain from none.

### 4.4 Training signal (KNOWN)

| | Lane 0 | Lane 1 |
| --- | ---: | ---: |
| Sampled train score, first 10 / last 10 iterations | 609.8 / 612.9 | 682.2 / 667.0 |
| Slope per iteration (naive SE) | +0.036 (0.040) | -0.031 (0.034) |
| Greedy initial reference mean on the same 128 cases | 649.3 | 721.2 |
| Sampled minus greedy reference, first 10 / last 10 | -39.6 / -36.5 | -39.0 / -54.2 |
| Pearson dev vs train, same iteration | 0.05 | 0.18 |
| Pearson dev(k-1) vs train(k) / of iteration changes | 0.25 / -0.13 | 0.22 / 0.06 |

Sampled training scores and greedy evaluation scores are different quantities
and are reported side by side, never as one curve. The recorded early training
mean is about 39 points (4 percent) **below** the greedy initial baseline.
Sampling from near-flat logits is a candidate explanation; this comparison also
spans changing policies and does not establish that sampling must reduce return.

Credit (eligible = sampled decisions with more than one legal action):

| | Lane 0 | Lane 1 |
| --- | ---: | ---: |
| Eligible decisions per iteration, first 10 / last 10 | 15,397 / 15,463 | 13,836 / 14,337 |
| Positive / negative / zero (share of eligible) | 36.0 / 46.6 / 17.4 percent | 27.9 / 48.5 / 23.6 percent |
| Positive share of nonzero, first 10 / last 10 | 0.438 / 0.441 | 0.381 / 0.361 |

DERIVED: the recorded sampled-versus-greedy-reference gap is negative (about
-0.04 per episode in the first iterations); the baseline/behavior difference is
a candidate mechanism, not a general theorem that equal policies must have
negative expected credit. Between 56 and 64 percent of nonzero credit is
negative, and every Defend case (half the panel, 64/64 initial wins) can only
contribute zero or negative primary credit. The gradient therefore mostly says
which sampled actions to make less likely. Whether that drives drift, flattening
or nothing cannot be told without entropy logs. It is a recorded property of the
frozen contract (`actor_advantage_contract` in `report.json`), not a defect found
here.

### 4.5 Reward components (KNOWN)

Across iterations the development survival (about 9.7 to 10.1), protected-asset
(3.8 to 4.0), action-penalty (0.03) and loss-debt (0) components are nearly
constant. The movement is in `primary` and `raid_progress`: lane 1 primary 656.3
(iteration 1) to 718.8 (selected) to 603.1 (last-10 mean); raid progress 3.58 to
5.37 to 2.85; lane 0 primary 718.8 to 812.5 (selected), raid progress 4.81 to 6.90.
So the selected spike is Raid outcomes, consistent with section 3.2. Component
sums cannot be split by mission on the development panel because per-case
development results were never recorded.

## 5. Unknowns (not recorded or not testable here)

- Policy entropy and logit margins on real inputs; the entropy coefficient (0.02)
  is configured but no entropy was logged (no `entropy` key in any history row).
- Forced versus total decisions: only the eligible (more than one legal action)
  count exists; total and forced counts are absent.
- Per-case development outcomes for any iteration (only per-iteration sums), so
  development Raid/Defend/terrain breakdowns and per-case flip sets are unknown.
- Greedy train-panel scores after iteration 0; true out-of-sample value of any of
  the 268 archived policy files; per-decision traces of any evaluation.
- Whether lane-1's ridge excess in the final panel changes outcomes at all (3
  flips in 19 cases), and whether the Raid/ridge brittleness is policy-specific or
  generic (ACH-1303 left this open).
- Whether the engine is deterministic for a fixed scenario, seed and policy
  (assumed; the greedy development series would be noise-free if so).

## 6. Hypothesis scorecard

| Hypothesis | Evidence for | Evidence against / limits | Status |
| --- | --- | --- | --- |
| Selection optimism (winner's curse on a 32-case greedy panel, 120 to 146 looks) | selected = local peak (+32 to +126 over neighbours); gains of 1 to 2 cases equal one routine step; null bound 128 to 142 points | crude null; no out-of-sample replication yet | **Sufficient explanation; not yet tested out of sample** |
| Distribution mismatch (panel shift) | lane 1 final is ridge-heavy and all 3 regressions are ridge; lane 0 development panel is easy for the initial policy (z=+1.9) | counts of tests at chance; numeric shift absent; mission balance exact | **Not established** |
| True degradation by training | lane 1 latest 31.8 below initial; 108/146 iterations below initial | train objective flat; neighbour-smoothed dev at initial level; no control | **Open** |
| Optimizer or reward bug | none found | components reconstruct from outcomes (ACH-1303); no rising train curve to be wrong about | **Not established** |
| Low-signal credit (greedy baseline, sampled behaviour, Defend saturated) | net-negative credit, flat train score, 30 to 37 percent of cases can give positive credit | entropy unlogged; no ablation | **Candidate** |

## 7. Smallest controlled next experiment (proposed, not authorized or run)

Question: does selecting from the existing training runs with a larger,
stratified, fixed-rule panel produce a checkpoint that beats the frozen initial
policy on a fresh final panel, and does the original development-selected winner
replicate its final result? This tests selection and coverage **before** any new
training, and needs no source or policy change.

Why this first: it draws candidates from the 268 archived policies (both lanes:
121 + 147 policy files present, none missing). Its 8,192 proposed episodes are
about one fifth of the combined overnight charged episode count,
and separates the three live hypotheses. A new training run cannot, until the
selection protocol is known to work.

Frozen inputs (hash and record before generating any panel):
- Baselines: the shared initial actor (`ff1c0ba67127d0d9...`), each lane's
  existing dev-selected winner (`best-policy.json`, SHA prefixes `95f52e6271...`
  lane 0, `f80f750453...` lane 1; the final-evaluation `winner.json` has the same
  parameters in different formatting per ACH-1303 for lane 1; lane 0 not checked),
  each lane's latest archived iteration (120 / 146), and the archive itself.
- Build: frozen evaluator/trainer identity `462fe44ee52ba0ce` (the build that
  produced the final results), side 0, `resource_value_v1`, **greedy** evaluation,
  one pass, no retries; policy trace off (as in the original finals).
- Generator: the existing generator SHA `1f47f5a0...` with **new** seeds, drawn
  and committed before use, not adjacent to the six existing panel seeds; the
  stratification uses design attributes only (never outcomes).

Fresh panels, per lane, generated outcome-blind:
- **V (selection panel): 128 cases**, quotas mission x terrain, 6 strata of 21 or
  22, balanced across the size buckets within each stratum by round-robin from a
  larger pool taken in generator order.
- **F (final panel): 256 cases**, 6 strata of 42 or 43, built the same way, sealed
  (hash recorded, not evaluated) until R1 has chosen.
- Both audited with this tool's content checks (extend `overlap_matrix`) against
  all six existing panels and each other before any native call.

Candidate set (rule applied by `tools/analyze_development_generalization.py`,
final-outcome-blind; it reads only the development series): iteration 0, selected,
latest, every 10th iteration, the 5 highest and 5 lowest development scores.
Lane 0: 23 checkpoints (0,10,12,13,14,17,20,30,40,50,57,58,60,70,71,75,80,90,
98,100,110,111,120). Lane 1: 25 (0,5,10,13,20,30,40,50,60,70,80,89,90,91,92,100,
103,104,106,107,110,120,130,140,146).

Selection rule R1 (explicit; design values derived from the number of looks and
binomial arithmetic, not tuned on exposed outcomes; root freezes them before
panels exist). For each candidate k other than the initial policy, on V:
- `delta_k` = paired mean score difference against the initial policy, and
  `SE_k` = sd of per-case differences / sqrt(128).
- Eligible iff `delta_k >= 2.87 * SE_k` (proposed normal-approximation Bonferroni
  guard for at most 24 non-initial candidates, nominal one-sided 5 percent),
  the Defend stratum net successes against the initial are `>= -1`,
  and the Raid stratum net successes are `>= 0`.
- Select the eligible candidate with the largest `delta_k`; ties go to the earlier
  iteration. If none is eligible, select the initial policy ("no checkpoint
  beat the initial by the pre-declared rule"; a valid, informative outcome).

The 2.87 proposal rounds up `Phi^-1(1 - 0.05/24) = 2.8653`; the earlier 2.8
draft would give a normal-tail union bound of about 6.1 percent over 24 looks.
This is design arithmetic, not a proven finite-sample error guarantee for the
discrete, estimated-SE score differences. Root must freeze the statistical
assumptions and handling of zero SE before any future registration.

Primary comparisons on F (each evaluated once; lanes analysed separately, never
pooled): R1-selected minus initial; dev-selected winner minus initial (a direct
replication of the overnight result on fresh data); R1-selected minus winner.
Secondary: latest minus initial; mission and terrain strata, with counts only.
Decision statistic is the paired difference with a 95 percent paired bootstrap
interval (10,000 seeded resamples). Pre-declared diagnostics on V (no decision
uses them): Spearman rank correlation between the 32-case development score and
the V score across candidates, the OLS slope of V on development score with a
bootstrap over cases (the shrinkage factor), and the V-versus-iteration trend.

Sizing (DERIVED): paired standard error approx `1000*sqrt(q/n)` points.

| n | q=0.03 | q=0.05 | q=0.10 | q=0.20 |
| ---: | ---: | ---: | ---: | ---: |
| 32 | 30.6 | 39.5 | 55.9 | 79.1 |
| 128 | 15.3 | 19.8 | 28.0 | 39.5 |
| 256 | 10.8 | 14.0 | 19.8 | 28.0 |

With n=256 and q=0.10 an effect of about +49 points reaches 80 percent power one-
sided at 5 percent (2.49 SE); at n=32 the same effect is 139 points, which is why
the original panel could not confirm a gain of 32 to 65. F=256 and V=128 are
chosen on this arithmetic and on cost, not on any exposed outcome.

Budget (finite, hard-capped): lane 1 = 25 x 128 + 4 x 256 = 4,224 episodes; lane 0
= 23 x 128 + 4 x 256 = 3,968; **total 8,192 episodes** (cap 8,400; the overnight
campaign was charged 43,584). At 5,300 to 5,600 ticks per episode this is about
45M native ticks, or **roughly 2.4 to 5.9 hours** of the 16-worker machine at the
recorded 2.1k to 5.2k ticks per second (the lower rate is the 32-case development
phase, probably pessimistic for 128 and 256-case batches). Run lane 1 first; no
episode is replaced if it fails; a failed lane stops, it is not retried.

Interpretation, fixed before data (qualitative; no numeric threshold is adjusted
after seeing V or F):
- Winner and R1 both indistinguishable from the initial on F, and V ranks do not
  track development scores: results are consistent with selection optimism and
  provide no demonstrated gain on this F; they do not prove its causal explanation.
  Investigate the training signal (baseline/sampling gap,
  log entropy) before any further iterations.
- R1-selected beats the initial on F while the winner does not: the selection
  protocol was the weak link; adopt the stratified panel and fixed rule, then
  consider longer training under it.
- The winner reproduces a loss on F, or latest is clearly worse: real
  out-of-sample degradation (or Raid/ridge fragility); escalate to the ACH-1303
  trajectory capture on unexposed cases before changing the optimizer.
- Mixed results are reported as mixed.

Longer training versus coverage: nothing in the records favours more iterations
(sections 4.2 to 4.4). Stronger development coverage costs less, is testable on
archives that already exist, and addresses the measured weakness: a 32-case panel
with 16 Raid cases (about 11 of them non-wins) and about 30 effective looks.

Gates before any native call: root approval of the native allowance (this ticket
grants none), frozen candidate rule and R1 text, seeds and panel hashes recorded,
disjointness audit clean, panel F sealed, exclusive use of the evaluator build.

## 8. Not done and constraints honoured

- No native episode, Cargo build, training, optimizer step, checkpoint evaluation,
  replay, label creation, pooling of lanes, threshold tuning or policy change.
- Final results were read only to describe the exposed panels (sections 3.3 and
  4.2); no value, window or threshold in section 7 comes from them.
- Source reading used the frozen snapshot
  `E:/ach/profiles/resilient-training-ready-20261112-v5/frozen-source/ach`.
- The task page, `index.md`, ACH-1303 files and all campaign files are unmodified.

## 9. Helper and verification

New (read-only; stdout only; paths via `tools/ach_data_paths.py`; no drive
literals): `tools/analyze_development_generalization.py` and
`tools/test_analyze_development_generalization.py`.

Usage: `python -B tools/analyze_development_generalization.py <run-name-or-absolute-path> [--lane N] [--json] [--permutations N] [--simulations N] [--seed S]`.

Commands and results:
- Real campaign, read-only: `python -B tools/analyze_development_generalization.py
  resilient-20261113T072353960401Z` exit 0 in about 7 s (also `--json`). Campaign
  before and after: 7,502 files, 317,517,347 bytes, newest mtime unchanged
  (1794587109.03).
- `python -B -m unittest test_analyze_development_generalization` (from `tools/`)
  and `python -B -m unittest tools.test_analyze_development_generalization` (repo
  root): 19 tests, OK, synthetic temporary fixtures only.
- Mutation checks on a scratch copy (8): swapped gain/loss definition, dropped
  sha key from the overlap check, `>=` instead of strict-greater selection scan,
  inverted credit share, success floor, dropped selected tag, path-rebase anchor,
  points-per-case constant. All are killed; the `>=` mutation first survived and
  the fixture was changed to include a tied maximum.
- During development two bugs in the helper were found and fixed by looking at
  real output: the final-pair join used a key mismatch (empty group tables and a
  missing composition-adjusted row).

## 10. Limitations

- Two lanes, one campaign, one shared initial policy; no replication.
- The AR(1) null is crude; the series contains slow drift and discrete modes.
  Naive slope standard errors ignore autocorrelation. The "neighbour mean" windows
  are post hoc.
- Development initial and Defend/Raid splits are inferred from aggregates (+-1
  case); composition-adjusted z-scores use train-panel stratum variances.
- Permutation tests have low power at n=32 and are uncorrected; structural
  fingerprints use manifest rosters, not positions.
- The sizing table assumes symmetric success flips; a real discordance rate may
  differ, and the throughput range comes from 32-case batches.
- Whether stratification by mission, terrain and size is the right axis for the
  next panels is a design judgement; a different split (for example by force
  ratio) could be preferable and cannot be chosen from these data.
