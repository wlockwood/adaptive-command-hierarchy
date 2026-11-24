# ACH-1303 report: the three overnight success-to-failure regressions

Author: Claude board_1303. Date: November 13, 2026. Status: diagnosis delivered
from existing records; nothing was launched. Campaign
`E:/ach/runs/resilient-20261113T072353960401Z`, lane 1, selected iteration 91
(analysis cites the lane's 64 raw final results, the frozen scenarios/catalog, both
policy files, `training.jsonl`, the actor archive, and the frozen source
snapshot in `E:/ach/profiles/resilient-training-ready-20261112-v5/frozen-source/ach`,
whose build identity `462fe44ee52ba0ce` matches the campaign's frozen trainer).

Evidence classes used below:

- **KNOWN**: read directly from a recorded file.
- **DERIVED**: arithmetic or source reading on KNOWN facts; assumptions stated.
- **CANDIDATE**: a policy/seam difference that fits the evidence but is not
  shown to cause the outcome.
- **UNKNOWN / MISSING**: no recorded file speaks to it.

No replay, event stream or per-decision log of any final evaluation exists, so
nothing here describes what a unit did tick by tick, and no replay was watched.

## 1. What the evidence can and cannot say

Each final evaluation directory holds one `result.json` (outcome totals, score,
`native_ticks`) beside its request; the attempt `stdout.log`/`stderr.log` are
empty. The `evaluate` job does not enable `policy_trace`, so the platoon plan
choices, logits, masks, orders and positions were not retained. Evaluation is
**greedy** (argmax over the masked logits, `runtime.rs` around line 1974) and the
engine is expected to be deterministic for a fixed scenario/seed/policy (not
tested here), so these six episodes should be reproducible; the capture proposal
in section 7 gates on exactly that. Identity checks passed for all 64 lane-1
results (policy file SHA, scenario SHA, seed, side): the helper reports zero
integrity problems.

The recorded controlled difference is the policy. Both runs share scenario SHA,
seed, side and build. Attribution to policy alone assumes deterministic execution;
that assumption was not tested, and there is no recorded trajectory to establish
which plan or execution path caused a failure.

## 2. Failure-by-failure

### Index 14: Raid, 160 spawns (scenario `0014.json`, seed 1278810477837320701)

KNOWN

- Our force: 82 mobile units (Quickshot, Prometheus, Medusa, Lance, Karkinos,
  Decurion, Phobos, Wheelie scouts, ...), squads of 10, four Wheelie scouts on
  reconnaissance. Enemy: 75 mobile units (Banisher, Brute, Pounder, Wolverine,
  Sheldon, ...) plus the Bot Lab target. Ridge map, deadline 6900.
- Success criterion: destroy the named target with witnessed destruction;
  `resource_value_v1` also requires the actor to report completed.
- Initial: target destroyed, `objective_met`, 2779 ticks, 54 losses, 52.2 percent
  of initial combat value lost.
- Selected: target damage 0.6909, **no completion by the deadline**, ran the full
  6900 ticks, 68 losses, 82.0 percent of value lost, **14 units alive** at the
  end, actor reason `evidence_unavailable` (not `lost_force`).
- Score 1025.74 to 15.98. DERIVED: 15.98 = survival 2.16 + 20 x 0.6909; the
  1000 point primary is the whole gap.

DERIVED

- The selected run lost 14 more units than the initial win and ended with
  survivors at the deadline. On the two Raids it still wins, the selected policy
  is 18 to 32 percent slower (section 3). Extrapolating the larger ratio gives
  2779 x 1.32, about 3670, inside 6900. That comparison does not rule out a
  case-specific delay or establish whether attrition preceded the delay.

CANDIDATE

- Either an attrition failure (the larger, costlier fight the initial won
  narrowly: it already lost 52 percent) or a stall after heavy loss. The data fit
  both. Source reading shows a staged plan can sit in standoff up to 240 ticks
  (Pincer staging, `platoon_plan.rs` constants), `Regroup` is always legal in a
  Raid, and the selected network has the largest bias for regroup.

UNKNOWN / MISSING

- When the 69 percent damage was dealt, when the 68 losses occurred, whether the
  14 survivors fought or idled for the last thousands of ticks, which plan was
  active, and whether the scouts or squad count (8 squads, feature caps at 8)
  mattered. Missing: plan/decision log, per-tick own/enemy counts, target health
  series.

Seam: platoon plan selector -> plan stage machine (Approach/Staging/Commit
timing) -> formation execution. Not an Operations/Quartermaster case: economy
counters are zero.

### Index 15: Defend, 8 spawns (scenario `0015.json`, seed 7467081049685826712)

KNOWN

- Our force: one Sprinter (690 hp, speed 111, 120 nominal dps, range 230) and the
  protected Bot Lab (2900 hp, only builder) plus a Radar Tower. Enemy raid
  platoon: three Satyr (550 hp, 30 dps, range 400) and one Goblin (200 hp, 26.7
  dps, range 261). Value parity: 223 versus 242. Ridge map, deadline 3300.
- Success criterion: `ProtectUntil`: true only if the lab is alive at exactly tick
  3300 (`evaluation.rs` lines 119-124). It is not "kill the raiders".
- Initial: no losses, lab at full health (deficit 0.0), success at 3300.
- Selected: **protected asset lost** (`target_lost`), own unit also lost, the
  episode ended at tick 1501. Score 1019.95 to -0.034.

DERIVED (inference; assumption: the lab is the sole controlled builder and idle all
its life; the world accrues 1/30 s per tick for an idle builder)

- Recorded `idle_builder_seconds` is 110.0000 in the initial run (3300 ticks, lab
  alive throughout) and 49.8000 in the selected run, which puts the lab's
  destruction at **about tick 1494**, roughly 7 ticks before the episode ended.
- A straight-line nominal timeline for the enemy raiders reaches the same
  magnitude: about 620 ticks to cover roughly 1060 elmos to Satyr range, then
  about 745 ticks to kill 2900 hp at about 117 combined dps, about 1370 ticks
  against the observed 1494. So the lab's death time is **consistent with the
  raiders arriving and shooting essentially unopposed**. This does not measure
  the defender's effect; it shows that no long delay by the Sprinter is needed to
  explain the timing, and that the Sprinter did not stop them.
- The implied order count (penalty residual) is 48 actions in the initial run and
  34 in the selected run, so the selected run was issuing orders at a higher rate
  per tick in a shorter episode.

CANDIDATE

- The learned Defend mapping changed much more than any other part of the network
  (section 4). One-state synthetic probes show the initial network is nearly
  flat for a Defend state (logit margins of 0.004 to 0.1) while the selected one
  prefers direct/regroup/screen by about 1.0 over pincer. That is the mechanism
  class (plan choice for a lone fast defender), not evidence of what happened.
- The initial run's zero-loss defense with no protected-asset damage in a near-parity fight points to
  positional play or visibility-dependent enemy behaviour (kiting/screening).
  Nothing recorded says which.

UNKNOWN / MISSING

- Enemy path, first contact tick, whether the Sprinter engaged, died before or
  after the lab, and what the enemy did in the initial run. Missing: plan log, both
  sides' positions and health.

Seam: platoon plan selector for a **single-squad** platoon. Planner rules assume
two or more squads for Pincer/Screen differentiation (`platoon_plan.rs` header);
with one squad every plan degenerates to one role (`role_at`: Direct=Spearhead,
Screen=Screen, Pincer=FlankLeft, Regroup=Assemble at the asset). Plus the Defend
referee, which scores asset survival at one tick only.

### Index 30: Raid, 6 spawns (scenario `0030.json`, seed 4805138167025564184)

KNOWN

- Our force: one Hound (1200 hp, 255 damage per 3.3 s volley = 77 dps, range 650).
  Defenders: Wolverine (750 hp, 710 range, 42 dps) and Aggravator (740 hp, 475
  range, 41 dps) 388 elmos in front of the target Bot Lab (2900 hp). Value 390
  against 341. Ridge map, deadline 3600.
- Initial: target destroyed at 1765 ticks, **zero losses**.
- Selected: target damage 0.7923, **entire force lost** (`lost_force`), 3600
  ticks recorded. Score 1033.47 to 15.78 (selected = 20 x 0.7923 - 0.06 action
  penalty).

DERIVED

- Volleys: 0.7923 x 2900 / 255 = **9.0 volleys landed against 12 needed**
  (11 x 255 = 2805 < 2900). The selected Hound dealt about three quarters of the
  required damage, then died roughly three volleys (about 10 s) short.
- The initial win took no loss at all, although at their start positions both
  defenders are within reach of where a Hound firing from 650 elmos would stand
  (262 and about 150 elmos from x of about 2550 against ranges 475 and 710). The
  selected Hound lost its 1200 hp, which is about 14 s of both defenders firing
  at nominal DPS if repair, missed shots and other modifiers are ignored.
  Initial zero casualties does not establish its surviving health or exposure:
  it could have taken substantial damage and still won. A different policy-driven
  trajectory is a candidate explanation, conditional on determinism, rather than
  an observed cause.
- Time is not the constraint: 1765 is 49 percent of the 3600 window.

CANDIDATE

- Plan choice for a lone Raid unit: Pincer staging on a flank offset, Screen at a
  standoff short of range, or Regroup. In generated Raid scenarios the controlled
  side's `rally` equals the target position, so Regroup does not retreat in a
  Raid (section 3).

UNKNOWN / MISSING

- Path, which plan the selected network used, whether it engaged a defender
  instead of the lab, when it died. Missing: the same trace as above.

Seam: platoon plan selector -> plan geometry/anchors (`rally`, standoff,
flank offsets) -> executor (target selection and exposure).

## 3. Cross-case findings (KNOWN unless noted)

1. **Rally is the raid target.** `prepare-procedural-battles.py` line 245 sets
   `rally = asset` for both bots. Verified over all 192 lane-1 scenarios (128
   train, 32 development, 32 final): the controlled side's rally equals the
   `protected-asset` position (own asset in Defend, the enemy target in Raid).
   The planner's Regroup/Assemble anchor is `asset.unwrap_or(rally)`
   (`platoon_plan.rs` around line 1274), and a Raid has no own asset, so Regroup
   in a Raid points at the enemy objective, not away from it. The comment-level
   description "assemble at the rally" and the weak-force Regroup rule are
   therefore not retreats in Raid scenarios. Consequence is CANDIDATE only: no
   trace shows a unit obeying it. Whether the order grants `ChangeFormation`
   (which decides if every Raid plan runs in Charge mode) was not verified.
2. **Raid is mostly inert for both policies.** Of 16 final Raids, 5 never
   damaged the target and lost nothing (both policies, score about 12, run to
   the horizon). The four initial Raid wins (indices 6, 14, 28, 30) were all on
   ridge maps; initial Raid success by terrain in the training panel was ridge
   10/23, flat 16/26, choke 0/15 (final choke 0/4 for both policies). Not a
   cause of the three regressions: all three are ridge, which is 11 of the 16
   final Raids.
3. **The selected policy is slower where it still wins.** Kept Raid wins
   (6, 28): 1351 to 1783 ticks (+432) and 3073 to 3619 (+546). It was never
   faster on a shared win. Lateness alone does not reach the deadline in the
   regressions (section 2).
4. **Scores are bimodal.** 1000 point primary versus about 12 for a non-lost Raid;
   a flip changes the 32-case mean by 31.9 points, so -95.5 is three flips
   (14: -1009.8, 15: -1020.0, 30: -1017.7, together -95.2 of the -95.5 mean change)
   with small changes elsewhere netting -0.2. The reward
   structure is reconstructable from the outcome: the helper rebuilds survival,
   asset, raid progress and time bonus for all 64 results with the residual
   always inside [0, penalty cap], that residual being the unrecorded action
   penalty.

## 4. Candidate-policy differences (recorded policies, no trajectories)

- Selected parameters equal archive iteration 91 (`best-policy.json`,
  `actor-archive/iteration-000091.json`); the file bytes differ only in
  formatting (SHA 3e95c9... for `winner.json` versus f80f75... for the archive).
- The selected network is far from the initial one: parameter L2 distance 6.77 against an
  initial norm 6.79 (maximum single change 2.09). The largest first-layer shifts
  are Defend inputs (`mission_raid` moved 0.29, rank 58 of 76; `intent_raid` 0.0;
  Raid target/stage features up to about 1.2): `nearest_contact_to_asset_map_fraction` (shift 3.42 vs
  initial 3.44), `protected_asset_present` 2.21, `mission_defend` 2.21,
  `protected_asset_health_fraction` 2.10. Output biases:
  regroup +0.119, pincer +0.058, direct +0.031, screen -0.009.
- One-state **synthetic probes** (authored feature vectors, **not** recorded
  inputs or replays; hypothesis-generating only):
  - Defend, one unit, asset healthy, contact far to near: initial logits
    within about +/-0.1 with margin 0.004 to 0.10 (choice flips direct -> pincer);
    selected logits direct/screen/regroup 0.85 to 1.14, pincer 0.13 to 0.16
    (choice regroup, then direct, margins 0.006 to 0.044). Both are near ties,
    so greedy choice is fragile, and the policies disagree about the same state.
  - Fresh Raid with a known target: initial prefers regroup (0.73, margin 0.5);
    selected prefers pincer or regroup with a small margin (0.07 to 0.10).
- Iteration 91 is the single highest of 146 development scores: 23/32 successes,
  where the 146 iterations range 15 to 23 and 22 occurred 7 times and 23 once.
  Mean development score over iterations is 620.1, below the initial 673.2; 38
  of 146 exceed the initial. Iteration 91 sits between 90 (21 successes) and 92
  (22) with weight steps of 0.5 to 0.8, so the network is moving fast. This is
  selection from a noisy 32-case panel; further analysis belongs to ACH-1304 and
  is not duplicated here.
- Training context (CANDIDATE, for ACH-1304): the actor advantage baseline is
  the initial policy's own greedy score on the same case; the initial policy
  scored 64/64 on training Defend cases and 26/64 on training Raid cases. For
  those Defend cases a sampled rollout cannot meaningfully beat the baseline, so
  the gradient there can mostly say what to avoid rather than what to do.

## 5. Responsible hierarchy seams

1. Platoon plan selector (learned argmax over direct/screen/pincer/regroup, 60
   tick dwell) is the only component that differs between paired runs. It is
   where all three cases diverge.
2. Plan geometry: anchors that use `rally`, standoff and flank offsets. The
   rally-equals-target scenario convention makes Regroup mean something different
   in Raid than in Defend. Single-squad platoons collapse the multi-squad roles.
3. Mission referee: Defend scores the asset at one tick; Raid requires witnessed
   destruction and actor completion. No seam failure here; they explain how
   partial progress (0.69, 0.79) still scores as failure.
4. Not implicated by the evidence: Operations, Quartermaster, economy, route or
   terrain learning (all economy counters zero; no builds) and the reward profile
   (components reconstruct from the outcomes; only the unrecorded action penalty
   is a residual). Engine determinism is assumed, not tested.

## 6. Independent development reproductions (proposed, not run)

Author them independently of these three cases (new seeds, hand-chosen layouts,
different unit pairs), keep a development/prospective split, and decide pass/fail
before running. No exposed final case, label or score may enter the cases.

- **R1, planner-only unit test, no native episode.** In `ach-core` planner tests,
  Raid order with `rally` at the target and no own asset: assert Regroup's
  Assemble anchor equals the target and the weak-force Regroup rule moves toward
  it. Documents the seam cheaply. (A Rust file, so it is a separate claim for
  whoever owns that test directory.)
- **R2, lone defender versus a small raid.** Hand-authored 1 versus 3 to 4 on a
  flat then ridge map, asset 1000+ elmos behind, near value parity. Policies:
  initial, selected, and four constant single-action policies. Observe asset
  death tick, defender death tick, first contact tick, plan sequence. Separates
  "which plan type protects" from "learned switching".
- **R3, lone raider versus a screened target.** Hand-authored lab fronted by two
  defenders at 300 to 450 elmos, same constant-action set; vary defender
  spacing. Observe time-to-first-volley, volleys landed, loss tick, exposure
  time inside defender range.
- **R4, mid-size raid with attrition.** 20 versus 20 authored raid with a
  recorded health series; check whether survivors keep attacking after the
  weak-force threshold (35 percent peak health) or regroup.
- Each reproduction needs a parity check first: the exact recorded outcome must
  reproduce for a known policy before its trace is trusted.

## 7. Missing-trajectory capture proposal (UNLAUNCHED)

Not launched. It is a native evaluation of three already-exposed final cases,
used only for diagnosis, never as labels or for policy selection.

- Scope: at most six episodes (3 cases x initial/selected), no retries, one pass.
  The finite prospective ceiling is **27,600 native ticks**:
  2 x (6900+3300+3600). The historical total of 19,845 ticks
  (2779+6900+3300+1501+1765+3600) is an expectation, not a cutoff guarantee.
- Build: the frozen source snapshot / frozen trainer identity `462fe44ee52ba0ce`,
  not the current checkout.
- Instrument: policy trace on (`policy_trace`, per-decision inputs, logits, mask,
  action) plus replay/evidence output via the runner's `--evidence full`
  (confirm flags against the built binary's `--help` first).
- Output: a new folder outside the campaign; the campaign is not touched.
- Proposed operational ceilings, subject to a separately sealed Root contract:
  one worker, 180 s per episode, 1200 s for the whole window, 1.5 GiB per child,
  10 GiB retained window and 20 GiB free-space floor; owned-tree cleanup and
  complete capture checks are mandatory. These are refusal bounds, not a proof
  that the full trace fits. Exact CLI/DTO compatibility and capture sizing must
  pass process-free review before registration; no runnable contract is supplied
  by this report.
- Gate: each captured episode must reproduce its recorded `result.json` fields
  (score, ticks, losses, reason) exactly, otherwise stop and report non-
  reproducibility without interpreting the trace.
- Needs root approval for the native allowance and exclusive use of the build;
  not covered by any current claim.
- Questions it answers: path and first-contact ticks, active plan sequence,
  loss ticks, exposure to defenders, and survivor behaviour in index 14.

## 8. Helper and verification

Added (read-only; stdout only; paths via `tools/ach_data_paths.py`; no drive
literals):

- `tools/diagnose_overnight_regressions.py`
- `tools/test_diagnose_overnight_regressions.py`

Usage: `python -B tools/diagnose_overnight_regressions.py <run-name-or-absolute-path> [--lane N] [--json]`.

Commands run and results:

- Real campaign, read-only: `python -B tools/diagnose_overnight_regressions.py
  resilient-20261113T072353960401Z --lane 1` reported 32 pairs, 3 regressions
  (14, 15, 30), 0 integrity problems, exit 0. Afterwards the campaign still has
  7502 files and 317,517,347 bytes with no file newer than the review receipt.
- `python -B -m unittest test_diagnose_overnight_regressions` (from `tools/`) and
  `python -B -m unittest tools.test_diagnose_overnight_regressions` (repo root):
  12 tests, OK, using synthetic temporary fixtures only.
- Mutation checks on a scratch copy (survival constant, path rebasing, regression
  filter, tick conversion, policy delta): each broke at least one test; the
  unmodified copy passes.

## 9. Not done, and limitations

- No native evaluation, Cargo build, training, optimizer, labels, replay capture
  or promotion decision. No run artifact, executor, actor, reward or scenario was
  changed. The task page and `index.md` were not edited.
- The per-case timelines in sections 2 are inferences from nominal catalog
  numbers and the idle-builder counter; sub-100-tick precision should not be
  assumed, and enemy behaviour can differ per policy.
- The synthetic probes use authored features; real inputs include plan context,
  stage and many unmodelled terms and can behave differently.
- Whether Regroup actually steers a Raid unit at its target, and the roles of
  Pincer and Screen for a single squad, are read from source and not observed.
- Source reading used the frozen snapshot, not the later checkout; the
  checkout may differ.
- Lane 1 only (lane 0 had no regressions; it was used as a contrast only).
  Three cases cannot separate random brittleness from a systematic Raid/Defend
  bias in the selected policy.
