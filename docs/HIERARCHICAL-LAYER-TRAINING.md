# Hierarchical Layer Training and Bidirectional Grounding

This document defines the strategy for training the five command layers of the Adaptive Command Hierarchy (ACH) mostly in isolation while keeping the full hierarchy cohesive through periodic MiniBAR grounding points.

It complements the architectural specification in [Hierarchical-Brains-v2.md](../design-docs/Hierarchical-Brains-v2.md), the campaign hygiene rules in [AI-Training-Workflow-v2.md](../design-docs/AI-Training-Workflow-v2.md), and the unattended Platoon runner guide in [UNATTENDED-TRAINING.md](UNATTENDED-TRAINING.md).

---

## 1. Why Train in Isolation With Periodic Grounding

Training all five layers jointly inside full MiniBAR games fails in both speed and credit assignment:
- Full multi-layer episodes are expensive and produce sparse terminal rewards, drowning strategic or operational signal under tactical combat noise.
- Jointly updating two adjacent policies creates a **non-stationary moving-target** problem: Strategy shifts its posture cadence while Operations shifts its defense/raid allocation, causing both policies to chase stale behavior.

Conversely, training every layer in a permanently disconnected sandbox causes **surrogate drift**: upper-layer tabletop simulators assume combat win rates and reinforcement ETAs that real physics and MiniBAR pathing invalidate.

The solution is a **Bidirectional Grounding Loop**: each layer trains rapidly in a focused, fast sandbox against frozen abstractions, while scheduled MiniBAR integration passes **recalibrate the abstractions upward**, **harvest real scenarios downward**, and gate every checkpoint via **matched $2^K$ grounding ablations**.

```text
           ┌──────────────────────────────────────────────────────────┐
           │                MINIBAR GROUNDING POINT                   │
           │  • Run matched 2^K ablation matrix (Baseline vs Learned) │
           │  • Verify causal chain (audit_operations_delivery.py)    │
           │  • Promote only checkpoints with positive solo + joint   │
           └──────────────┬───────────────────────────▲───────────────┘
                          │                           │
         TOP-DOWN HARVEST │                           │ BOTTOM-UP CALIBRATION
   (mid-game actor-legal  │                           │ (empirical delivery ETAs,
    snapshots -> Platoon  │                           │  forecast errors, combat
    & Squad test panels)  │                           │  win/loss & loss rates)
                          ▼                           │
           ┌──────────────────────────────────────────────────────────┐
           │              ISOLATED LAYER SANDBOXES (FAST)             │
           │  Strategy   | Operations | Quartermaster | Platoon | Squad│
           │  Tabletop   | Tabletop   | 1s Economy    | MiniBAR | Micro│
           │  PPO        | PPO        | Tabletop PPO  | ES/PPO  | Arena│
           └──────────────────────────────────────────────────────────┘
```

---

## 2. Current Implementation Status Across the Five Layers

| Layer | Responsibility | Policy Schema & Baseline Anchor | Isolated Trainer / Sandbox | MiniBAR Grounding & Audit Hooks |
| :--- | :--- | :--- | :--- | :--- |
| **Strategy** | 4-posture macro arbitration (`expand_economy`, `reinforce_defense`, `apply_pressure`, `recover_energy`) | [`strategy_policy.rs`](../crates/ach-core/src/strategy_policy.rs) (`ach-strategy-policy-v1`, 25 inputs, `identity_model()`) | [`strategy_ppo.rs`](../crates/ach-train/src/strategy_ppo.rs) (5-min 60-step theater tabletop across 4 regimes) | [`ach_hierarchical_grounding.py`](../tools/ach_hierarchical_grounding.py) supplies the native posture oracle and Strategy × Operations matrix |
| **Operations** | 5-slot operational dispatch (`defer`, `defend_urgent`, `defend_secondary`, `raid_primary`, `recon`) | [`operations_policy.rs`](../crates/ach-core/src/operations_policy.rs) (`ach-operations-policy-v1`, 48 inputs, `identity_model()`) | [`operations_ppo.rs`](../crates/ach-train/src/operations_ppo.rs) (`ach-operations-ppo-v1`, multi-step tabletop PPO across 4 regimes; unit-tested) | Wired in [`learned_operations.rs`](../crates/ach-minibar/src/opening/learned_operations.rs), [`operations.rs`](../crates/ach-minibar/src/opening/operations.rs), and [`operations_feedback_host.rs`](../crates/ach-minibar/src/opening/operations_feedback_host.rs); causal audit via [`tools/audit_operations_delivery.py`](../tools/audit_operations_delivery.py); the campaign runs the $2 \times 2$ grounding matrix |
| **Quartermaster** | Rolling economy & capability investment (`defer`, `mex`, `power`, `llt`) + production supply | [`opening_investment.rs`](../crates/ach-core/src/opening_investment.rs) (`ach-opening-investment-v1`, 51 inputs, `identity_model()`) | [`quartermaster_sandbox.rs`](../crates/ach-train/src/quartermaster_sandbox.rs) & [`ach-quartermaster-sandbox`](../crates/ach-train/src/bin/ach-quartermaster-sandbox.rs) (1s tabletop over `examples/quartermaster-stress`) | Offline MiniBAR converter [`ach-opening-evidence`](../crates/ach-train/src/bin/ach-opening-evidence.rs), learner [`ach-opening-learn`](../crates/ach-train/src/bin/ach-opening-learn.rs), delivery telemetry [`analyze_delivery_forecasts.py`](../tools/analyze_delivery_forecasts.py); needs mid-game streaming expansion |
| **Platoon** | Combined-arms tactical plan selection (`direct`, `screen`, `pincer`, `regroup`) | [`platoon_policy.rs`](../crates/ach-core/src/platoon_policy.rs) (`PolicyDecision`, teacher priors) | MiniBAR tactical panels via `ach-train` & [`ach-macro-train`](../crates/ach-train/src/bin/ach-macro-train.rs) | Mature unattended pipeline via [`tools/resilient_training.py`](../tools/resilient_training.py) and headroom oracle [`ach-platoon-headroom`](../crates/ach-train/src/bin/ach-platoon-headroom.rs) |
| **Squad** | 5-mode formation switching (`charge`, `hold`, `orbit`, `encircle`, `kite`) | [`squad_policy.rs`](../crates/ach-core/src/squad_policy.rs) (`ach-squad-policy-v1`, 29 inputs, `identity_model()`) | Isolated Defend, Raid, Delay, and Hold arena via [`ach-squad-train`](../crates/ach-train/src/bin/ach-squad-train.rs) | Matched MiniBAR trials with a frozen Platoon policy and checks for SquadController dwell and assignment persistence |

---

## 3. The Four Cohesion Rules

To keep isolated training from drifting away from MiniBAR reality, every training cycle must obey four rules.

### Rule 1: Bottom-Up Surrogate Calibration
Upper layers (`Operations`, `Quartermaster`, `Strategy`) do not need to run full unit micro on every gradient step, but their sandbox physics must be **empirically calibrated** from real MiniBAR runs of the layers below them:
1. Run MiniBAR evaluation episodes with the current promoted **Platoon**, **Squad**, and **Quartermaster** policies.
2. Measure realized outcomes:
   - Use [`tools/analyze_delivery_forecasts.py`](../tools/analyze_delivery_forecasts.py) on `ach-delivery-forecast-events-v1` captures to extract true stage timings (`build`, `release`, `assembled`, `combat_ready`, `delivered`), refusal rates, and late-delivery variance.
   - Use [`ach-platoon-headroom`](../crates/ach-train/src/bin/ach-platoon-headroom.rs) and tactical replay summaries to extract win probability, clearing time, and expected casualties stratified by force ratio, mission kind, and terrain class.
3. Update the surrogate transition parameters in `operations_ppo.rs`, `quartermaster_sandbox.rs`, and `strategy_ppo.rs` from those empirical distributions before starting the next isolated upper-layer PPO pass.

### Rule 2: Top-Down Snapshot Harvesting
Isolated lower-layer scenarios (`Platoon` and `Squad`) often overfit to handcrafted starting formations that upper layers never actually produce in live games.
1. During full 9,000-tick MiniBAR grounding runs (driven by Strategy + Operations + Quartermaster), log actor-legal mid-game state snapshots whenever a mission is issued, reinforced, or contested.
2. Project those states into short (30–60 second) tactical training and held-out development cases for **Platoon** and **Squad**, keeping all clips from the same originating engagement in the same train/dev/test partition (see [AI-Training-Workflow-v2.md §3.1](../design-docs/AI-Training-Workflow-v2.md)).
3. Retrain or evaluate Platoon and Squad against both the fixed benchmark suite and these harvested upper-layer distributions.

### Rule 3: Teacher-Anchored Residual Policies & Hard Runtime Invariants
No learned layer replaces deterministic legality, ownership, or safety logic:
- **Residual Initialization (`identity_model`):** `opening_investment.rs`, `operations_policy.rs`, `squad_policy.rs`, and `strategy_policy.rs` all include deterministic baseline features and an `identity_model()` constructor. Every training run starts from exact baseline equivalence and learns only bounded residual improvements over the heuristic prior.
- **Operations identity control:** A selector poll that agrees with the teacher leaves mission creation, reserve priority, and supply eligibility to the scripted executor. The delivery trace records `applies_override` so the audit binds new admissions to the selected objective only when the selector overrides the teacher. Run an identity arm against the same scripted baseline when changing the host.
- **Deterministic Enforcement:** Budget authorization (`StrategicOpeningConfig`), unit/proposal reset handoffs (`DemandBinding` / `OperationsFeedback` / `DeliveryFeedbackHost`), formation dwell/reset locks (`SquadController`), and causal delivery sequencing (`tools/audit_operations_delivery.py`) remain hard-coded runtime invariants. Policies select among **already-legal candidate slots** produced by deterministic generators (`operations_candidates.rs`, `operations_ranking.rs`, `opening_investment.rs`).

### Rule 4: Coordinate-Ascent Freezing & $2^K$ Grounding Ablations
Never train adjacent coupled policies at the same time in a single optimization loop:
1. Freeze all layers except the single layer $L$ under study (and verify its bundle pin).
2. Train layer $L$ in its isolated trainer (`N` updates or generations, fast iteration).
3. Before promoting $L$'s checkpoint into the active bundle, run a matched **grounding ablation** in MiniBAR across fixed seeds and held-out maps. For two adjacent layers $(A, B)$—for example `(Operations, Quartermaster)` or `(Platoon, Squad)`—evaluate all 4 cells on identical seeds:
   - `(Baseline_A, Baseline_B)`
   - `(Learned_A, Baseline_B)`
   - `(Baseline_A, Learned_B)`
   - `(Learned_A, Learned_B)`
4. **Promotion Gate:** Promote `Learned_L` only if:
   - Solo improvement: `(Learned_A, Baseline_B)` beats `(Baseline_A, Baseline_B)` on primary task metrics without exceeding loss/casualty/stall tolerances.
   - Joint compatibility: `(Learned_A, Learned_B)` beats or matches `max(solo_A, solo_B)` with zero contract/causal violations (`audit_operations_delivery.py` returns `"disposition": "verified"`).

---

## 4. Automation vs. Human / Agent Intelligence Boundary

A frequent question is whether hierarchical training can run unattended from a single command or needs intelligent intervention between steps. The answer splits cleanly into an **Inner Loop** (100% deterministically automatable) and an **Outer Loop** (where agent/human reasoning is required).

### The Inner Loop — 100% Automatable
Once a layer's observation schema, action mask, tabletop simulator, and MiniBAR grounding evaluation harness exist, an unattended script can repeat this cycle indefinitely:
1. **Select target layer** in round-robin coordinate-ascent order (e.g., `Quartermaster → Operations → Strategy → Platoon → Squad`), freezing all other active checkpoints.
2. **Train isolated layer** via its bounded trainer (`ach-quartermaster-sandbox`, `ach-operations-ppo`, `ach-strategy-ppo`, `ach-train`).
3. **Run MiniBAR grounding evaluation & $2^K$ ablation** on held-out seeds and verify invariants (`audit_operations_delivery.py`, episode conservation, refusal/churn limits).
4. **Apply deterministic promotion gate:**
   - If the candidate passes solo + joint thresholds and all safety audits $\rightarrow$ atomically promote into the active candidate bundle and log metrics.
   - If not $\rightarrow$ reject/quarantine the candidate checkpoint and preserve the previous incumbent.
5. **Refresh bidirectional artifacts:**
   - Run bottom-up telemetry extraction (`analyze_delivery_forecasts.py` + tactical outcome stratification) to update tabletop ETA/combat tables.
   - Harvest new mid-game snapshots from the grounding matches into tactical training pools.

### The Outer Loop — Where Intelligence Is Required
An automated optimizer can only tune weights within a fixed interface and simulator. **Agent or human intelligence is needed between cycles only when the Inner Loop emits a diagnostic stall:**

1. **Sandbox-to-Grounding Divergence:**
   - *Symptom:* Layer $L$ gains +15% score in its fast tabletop trainer, yet loses or stays flat in the MiniBAR $2 \times 2$ grounding test.
   - *Judgment needed:* Inspect grounding traces to find the unmodeled physics gap (e.g., factory egress blockage, radar staleness, congested pathing, wrong tabletop ETA), update the sandbox equations or calibration tables, and re-run.
2. **Negative Joint Synergy in $2^K$ Ablation:**
   - *Symptom:* `(Learned_A, Baseline_B)` and `(Baseline_A, Learned_B)` both improve over baseline, but `(Learned_A, Learned_B)` regresses.
   - *Judgment needed:* Diagnose interface oscillation or conflicting authority (e.g., Quartermaster reserving metal while Operations repeatedly opens and cancels raids). Fix the contract/handshake (`operations_feedback.rs`, `demand_binding`) before resuming weight updates.
3. **Oracle Headroom Saturation:**
   - *Symptom:* `ach-platoon-headroom` or per-layer counterfactual audits show the current policy already achieves ~95%+ of the theoretical oracle over its existing features/actions, yet MiniBAR play still loses games.
   - *Judgment needed:* Gradient descent cannot invent missing abstractions. A developer or AI agent must add new candidate generators, richer actor-legal inputs (new schema version), or a new discrete action option.
4. **Reward / Surrogate Hacking:**
   - *Symptom:* Policy exploits an unintended loophole (e.g., spamming `recon` or repeatedly deferring to avoid loss penalties).
   - *Judgment needed:* Audit episodes and reshape the reward contract or hard runtime action mask.

---

## 5. Path to a Single-Command Continuous Improvement Loop

From the repository root, run one isolated-training and MiniBAR grounding cycle.

```powershell
python -B tools/ach_hierarchical_campaign.py
```

The command builds from a campaign-local copy of the source, applies the existing MiniBAR weapon-launch capture patch to that copy, and exports `actor.json`, `checkpoint.json`, and `report.json` for each of Strategy, Operations, and Quartermaster. `--bin-dir` selects a prebuilt set of the four executables. `--out` selects a new output directory. Use `--hours` or an ISO 8601 timestamp with `--until` to bound the cycle.

The evaluator runs scripted/active and trained Operations/Quartermaster policies in all four combinations. Each map and seed are held constant across its cells, including the scripted Strategy, Platoon, Squad, and opponent. The campaign records the commander-economy bootstrap and offer caps used in all four cells. `--fixtures` selects a root with `transfer/<case>/scenario.json` and its associated map and catalog for an independent panel.

`grounding/report.json` records per-case results, the delivery audit, the matrix means and interaction. Each promoted layer must gain on its sandbox holdout and in its solo MiniBAR cell. The joint cell must improve with neutral or positive interaction. Every arm must verify native delivery, conserve resources, retain baseline physical objectives, and avoid raising unserved requests or unfinished casualties. A fresh promotion panel needs at least four matched cases. Additional active losses are capped at two and additional casualty metal at 120 per case. Across the panel, each arm's positive additions must average at most half an active loss and 60 metal per case. Gains on one map provide no extra loss budget on another. The active bundle pointer defaults to `models/hierarchical/active.json` under the configured ACH data root. Operations and Quartermaster are eligible for publication. Strategy has its own sandbox assessment.

Use `--analysis-only` for exposed panels and design diagnostics. The campaign records map and seed identities beside the bundle before launching MiniBAR. Reused identities stay ineligible for publication, and diagnostic panels retain the strict per-case casualty gate. Use `--operations-calibration` to freeze a native delivery profile for the Operations trainer and `--quartermaster-assembly-seconds` and `--quartermaster-decision-seconds` to apply measured timings to the Quartermaster sandbox.

`--operations-retention` and `--quartermaster-retention` accept `ach-native-policy-retention-v1` JSON. Include the actor's `feature_schema` and historical `witnesses` with the exact actor-visible `inputs`, legal-action `mask`, and `teacher_action`. Checkpoint selection excludes updates that change any of those greedy choices. Quartermaster scores eligible updates on a separate sandbox selection split before its final holdout. Keep witness layouts out of fresh MiniBAR qualification.

`--operations-warm-start` starts a new calibrated sandbox run from a previously trained actor with the same feature schema. It requires both delivery calibration and retention inputs. The actor must reproduce those historical choices before training, and the campaign records the starting actor hash. The final holdout still compares the selected checkpoint with scripted identity.

The remaining work extends this single cycle into a multi-layer loop. [`resilient_training.py`](../tools/resilient_training.py) supplies the longer-running Platoon workflow.

### Grounding experiments

- `evaluate_strategy_headroom` runs the scripted Strategy, its identity checkpoint, and all four legal fixed-posture preferences. Each case uses the same authored opponent, seed, and frozen MiniBAR inputs. Only verified native gains that preserve the baseline's physical objectives enter the per-regime oracle. Preserve the source-audit and resource evidence for every arm.
- For demand that is still hidden at the first free Strategy poll, use `minimum_tick_fraction` to defer fixed-posture preferences. An optional `maximum_tick_fraction` limits the intervention to a shorter window. Audit the actor-visible decisions before relying on the resulting headroom. Use `scope_strategy_residual` for one measured window or `scope_strategy_residual_windows` for several disjoint windows. Both export a linear actor as a v1 checkpoint that falls back to the scripted choice outside the specified windows during greedy selection. Pin the exported actor alongside the raw PPO checkpoint and qualify the exported actor in MiniBAR.
- For return labels, `strategy_calibration_returns` applies the same per-game casualty limits and unserved-request check as the qualification matrix. The headroom report includes the mean of the best supported gains as `mean_promotion_compatible_gain`. The full qualification panel still checks aggregate casualty limits and the interaction with Operations.
- Run `ach-strategy-ppo OUTPUT CONFIG.json --native-calibration CALIBRATION.json` to initialize PPO from the Strategy identity and use audited, matched native posture returns. The calibration identifies each independent case, map geometry, seed, regime, and first divergent legal observation. Training and development each cover the four regimes. The trainer requires at least +0.08 measured training headroom and selects a positive development update. Enable `preserve_validation_objectives` for qualification candidates so that every development choice requires a verified return. The report records any choices outside that evidence for diagnostic runs. A first-decision return credits the subsequent fixed-posture trajectory. The full repeated policy still requires fresh native qualification.
- `evaluate_strategy` runs the scripted pair, Strategy alone, Operations alone, and both actors together. Only side 0 receives actor overlays. Qualification uses the same native delivery and resource checks as the Operations × Quartermaster matrix and also requires Strategy to improve under both Operations settings. Reserve fresh terrains and seeds through the `before_execution` hook before spending any native call.
- Pass a delivery calibration JSON file as the fourth positional argument to `ach-operations-ppo`. `horizon_steps` sets the affordable-supply scenario length, `forecast_steps` sets the visible ETA, and `outcomes` supplies sampled values such as `{"ready_after": 12}` and `"no_ready_assembly"`. One step is 150 MiniBAR ticks. Keep the realized outcome out of policy inputs and record the source of the forecast and samples. The trainer pins the input file and reports the supply regime separately.
- Set `"route_supply_by_objective": true` in that calibration to model concurrent paid deliveries bound to their objectives. The scripted allocator admits one eligible request per poll when the selector agrees with the teacher. An override scopes new admissions and leaves paid work in flight. The scoped scenario includes a second defense objective.
- Add `admission_schedules` to a scoped Operations calibration to sample funded native offer windows by case. Outside those windows the tabletop host cannot admit new work on that schedule. Two legal actions that lead to the same modeled execution give the critic experience and contribute no actor update. The calibration extractor joins the verified admission, payment, mission, and ready-assembly records while keeping the realized arrival outcome out of policy inputs.
- Add `--observed-effects` when freezing those admission schedules to separate ready assembly from the first scoped combat effect. Assembly sets the delivery observation and closes the pending request. The recorded effect is when the simulation grants effective force and delivery reward. An assembly with no observed effect supplies neither. The effect delay uses the same paid job and the unit in the original assembly receipt.
- Pass `--assembly-seconds N` to `ach-quartermaster-sandbox` to model the time from factory release to assembly and credit deliveries before the request deadline. The report identifies the delay and its reward contract.
- Pass `--decision-seconds 3` to match the 90-tick investment cadence used by the native opening probes. The default five-second sandbox cadence remains available. The actor and paired reference must use the same cadence and reward contract.
- Pass `--offer-calibration native-llt` to compute the turret offer's expected return from the remaining production horizon and require observed pressure near a protected asset. `--trace-observations ACTOR.json` exports the actor's exact held-out inputs, legal options and logits without training. [`diagnose_hierarchy_transfer.py`](../tools/diagnose_hierarchy_transfer.py) compares those records with verified MiniBAR openings.
- Use `--offer-calibration native-economy` to also price extractor and power offers from their output rate, remaining productive seconds, and metal cost. The campaign exposes the same mode as `--quartermaster-offer-calibration native-economy`. Sandbox quotes use their modeled travel and construction times.
- Pass `--power-buffer-seconds N` to offer power when existing commitments would drain stored energy within `N` seconds. Use the frozen opening's standard energy buffer with the campaign's `--quartermaster-power-buffer-seconds` option. The standard MiniBAR default is 15 seconds.
- Pass `--constructor-start-seconds N` (campaign option `--quartermaster-constructor-start-seconds`) to schedule a scripted ARM constructor from the sandbox factory. Once funded, built, and released, the constructor can take investment jobs alongside the commander. Both builders share one resource ledger and reserve distinct extractor sites.
- Pass a pinned pressure-onset profile through `--pressure-onsets` in the Quartermaster trainer or `--quartermaster-pressure-onsets` in the campaign. The profile samples the opening's ordinary hazard timing from observed native pressure. Authored stress events keep their original timing, and the profile changes the replay and checkpoint reward contract.
- The native leverage report counts Quartermaster decisions from the investment masks for each arm. It records legal offers by class and cases where two investment classes were legal at the same time. A replay can exercise defer versus one class while providing no opportunity to compare two investments.
- `--quartermaster-warm-start ACTOR.json` requires `--quartermaster-retention WITNESSES.json`. The campaign pins the initial actor and its preserved choices. Publication requires a changed actor selected after a training update, along with a validated fresh native matrix and a positive sandbox holdout.
- Openings used to measure a fixed policy alternative go through [`run_hierarchy_leverage.py`](../tools/run_hierarchy_leverage.py). The diagnostic reserves the map and seed evidence before the first native episode. Use `ach_hierarchical_campaign.py --layers operations` or `--layers quartermaster` to hold the other actor fixed in the matched matrix.
- In an opening with `observed_capability_delivery` enabled, `reuse_surplus_reserve` opts into a research handoff for a paid unit that has physically released, has never joined its original defense, and whose original request is canceled with a freshly confirmed zero shortfall. The ordinary reserve allocator can assign it after the handoff. The original purchase retains its payment and release evidence.
- With reserve reuse and an Operations actor enabled, `poll_operations_on_surplus` gives that actor a decision on the release tick before the reserve allocator runs. A release coincident with a regular poll uses that poll. Off-cycle releases leave the regular 30-tick cadence intact.
- Set `"preserve_validation_objectives": true` in an `ach-strategy-ppo` training config to require an aggregate validation gain while retaining scripted defense and raid outcomes on the validation panel. A run that finds no qualifying update returns the initial actor. The independent assessment reports its own retention result.
- Set `objective_regression_penalty` in the Strategy training config to price worse defense damage and lower raid value against a same-seed teacher rollout. This affects optimization credit only. Validation and assessment use the original reward.
- Run [`harvest_opening_tactics.py`](../tools/harvest_opening_tactics.py) on registered opening replays to project actor-observed engagements into short Platoon episodes. Its `--captures` directory contains a `receipt.json` with per-match split, scenario and replay hashes, and map and catalog pins. Each case uses assigned own combat units and current, identified, precise line-of-sight contacts. With `--both-source-sides`, the exporter remaps each selected actor to tactical side 0. For a named Raid target, the exporter checks the retained roster's sensor reach and MiniBAR checks actual disclosure at startup. The opposing bot uses Hold when the named target is mobile. Motion, weapon cooldowns, commands, and visibility history restart in the projected episode. Keep all projections from a match in one split.
- Run `ach-squad-train train NEW_OUTPUT UPDATES INTERVAL PROJECTION_BANK.json` for the mixed Squad arena. A bank uses `ach-squad-projection-bank-v1` and pins each projected scenario, map, catalog and source replay. The trainer refuses to split a match, map-and-seed pair or replay across train, development and assessment. Authored paired Hold and Delay missions complement the Defend and Raid arena cases. PPO starts from Squad identity and learns from the change in reward against an identity run on the same case and seed. Development selects the actor and a separate matched assessment measures it against identity. The replay projections initialize a new tactical episode, so a passing assessment still needs the matched `ach-squad-train ground` command with a frozen Platoon V4 actor.
- Run `ach-squad-train headroom REPORT.json INTERVAL PROJECTION_BANK.json` to compare all five fixed modes against identity on the same training and development cases used by PPO. The best fixed mode in hindsight measures available improvement per case. Keep assessment cases out of this diagnostic.
- Run `ach-squad-train preflight PROJECTION_BANK.json INTERVAL` before fitting a new assessment bank. It runs the identity actor on each held-out case, reports case validity without scores, and catches issues such as a named Raid target lost during MiniBAR reinitialization. The trainer saves the development-selected policy before opening assessment.
- The isolated arena preserves each referee-confirmed objective. It also records the controller's completion report, which can disagree with the referee when a squad reaches its Hold position and subsequently loses it. Matched MiniBAR grounding compares both kinds of outcome.
- Add `--counterfactual-teacher` to warm-start PPO from legal fixed-mode demonstrations. Training trials supply demonstrations only when they improve on the matched identity reward and preserve each trial's mission outcome. PPO still selects the deployed actor on development, starting with identity as the incumbent.
- Add `--mission-priors` to fit only the mission-specific formation preferences. Each mission must independently beat identity and keep its development objectives before its learned coefficients enter the actor. The assembled actor is checked again on the full development split.
- Use `assess-projections` to check a frozen Squad actor on a separate projection bank, and `ground-hold-delay` to exercise Hold and Delay under a frozen Platoon actor. Record these results separately from the locked Raid and Defend grounding panel.
- Use `ach-squad-train train-delegated NEW_OUTPUT UPDATES INTERVAL PROJECTION_BANK.json PLATOON_V4.json` to fit the Squad actor in short native engagements with a frozen Platoon policy. The parent keeps its normal formation authority and can hand decisions to different squads on different ticks. PPO updates use only sampled Squad choices with more than one legal action. Development and assessment compare to Squad identity under the same parent and record the number of free choices for each case.
- In ordinary coordinated execution, a defensive front may use the Squad actor when the parent commits it to a current, identified local threat. The grant is revoked between parent polls when the actor loses that contact or it leaves the authorized region. The Squad supplies bearing and depth only for the same contact that coordinated positioning selected. The firing envelope, stronger-enemy screening, settled front-limited positions, and existing slot and movement guards still govern placement.
- Run `ach-squad-train headroom REPORT --full-duration INTERVAL PLATOON_V4.json` to compare Squad identity with all five fixed modes on native training and development cases. The report includes free choices, physical movement, and the best reward gain that retains both the physical objectives and controller completions. `train-delegated --full-duration --mission-priors` constrains PPO to one set of logit adjustments per mission and keeps the identity prior for each mission that yields no eligible improvement.
- For a fully authored corpus, pass an `ach-squad-native-bank-v1` manifest as the final argument to `headroom --full-duration` and the bank argument to `train-delegated --full-duration`. Each case pins its scenario, local map and catalog, mission, match ID, split, and pair of seeds. Matches, terrain geometry, and seeds stay in one split. The trainer preserves the authored durations and uses the same train and development trials as the oracle. The native oracle retains identity's physical outcomes and controller completions and admits only equal or lower casualties.
- On a full-duration authored bank, `--counterfactual-teacher` uses those same outcome and casualty checks when choosing demonstrations. It also teaches legal identity decisions on cases with no eligible improvement.
- `--balanced-parents` trains on both the frozen V4 and scripted Platoon arms of each authored case. Run the same bank's native headroom check with the V4 checkpoint and with `--scripted` before fitting. Development chooses the update with the strongest gain under both parents and requires each parent to retain objectives and controller completions without increasing total casualties.
- `--role-aware` uses the same two-parent fit and adds the squad's assigned Platoon role to the `ach-squad-policy-v2` inputs. The role weights start at zero, so both identity actors make the same decisions. The fit records separate frozen and scripted assessments, and fresh qualification requires both to improve while retaining objectives, controller completions, and the casualty budget.
- `--role-aware-casualty-penalty` adds a training cost of 0.15 for each casualty above the matched identity run. Development, assessment, and fresh qualification still use their original scores and casualty limits.
- `train-delegated --full-duration --mission-residuals` fits the full Squad inputs, selects eligible updates independently by mission, and checks the assembled greedy actor against identity on the development panel. A mission without an eligible update uses its identity policy.
- `train-delegated --full-duration --role-aware-outcome-retention` fits the role-aware Squad actor under both Scripted and Frozen V4 Platoon on an authored native bank. Rollouts that add casualties or lose an identity objective or completion receive a negative training reward. Other rollouts keep the paired score difference. Checkpoint selection and assessment use the original score and outcome gates under both parents. Each update reports how many choices from violating rollouts had positive PPO advantage before and after batch normalization.
- An opening-only Squad checkpoint uses `ach-squad-policy-v3` with the same role-aware inputs. It can choose a formation once, at the first delegated decision offered to this schema with multiple legal modes. Forced choices and later decisions use Tactical identity through the same formation executor. The limit spans the side's squads and platoons. Fits from single-choice replays must clear the same paired development and assessment gates before fresh qualification.
- A deferred Squad checkpoint uses `ach-squad-policy-v4`. It may choose once at the opening or keep Tactical and choose at the next free poll after its opening tick when a formation is active. A non-Tactical opening choice closes the later window. The later inputs include the current actor-visible local combat summary, its change since the opening observation, and elapsed ticks. The side-wide limit spans squads and platoons. A team with a deferred checkpoint may also run scripted platoons, and every learned Squad checkpoint on that team must use the deferred schema. Deferred checkpoints use the same two-parent composed-fit and native qualification gates as opening-only checkpoints.
- Author a held-out package with [`prepare_squad_grounding_panel.py`](../tools/prepare_squad_grounding_panel.py) and use [`ach_squad_grounding.py`](../tools/ach_squad_grounding.py) to charge it before `ground-panel` runs. Each native case crosses the scripted and frozen learned Platoon parents with Squad identity and the learned Squad actor. A passing first Squad policy is pinned in `models/hierarchical/squad-active.json` with its actor, frozen parent, fit, and native evidence hashes.
- Add `--full-duration` to include the original authored training and development engagements alongside the short projections. The original positions and horizons stay intact. Selection retains referee objectives and controller completions on the full-duration development cases before the matched transfer check.
- The matched opening gate compares successful protected objectives by owner, definition, and position. For destroyed structures it uses the completed enemy construction receipt and requested site. Unresolved target identities prevent publication. Native identifiers remain in each arm's original mission and delivery evidence.

### Ten-minute native grounding

An opening with `schema_version: 2` runs exactly 18,000 MiniBAR ticks at 30 Hz. Its first two production windows end at ticks 6000 and 12000. The defend or raid response runs through tick 16499, followed by delivery settlement and final scoring. Existing schema 1 openings keep their 9,000-tick maximum and original delivery wire.

Set `multiwave.strategy_demand_only` to let a side's Strategy actor adjust the two Operations demand multipliers. The side needs feasible supply and a Strategy controller. Each production or response window can accept one legal override. The override expires at the window boundary and revokes when Strategy loses valid accounting or an emergency takes precedence. Scripted posture, priorities, budget caps, and existing authority still govern the match. An exact-tick diagnostic probe goes in `multiwave.probes[side]` with a `layer`, `tick`, and action index. Use an identity checkpoint for every untargeted layer and retain the original legal mask and native execution evidence.

Put paid second-wave work such as a factory constructor in `multiwave.continuations[side]`. These jobs use a `not_before_tick` in `6000..11999` and an explicit empty `after` list. The host releases them into ordinary production or construction under the original budget, producer, and admission checks. They stay outside the mandatory bootstrap so late work can start without postponing the first military wave. Automatic continued production leaves room for the explicitly scheduled jobs within the same lifetime authorization and queue limit.

Use `multiwave.wave2_investment_limits[side]` to raise the cumulative extractor, defense, or power top-up limits at tick 6000. Existing buildings and commitments count against the new totals. The option keeps Wave 1's limits in effect through tick 5999 and uses the same lifetime authorization and construction checks throughout the game.

Use [`ach_multiwave_census.py`](../tools/ach_multiwave_census.py) with the capture-enabled `ach-opening` executable. `collect` registers exposed identity games from a pinned scenario manifest. A valid case needs a verified full-run delivery audit, conserved resources, resolved physical objectives, and a live factory past tick 12000. It must have a paid military delivery consumed before tick 7500 and a distinct one consumed later and before tick 16500. The second job must have been admitted at or after tick 6000, or consumed after tick 8000 and at least 2000 ticks after the first delivery. Paid jobs admitted and consumed within each original window remain visible in the report.

Across Wave 2 and the response window, a valid case needs at least ten multi-objective Operations polls and ten free Strategy polls. Record Quartermaster's actual co-legal density. Sparse Quartermaster choices limit its probe coverage while Operations and Strategy can still be measured. The `plan` and `probe` commands freeze and execute counterfactual choices on verified sibling groups. Compare the measured per-case ceiling with the gain that survives across sibling seeds before selecting a layer for training. Keep fresh qualification scenarios outside this diagnostic manifest.

### Current Building Blocks vs. Missing Pieces
- **Already Built:**
  - Unattended guardian, atomic checkpoint promotion, lineage audits, and disk/time budgets ([`tools/resilient_training.py`](../tools/resilient_training.py), [`tools/audit_training_lineage.py`](../tools/audit_training_lineage.py)).
  - Isolated trainers/schemas for `Strategy` (`strategy_ppo.rs`), `Operations` (`operations_ppo.rs`), and `Quartermaster` (`ach-quartermaster-sandbox`, `ach-opening-learn`), plus mature `Platoon` training (`ach-train`, `ach-macro-train`).
  - Causal delivery audit ([`tools/audit_operations_delivery.py`](../tools/audit_operations_delivery.py)) and delivery forecast telemetry ([`tools/analyze_delivery_forecasts.py`](../tools/analyze_delivery_forecasts.py)).
- **Next Integration Milestones (Phased Roadmap):**
  1. **Phase 1 — Operations Live Grounding.** Use MiniBAR delivery evidence to calibrate the Operations tabletop and qualify the first passing Operations/Quartermaster pair.
  2. **Phase 2 — Squad Isolated Arena & Trainer:** Pair [`squad_policy.rs`](../crates/ach-core/src/squad_policy.rs) with a lightweight micro arena in `ach-train` comparing heuristic vs. learned 5-mode switching across paired `Defend`/`Raid`/`Delay`/`Hold` scenarios.
  3. **Phase 3 — Mid-Game Quartermaster Sandbox:** Extend [`quartermaster_sandbox.rs`](../crates/ach-train/src/quartermaster_sandbox.rs) beyond the 5-minute opening to continuous streaming composition and build-power allocation calibrated directly by `analyze_delivery_forecasts.py`.
  4. **Phase 4 — Strategy Live Grounding:** Connect calibrated Quartermaster + Operations outcome tables into `strategy_ppo.rs` and verify `(Strategy, Operations)` $2 \times 2$ grounding in MiniBAR.
  5. **Phase 5 — Repeated grounded cycles.** Add the remaining layers, surrogate recalibration, and fresh assessment panels to the single-cycle runner.

---

## 6. Related Documents & Tools

- Architecture specification: [design-docs/Hierarchical-Brains-v2.md](../design-docs/Hierarchical-Brains-v2.md)
- Experimental hygiene & promotion standards: [design-docs/AI-Training-Workflow-v2.md](../design-docs/AI-Training-Workflow-v2.md)
- Unattended Platoon runner: [docs/UNATTENDED-TRAINING.md](UNATTENDED-TRAINING.md)
- Opening learning & evidence pipeline: [docs/OPENING-LEARNING.md](OPENING-LEARNING.md)
- Repo-level agent runbook skill: [.agents/skills/hierarchical-layer-training/SKILL.md](../.agents/skills/hierarchical-layer-training/SKILL.md)
