# Adaptive Command Hierarchy

Adaptive Command Hierarchy (ACH) is a deterministic Beyond All Reason bot POC. It currently runs inside MiniBAR, with a simulator-independent Rust core that can later be hosted by a full BAR adapter. The initial controllers use rules; no neural policies have been trained.

From this repository in PowerShell:

```powershell
pwsh -NoProfile -File tools/bootstrap-minibar.ps1
cargo run -p ach-runner --locked -- --scenario examples/hold.json --out runs/first-hold
cargo run -p ach-runner --locked -- --scenario examples/reinforcement.json --out runs/first-reinforcement
```

Setup requires Git, Rust/Cargo supporting edition 2024, and MiniBAR at `../minibar`, revision `8994234ef8ec954c729a3d4fb72664337949964b`. The bootstrap command checks an existing checkout without resetting it. If MiniBAR is absent, explicitly add `-CloneIfMissing` to create the pinned sibling checkout. No MiniBAR patch is required. Cargo uses this repository's lockfile; the first dependency fetch requires network access unless the crates are already cached.

The runner prints mission outcomes and writes an evidence directory. Choose a new output path for each run; existing paths are refused. `--seed`, `--max-ticks`, and `--doctrine preserve|raid|sacrifice` override the scenario; doctrine applies to side 0. Run `cargo run -p ach-runner -- --help` for the command syntax.

## What runs

Strategy grants standing resource budgets and operational intent. Operations assigns and revises platoon missions and requests capabilities. Quartermaster offers and queues a small production job, tracks construction and delivery, and hands off the completed unit. Platoons coordinate persistent squads; squad controllers choose movement modes; unit execution submits sparse commands under one command owner per unit.

Orders and reports carry revisions. A damaged platoon can object to a hold order; preservation doctrine withdraws it, while explicit sacrifice doctrine authorizes a delay. Stale messages and commands cannot regain authority after reassignment. Operations and Quartermaster coordinate as peers under a shared budget ledger.

The formation library implements CHARGE, HOLD, ORBIT, ENCIRCLE and KITE with stable slots, mode dwell and persistent state. The initial heuristic uses only a subset where its simple mission/range rules apply; tests exercise all five executors. Bounded formations issue movement orders and use MiniBAR's automatic fire. Explicit focus-fire and learned geometry are future work. Formation labels, observed execution quality, and engine acceptance are separate evidence.

## Scenarios and evidence

All included maps and unit statistics are **illustrative synthetic fixtures**, not real BAR unit data or validated tactical advice.

| Scenario | Exercises |
| --- | --- |
| `hold`, `withdraw`, `delay` | Matched forces under different intent; the delay case starts damaged and requires explicit sacrifice authority |
| `raid`, `defend` | Different mission priorities and bounded engagement |
| `reinforcement` | Real MiniBAR factory production, travel to rally and acknowledged squad ownership |
| `missing-capability` | A request that cannot be fulfilled and a truthful blocker |
| `crossing`, `overtaking` | Moving approaches that start outside weapon range |
| `radar-contact`, `neither-aware`, `one-aware` | Unknown radar contacts and different initial awareness |
| `developed-base` | A synthetic later-stage force/base start rather than an opening duel |

`manifest.json` identifies the effective configuration, build-time source fingerprints, executable identity, current worktree revisions, executor versions, timings and known limitations. Build identity and later worktree identity are separate. `decisions.jsonl` contains side-tagged actor contracts, acknowledgments, feedback, reports, ownership epochs, mission closure reasons and commands. `actions.jsonl` contains actual engine orders. `referee.json` holds authoritative outcomes and state hashes; it is never an actor input. `summary.json` records task success separately from termination, truncation and actor/referee disagreement.

The core only receives filtered facts. Unknown contact identity/HP remain unknown, and hidden-target failure codes are collapsed before feedback. The adapter's own-unit production supplement never exposes the enemy entity store to the core. Actor-view and referee data must stay separate when adding training.

HOLD/DEFEND/DELAY require continuous observed control until the stated tick; WITHDRAW requires rally arrival by the deadline. RAID requests at least one enemy combat loss in its region. The referee can confirm that loss, while the actor reports uncertainty because disappearance from sensors does not prove destruction. The final legal observation is recorded at the episode horizon; follow-up actions needed beyond that horizon remain explicitly deferred. Reinforcement arrival and on-time delivery have separate summary fields.

Restricted movement circles are qualified for the included flat map and synthetic movers. A 32-unit destination guard accommodates their turning and waypoint behavior. External maps or catalogs require authority covering the whole map until constrained routing and other movement profiles are qualified. Scenario sensor values configure the synthetic ranger and foe definitions respectively; imported catalogs use their own sensor data.

`ach_minibar::replay_actions` can replay an episode's engine orders from the initial configuration without running a controller. Tests compare the resulting world hashes with the original run. Arbitrary mid-game snapshots are not implemented.

## Code and checks

| Crate | Responsibility |
| --- | --- |
| [ach-core](crates/ach-core/src/lib.rs) | Contracts, observations, ownership/budget services, formations, controllers and runtime |
| [ach-minibar](crates/ach-minibar/src/lib.rs) | Stateful MiniBAR Strategy adapter, native-tick episodes, legal feedback and separate evaluation |
| [ach-runner](crates/ach-runner/src/main.rs) | Scenario CLI and evidence artifacts |

```powershell
cargo test --workspace --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
pwsh -NoProfile -File tools/validate-ach.ps1 -Profile Smoke -OutputRoot runs/my-smoke
```

The smoke script builds release mode, runs the 13 scenarios with seeds 7 and 19, checks evidence/controller coverage and engine rejection counts, and records a verification receipt with the executable's SHA-256. Source/configuration fingerprints in the portable runner are explicitly labeled FNV-1a-64, not cryptographic hashes. Timing counters separate formation selection, deterministic geometry, observation conversion, overall controller work and world stepping.

## Scope and coordination

This is a ground-combat and small-production POC for two sides. It does not provide competitive full-game strategy, a general economy/tech planner, trained policies, team coordination, special-ability control, or full BAR loading. MiniBAR remains an approximate simulator; BAR/Recoil fidelity and formation rankings have not been validated. Success in a fixture is not evidence of bot strength.

The first mission receiver binds Operations controller 2 to platoon controller 10. It supports the primary movement circle and no-pursuit constraint; unsupported preservation, nested-region and budget constraints are rejected explicitly. Production budgets are enforced separately by the ledger. General reflex leases and per-unit learned decisions remain future work.

- [Implementation results and remaining limits](design-docs/ACH-First-Milestone-Results.md)
- [MiniBAR bridge qualification](design-docs/MiniBAR-Bridge-Qualification.md)
- [Approved first milestone](design-docs/ACH-First-Milestone.md) and [implementation plan](design-docs/ACH-First-Milestone-Plan.md)
- [Hierarchy design](design-docs/Hierarchical-Brains-v2.md) and [training workflow](design-docs/AI-Training-Workflow-v2.md)
- [Agent board](agent-board/index.md) for task ownership, reviews and handoffs
