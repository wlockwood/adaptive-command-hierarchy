# ACH-1180 Matched conservative-update mini-training

Status: DONE. Root reviewed delivery on November 1, 2026; historical notes follow.

Fresh comparison found no demonstrated gain: starting actor 46/64, selected v9 45/64, batch v24 and late pipeline v142 each 42/64. Keep the starting actor as the initializer for BOTH arms. No production promotion. Read-only selection data are now exposed; neither reuse them as held-out data nor tune on their individual failures.

Own NEW `runs/ach-1180/`, this page and report; no source/Cargo/old run mutations. Use the qualified frozen trainer SHA256 `a65b96134476788e7f83ed0877a19301c1c7d927ffe8e2fc5a6c0e07a62d3cc5` and starting actor `6de782bfa73575d50a8310fa019e018194b8cd3adf233116aeb136d8887750b2`. New prospective contract must precede every native call or update.

## Experiment to freeze before observations

Compare the campaign's actual PPO learning rate with exactly one quarter of that rate. All other actor/critic/Adam initialization, RNG state, sampler temperature 1, reward, optimizer epochs/clipping/discount/GAE, case mix and seeds are matched. Verify identical initial actor/critic/optimizer/RNG state after excluding the declared learning-rate configuration difference. Use actor warm start plus fresh critic/Adam in both arms, not one warm start versus one resumed learner. Record actual numerical rates from the frozen configuration; don't invent defaults.

Generate 32 fresh training cases (seed 2026110103), 16 monitoring/selection cases (seed 2026110104), and 16 final untouched evaluation cases (seed 2026110105), with the same frozen generator/catalog and mission/faction/size/resource distribution. Freeze case/seed/input hashes and all membership before running. Four cohorts of eight training episodes per arm: membership and sample seeds matched, no first-completed subset. Each arm always rolls out its CURRENT exact parent before updating; never reuse an experience from the other arm after their policies diverge.

For monitoring, evaluate the starting actor once and each of the eight post-update actors on the 16 selection cases (144 evaluations). Freeze each arm's selection winner among its initializer and four updates before unlocking final evaluation. Run the baseline and both selected actors once each on the 16 untouched evaluation cases (48 evaluations). This is a small diagnostic, not a promotion test or a reliable long-run hyperparameter conclusion.

Limits: 256 physical episodes total (64 sampled rollouts +144 selection evaluations +48 final evaluations), eight optimizer updates, no captures, at most 16 concurrent owned native children, one-hour wall deadline, 3 GiB output, 10 GiB minimum free disk. Initialization and tool-only operations are separately counted, with no implied extra episode authority. Failed attempts stay charged, no substitutes/refunds; mark any incomplete cohort/arm unsuitable rather than updating a subset. No automatic retries. Verify/create output parents and run the FIRST declared baseline evaluation serially before parallel dispatch, preserving it as part of the 144 monitoring evaluations.

Report actual returned PPO diagnostics, complete update/optimizer lineage and paired selection/final metrics including losses, time and uncertainty where recorded. Retain the incumbent independently. A lower observed learning rate does not by itself prove stable learning; eight updates cannot qualify a day-scale campaign. Additional experiments require a new separately frozen contract, not leftover budget reuse.


## Prospective amendment before freezing/native

Root explicitly authorized exactly three additional exposed ACH-1170 case-0010 controls: starting actor and each arm's final selection winner. These are excluded from selection and untouched final metrics. Physical episode maximum is therefore 259 (64 rollouts + 144 monitoring + 48 heldout + 3 exposed controls). Eight optimizer-update and two episode-free initialize calls are counted separately, maximum 269 total native CLI calls. Actual campaign actor learning rate is 0.0003, quarter arm 0.000075; critic learning rate stays 0.001. All other effective optimizer/sampler settings remain matched. Baseline and four updates compete by mean selection score, ties prefer earlier update version. No promotion.

Owned reservation: NEW `runs/ach-1180/` only, this task/report and status row; at most 16 concurrent frozen native children, no Cargo/source/old-run mutation. Original ACH-1174 is finalized for review; its validation data remain exposed and excluded from this probe. Root's chosen ACH-1180 supersedes the earlier unselected ACH-1174 minimal-probe proposal.


## Frozen contract and initialization

Manifest `runs/ach-1180/manifest.json`, SHA256 `cdb983c8ab16ca295bdd64a40f87827b70c245febe8a30870fd016f3be91669d`, 429 immutable input hashes. An offline schema check before any native call corrected a coordinator assertion expecting an unavailable rollout result field; original prospective v1 files are preserved under `superseded-before-native/` and the 0-call amendment is recorded in the ledger. All actual calls consume the final frozen contract.

Serial first baseline evaluation passed and remains physical episode 1. Both episode-free initialize calls exited 0. `initialization-identity.json` proves byte-equivalent structured actor, critic, actor Adam, critic Adam and RNG values, fresh optimizer steps 0, initial actor file SHA256 `6de782bfa73575d50a8310fa019e018194b8cd3adf233116aeb136d8887750b2`; only actor learning rate differs in effective config (0.0003 versus 0.000075), with critic LR 0.001 and sampler temperature 1. Snapshot hashes: actual `2ca5806936e532dfd3b86446802f33b153d623ddfd0d5860839db27a8c167f7d`, quarter `4b7a5e69eb640402f1396b8b05f8c9706f7ccb0c33e8f059fafe7bf42c9187cb`. Root received manifest, serial publication gate and identity receipt before training.


Live outcome report: [ACH-1180 probe report](ACH-1180-conservative-update-probe-report.md).


## Delivered for review

All 269 planned CLI calls exited 0: 259 physical episodes, eight optimizer updates and two episode-free initialize operations. No retries, substitutions, refunds or incomplete cohorts. Independent audit verified all 429 immutable inputs, consumed/derived experience/actor/checkpoint bindings, all owned terminal receipts, first-cohort exact matched decisions/rewards/seeds and source campaign 93 frozen hashes. Ledger maximum concurrency was 16; runtime about 936 seconds, output about 105 MB, no limits breached. Both selected winner hashes were frozen before the first heldout call.

Selection chose actual-rate v1 (actor `064fdd18d14888c74266ee1ae8478e2607ac7fbe66540239f9533e18ec2e8999`) and quarter-rate v0 (unchanged incumbent `6de782...`). Heldout 16 cases: baseline mean 703.6283 / 11 successes; actual-rate winner 703.7812 / 11; quarter selector retained baseline exactly. Actual-minus-baseline score +0.15295, 95% paired bootstrap [-0.00106, +0.41574], zero success discordances. All three separate exposed old regression controls succeeded. Quarter-rate equality is initializer retention, not a trained improvement. No long-run stability or tactical benefit established, no promotion.

All eight updates returned actual PPO diagnostics; approximate KL and clip fraction were smaller in the quarter-rate arm, while gradient norms and policy entropy remained unavailable. [Final report](ACH-1180-conservative-update-probe-report.md) includes monitoring trajectory, paired untouched outcomes/uncertainty, losses, controls and actual diagnostic table. `runs/ach-1180/analysis.json` and `outcomes.csv` retain complete optimizer lineage and timing. Root owns any next experiment; no new native work is underway from this coordinator.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
