---
name: hierarchical-layer-training
description: Guide for training, calibrating, auditing, and MiniBAR-grounding individual ACH hierarchy layers (Strategy, Operations, Quartermaster, Platoon, Squad) using the Bidirectional Grounding Loop. Use whenever asked to train a non-platoon layer, run isolated sandbox PPO, calibrate tabletop surrogates, run a 2x2 grounding ablation, or diagnose why an isolated gain failed to transfer to MiniBAR.
---

# Hierarchical Layer Training & Bidirectional Grounding

Follow this workflow whenever working on isolated layer training, cross-layer surrogate calibration, causal delivery audits, or MiniBAR grounding gates for the Adaptive Command Hierarchy.

Read [docs/HIERARCHICAL-LAYER-TRAINING.md](../../../docs/HIERARCHICAL-LAYER-TRAINING.md) for the full architectural rationale and 4-phase roadmap.

## 1. Windows Workspace & Build Rules

Keep generated ACH data under `E:\ach` on this machine.

- Use the configured Cargo target at `E:\ach\cache\cargo\ach\target`. Check the effective target and build directories with `cargo metadata --no-deps --format-version 1 --offline` if a command or environment variable overrides the configuration.
- If sandbox permissions block writes to `E:\ach`, request approval to run the command with that destination. Keep any isolated `--target-dir` under `E:\ach\cache\cargo\ach`.
- Keep `--locked --offline` on the local verification commands below. Use `E:\ach\runs` for persistent training output.

## 2. Layer Inventory & Current Entry Points

| Layer | Core Policy Module | Trainer / Simulator Module | Primary Verification Command |
| :--- | :--- | :--- | :--- |
| **Operations** | `crates/ach-core/src/operations_policy.rs` (`ach-operations-policy-v1`) | `crates/ach-train/src/operations_ppo.rs` (`ach-operations-ppo-v1`) | `cargo test --locked --offline -p ach-train --test operations_ppo` |
| **Strategy** | `crates/ach-core/src/strategy_policy.rs` (`ach-strategy-policy-v1`) | `crates/ach-train/src/strategy_ppo.rs` | `cargo test --locked --offline -p ach-train --test strategy_ppo` |
| **Quartermaster** | `crates/ach-core/src/opening_investment.rs` (`ach-opening-investment-v1`) | `crates/ach-train/src/quartermaster_sandbox.rs`, `bin/ach-quartermaster-sandbox.rs`, `bin/ach-opening-learn.rs` | `cargo test --locked --offline -p ach-train --test quartermaster_sandbox` |
| **Platoon** | `crates/ach-core/src/platoon_policy.rs` | `crates/ach-train/src/main.rs`, `bin/ach-macro-train.rs`, `tools/resilient_training.py` | `cargo test --locked --offline -p ach-train --test training_smoke` |
| **Squad** | `crates/ach-core/src/squad_policy.rs` (`ach-squad-policy-v1`) | *Pending isolated micro trainer* (`crates/ach-core/src/brains/squad.rs`) | `cargo test --locked --offline -p ach-core --test squad_policy` |

## 3. Standard Bidirectional Grounding Workflow

When improving a layer or integrating two adjacent layers, execute steps in this order:

### Step A — Freeze Adjacent Layers & Anchor to Baseline
1. Confirm every non-target layer checkpoint in the experiment bundle is pinned by hash/path.
2. Initialize new or modified policy heads using `identity_model()` from the layer's `ach-core` module (`operations_policy::identity_model`, `strategy_policy::identity_model`, `opening_investment::identity_model`, `squad_policy::identity_model`)—never random weights when a deterministic baseline prior exists.
3. Verify zero-delta parity: confirm that running the `identity_model()` reproduces scripted baseline outputs before starting optimization.

### Step B — Train in the Isolated Sandbox
1. Verify deterministic invariants and clean critic/actor updates in the layer's unit tests (`cargo test ...`).
2. Note on dense `tanh` value critics: never initialize hidden or output critic weights to all zeros (`tanh(0) == 0` blocks hidden-layer gradient flow); use Xavier initialization (`new_critic` or equivalent).
3. Run the isolated training pass over balanced regimes on seeded train splits and evaluate on disjoint held-out validation seeds.

### Step C — Verify Causal & Observation-Legality Contracts
Before evaluating win rate or reward deltas in MiniBAR:
1. Verify actor observation legality (no oracle enemy state, future knowledge, or cross-side leakage in inputs).
2. For `Operations ↔ Quartermaster` delivery loops, run the causal audit on fixture/captured traces:
   ```powershell
   python -B -m unittest tools.test_audit_operations_delivery
   python -B tools/audit_operations_delivery.py <case.json> <receipt.json> --trace <trace.json>
   ```
   Confirm `"disposition": "verified"` (no stale report citations, no unbound unit join controller/epoch mismatches, monotonic report sequences).
3. For `Quartermaster` offline episodes, verify receipts via `ach-opening-evidence` before passing data to `ach-opening-learn`.

### Step D — Run Matched $2 \times 2$ MiniBAR Grounding Ablation
Before promoting a sandbox-trained checkpoint into the shared bundle, evaluate all four combinations on identical held-out seeds and maps against the paired adjacent layer $(A, B)$:
1. `(Baseline_A, Baseline_B)`
2. `(Learned_A, Baseline_B)`
3. `(Baseline_A, Learned_B)`
4. `(Learned_A, Learned_B)`

**Promotion Rule:** Promote `Learned_A` only if `(Learned_A, Baseline_B) > (Baseline_A, Baseline_B)` AND `(Learned_A, Learned_B)` maintains positive or neutral synergy without elevated casualties, resource conservation violations, or delivery refusals.

### Step E — Recalibrate Bottom-Up & Harvest Top-Down
After each grounding run:
1. **Bottom-Up Calibration:** Run delivery telemetry over realized MiniBAR captures:
   ```powershell
   python -B tools/analyze_delivery_forecasts.py <events.jsonl>
   ```
   Use realized stage ETAs, cancellation rates, and combat win/casualty tables (`ach-platoon-headroom`) to update upper-layer sandbox assumptions before the next isolated training pass.
2. **Top-Down Harvesting:** Export mid-game actor-legal state snapshots from grounding episodes into lower-layer training/dev panels, keeping all clips from one match in the same data split.

## 4. Escalation & Diagnosis (When an Automated Pass Stalls)

Stop blind hyperparameter tuning and switch to root-cause diagnosis if any of these appear:
- **Sandbox Gain, MiniBAR Loss:** Compare sandbox tabletop assumptions against `analyze_delivery_forecasts.py` telemetry and MiniBAR logs—fix the missing mechanic (e.g., factory egress, deadlines shorter than travel ETA, pathing congestion) in the sandbox.
- **Negative $2 \times 2$ Synergy:** Two layers help individually but conflict together. Inspect handoffs in `operations_feedback_host.rs` and `audit_operations_delivery.py` to fix authorization oscillation or duplicate demand reservations.
- **Near-Zero Oracle Headroom:** Check `ach-platoon-headroom` (or per-layer counterfactual ceilings). If baseline/learned already capture almost all headroom, add richer actor-legal features or new discrete candidates rather than running more PPO epochs.
