# Adaptive Command Hierarchy

Adaptive Command Hierarchy (ACH) is a Beyond All Reason bot prototype running inside MiniBAR. Its simulator-independent Rust core coordinates persistent squads through complete platoon plans. Scripted controllers provide the baseline; a small shared neural policy can select plans and train through native parallel episodes. Full BAR hosting remains future work.

From this repository in PowerShell:

```powershell
pwsh -NoProfile -File tools/bootstrap-minibar.ps1
cargo run --release -p ach-runner --locked -- --scenario examples/platoon-curriculum/development/raid-ringed-nest.json --out runs/first-platoon
Start-Process .\runs\first-platoon\replay.html
```

Setup requires Git, Rust/Cargo supporting edition 2024, and MiniBAR at `../minibar`. The qualified native revision is `12c6356013df8399c8c18c62e982b2d2e6486f43`. Bootstrap also accepts baseline `8994234ef8ec954c729a3d4fb72664337949964b` and routing revision `3d758b07029cb54fdd01a886fe3588d22291ae8a`, with all four included patches verified: the [routing fix](patches/minibar-route-start.patch), [splash surface fix](patches/minibar-splash-surface.patch), [witnessed-destruction channel](patches/minibar-witnessed-destruction.patch), and [blocked-target velocity correction](patches/minibar-blocked-velocity.patch). Bootstrap checks an existing checkout without resetting it; add `-ApplyRoutingPatch`, `-ApplySplashPatch`, `-ApplyEvidencePatch` and `-ApplyVelocityPatch` to apply whichever reviewed patches are missing. If MiniBAR is absent, add `-CloneIfMissing` to create the pinned checkout and apply all four patches. The velocity correction prevents a stationary blocked ground unit from publishing navigation drive speed to weapon prediction; moving-target lead remains active. The routing fix corrects exact endpoint caching and movement circling the route's start; the splash fix uses distance from the modeled collision surface for area damage. Cargo uses this repository's lockfile; the first dependency fetch requires network access unless the crates are cached.

The runner prints mission outcomes and writes an evidence directory. Choose a new output path for each run; existing paths are refused. `--seed`, `--max-ticks`, and `--doctrine preserve|raid|sacrifice` override the scenario; doctrine applies to side 0. Run `cargo run -p ach-runner -- --help` for the command syntax.

## Watch and inspect a recording

Every new run writes an offline `replay.html`. Open it directly in a browser; it needs no server, frontend install, or network connection. Play/pause, step, change speed, or jump to a tick. Select a unit on the map or in the hierarchy to inspect its owner, ownership epoch and latest command. The timeline links recorded events to exact decision ticks.

To open your earlier `ach-demo` recording:

```powershell
cargo run -p ach-runner --locked -- --inspect runs/ach-demo
Start-Process .\runs\ach-demo\replay.html
```

Inspection reconstructs the logged engine actions and verifies every recorded world hash. It leaves the five original evidence files unchanged and refuses to overwrite an existing HTML file; use `--out runs/ach-demo/another-view.html` for another export. Restore the original MiniBAR source and external map/catalog files if verification reports a mismatch.

**Side 0/Side 1** show owned units and legally disclosed contacts. Unknown radar type/health remain unknown; remembered contacts keep their last reported positions and ages. **Referee** shows the authoritative world and both mission regions, with a separate brain selector. Final referee outcomes appear only at the final tick in referee mode. The exported developer file contains both perspectives; these display filters are not access controls.

The hierarchy shows Strategy, Operations, Platoon, Squads and their units, with a separate Quartermaster production branch. In reinforcement, scrub across the `handoff` event to see the new unit move from Quartermaster to its squad. White arrows show body direction; gold lines show the modeled primary weapon direction, not evidence that a shot was fired. No shots or target locks are invented.

World frames are retained every native tick for short episodes. Longer recordings sample at a disclosed stride, retaining at most 2,001 frames including start/end; every native hash is still verified. At intermediate sampled times, the map shows its displayed frame tick while decision panels use the requested tick. The map is a schematic of positions and mission regions; terrain, projectiles and full runtime checkpoint restore are not implemented.

## What runs

Strategy grants standing resource budgets and operational intent. Operations assigns and revises platoon missions and requests capabilities. Quartermaster offers and queues a small production job, tracks construction and delivery, and hands off the completed unit. Platoons coordinate persistent squads; squad controllers choose movement modes; unit execution submits sparse commands under one command owner per unit.

Orders and reports carry revisions. A damaged platoon can object to a hold order; preservation doctrine withdraws it, while explicit sacrifice doctrine authorizes a delay. Stale messages and commands cannot regain authority after reassignment. Operations and Quartermaster coordinate as peers under a shared budget ledger.

The formation library implements CHARGE, HOLD, ORBIT, ENCIRCLE and KITE with stable slots, mode dwell and persistent state. The initial heuristic uses only a subset where its simple mission/range rules apply; tests exercise all five executors. Bounded formations issue movement orders and use MiniBAR's automatic fire. Explicit focus-fire and learned geometry are future work. Formation labels, observed execution quality, and engine acceptance are separate evidence.

## Scenarios and evidence

The original top-level examples and `examples/platoon-curriculum` use **illustrative synthetic unit statistics**. The separate [BAR-backed curriculum](examples/bar-platoon-curriculum/README.md) imports source-checked BAR units. Its terrain and starting encounters are authored exercises; neither curriculum establishes full-BAR tactical strength.

| Scenario | Exercises |
| --- | --- |
| `hold`, `withdraw`, `delay` | Holding, withdrawal or authorized delay under an approaching RAID opponent; delay starts damaged |
| `raid` | Opposing raids with overlapping objectives and bounded engagement |
| `defend` | Protect a named factory while the opponent tries to destroy that same factory by the same deadline |
| `reinforcement` | Factory protection under attack, real production, rally travel and acknowledged squad ownership |
| `missing-capability` | A request that cannot be fulfilled and a truthful blocker |
| `crossing`, `overtaking` | Moving approaches that start outside weapon range |
| `radar-contact`, `neither-aware`, `one-aware` | Unknown radar contacts and different initial awareness |
| `developed-base` | A larger synthetic force/base protection scenario against an asset-destruction raid |

`manifest.json` identifies the effective configuration, build-time source fingerprints, executable identity, current worktree revisions, executor versions, timings and known limitations. Build identity and later worktree identity are separate. `decisions.jsonl` contains side-tagged actor contracts, acknowledgments, feedback, reports, ownership epochs, mission closure reasons and commands. `actions.jsonl` contains actual engine orders. `referee.json` holds authoritative outcomes and state hashes; it is never an actor input. `summary.json` records task success separately from termination, truncation and actor/referee disagreement.

The core only receives filtered facts. Unknown contact identity/HP remain unknown, and hidden-target failure codes are collapsed before feedback. The adapter's own-unit production supplement never exposes the enemy entity store to the core. Actor-view and referee data must stay separate when adding training.

Current combat execution shares a live combat focus across an attacking platoon, uses individual weapon ranges for firing positions, and anchors legacy defenders around their protected asset. To reproduce earlier independent routing, set `combat_execution` to `"historical"` on each controlled bot; the default is `"coordinated"`. [Combat qualification and remaining limits](design-docs/ACH-Coordinated-Combat-Results.md) include native firing participation, casualty regressions, and stronger-opponent results.

An explicit `--combat-execution synchronized` experiment paces fast attackers while slower support approaches. It improves firing overlap in the qualified probes but delays first fire and does not improve total goal count; Coordinated remains default. See [results and replay commands](design-docs/ACH-Synchronized-Approach-Results.md) and the portable [approach probes](examples/approach-probes/README.md). `--learner-side` selects which side receives an execution override.

DEFEND protects one explicitly named friendly stationary asset through its deadline. Intrusion and asset damage do not cause failure; losing the exact asset does. Defender casualties are reported separately. Troop-preservation doctrine cannot silently replace protection with a successful retreat; an explicit revision abandoning the asset closes the original defense as failed. The region bounds movement and pursuit rather than defining a forbidden enemy zone.

HOLD/DELAY retain continuous area-control goals; WITHDRAW requires rally arrival by the deadline. A named-target RAID must destroy its designated enemy asset; an untargeted RAID requests at least one enemy combat loss in its region. The actor can report uncertainty because disappearance from sensors does not prove destruction. Setting a bot's `destruction_evidence` to `"witnessed"` enables legal event-time LOS kill confirmation for Destroy/Attrition. It defaults to `"off"` to preserve recorded controls. Radar-only or unseen disappearance remains uncertain; wreck association is not implemented. See the [observed-target replay example](examples/witnessed-evidence/README.md). Factory protection and destruction use the same target and deadline, so their referee outcomes are complementary. Tactical subgoals such as withdrawal and attrition can both succeed during an actual fight; these are mission outcomes, not match wins.

For WITHDRAW, each bot can explicitly request an `arrival_radius` around its `rally` (default 24 world units). This is the Reach objective area; `region` remains travel authority. The requested area must fit inside that authority. It also applies when preservation doctrine revises HOLD to WITHDRAW. The inspector draws the arrival circle. Raw Reach completion does not require a minimum surviving fraction; training additionally requires at least 75% of initial combatants to survive, shown separately in the final referee view. [New radius-64 diagnostic scenarios and results](design-docs/ACH-Rally-Arrival-Results.md) preserve the old radius-24 failures.

Scenarios bind `mission_targets: ["asset-name", "asset-name"]` to a spawn's `name`; adapter-local entity IDs stay out of scenario authoring. DEFEND requires an own stationary noncombat asset. A named RAID target must already be legally disclosed at the initial observation; use an untargeted search raid for an undisclosed target. New runs reject legacy DEFEND configurations without targets; action-only inspection still reconstructs old recordings using their explicit original goals.

Each of the original 13 top-level fixtures includes a RAID opponent that advances at least 40 world units toward its objective and reaches opposing weapon range in both qualification seeds. Sensor fixtures retain their stated awareness restrictions, so physical range alone does not prove detection or damage. Withdrawal and overtaking use a 15-tick execution cadence for moving-target approaches: more frequent route replacement can stall the approximate native mover. The final legal observation is recorded at the episode horizon, which covers both sides' deadlines; follow-up actions beyond it remain deferred. Reinforcement arrival and on-time delivery have separate summary fields.

Restricted movement circles are qualified for the included flat map and synthetic movers. A 32-unit destination guard accommodates their turning and waypoint behavior. External maps or catalogs require authority covering the whole map until constrained routing and other movement profiles are qualified. Scenario sensor values configure the synthetic ranger and foe definitions respectively; imported catalogs use their own sensor data.

`ach_minibar::replay_actions` can replay an episode's engine orders from the initial configuration without running a controller. Tests compare the resulting world hashes with the original run. Arbitrary mid-game snapshots are not implemented.

## Compare formation baselines

Compare five fixed formation selectors, the legacy heuristic and the `tactical` candidate on matched scenarios:

```powershell
cargo run --release -p ach-runner --locked -- --compare-formations examples --out runs/formation-baselines
```

This runs 13 scenarios × two seeds × seven selectors = 182 native episodes, sequentially inside one process, and writes one compact `baseline-report.json`. It does not train weights or export a replay for every episode. Seeds default to 7 and 19; `--seed N` selects one seed. `--learner-side 1` evaluates the other side. Each comparison changes only the learner's formation selector; initial conditions, opponent configuration, parents and executor rules remain matched. Parents can react differently to different execution outcomes.

For varied ranges, force ratios, temporary cover, stochastic combat and contact transitions, use `--compare-formations examples/selection-development` (112 episodes). The [development suite guide](examples/selection-development/README.md) explains the differences and limits. [Measured results](design-docs/ACH-S1-Headroom-Results.md) leave `tactical` unpromoted: it uses legal range/composition facts and mission geometry, but the legacy heuristic remains the default.

The report separates requested-mission success from final replacement-mission success, with separate paired gain/regression lists for both. It includes per-case outcomes/losses, requested/accepted/reported execution counts and the share of requests matching the configured fixed mode. Counts are squad reports, not elapsed time or proof of physical formation quality. Switches count changes within the same assignment. Fixed modes retain scripted withdrawal/expiry/terminal behavior, contact prerequisites and dwell. The seed-sensitivity block identifies identical reported behavior across seeds; repeated deterministic seeds do not add independent evidence. Hindsight successful fixed modes are diagnostic rather than a deployable selector or an optimal-switching upper bound. These are synthetic development cases, not sealed tests or competitive win rates.

Inspect an individual comparison mode using ordinary evidence export:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/defend.json --selector encircle --out runs/encircle-defense
Start-Process .\runs\encircle-defense\replay.html
```

Use the comparison's seed and learner side when reproducing a row. `heuristic`, `tactical`, `charge`, `hold`, `orbit`, `encircle`, and `kite` are available; the default remains `heuristic`. The [TODO list](TODO.md) tracks selector learning and remaining platoon qualification.

## Train platoon plans

The [movement stability results](design-docs/ACH-Movement-Withdrawal-Results.md) record fewer raid route flips with unchanged goal counts. Experimental [withdrawal approach controls](docs/WITHDRAWAL-CONTROLS.md) let you compare direct and threat-aware routes; they have not improved the current withdrawal goal failures.

For supervised initialization followed by PPO, use the [gradient training guide](docs/GRADIENT-TRAINING.md). Both paths run native MiniBAR episodes and update the existing portable policy with backpropagation. The [first gradient results](design-docs/ACH-Gradient-Training-Results.md) match Direct on assessment and transfer; PPO has not improved the selected model. The evolution-strategy path below remains available as a control.

Use the [BAR-backed role curriculum](examples/bar-platoon-curriculum/README.md) for new role training. It imports actual Pawn, Blitz, Rocketeer, Centurion and Shellshocker definitions through MiniBAR's unit DB and exporter. The commands below use this BAR-backed curriculum. The earlier synthetic experiment remains available for regression checks; its qualification does not transfer to the new catalog.

Build and train from this directory in PowerShell:

```powershell
cargo run --release -p ach-train --locked -- --config examples/bar-platoon-curriculum/campaign-hidden8-seed1.json --out runs/my-platoon-campaign
```

The campaign uses six training families and three separate development families. Each generation prints goal completion, development fitness, the strongest scripted baseline, episode/tick counts, throughput, ETA and rejected actions. The initial BAR-backed two-generation smoke measured approximately 85–94 episodes/second; these larger encounters use real movement and projectile behavior. The overnight run uses frozen executable/input copies and an automatic 07:00 Pacific cutoff on 2026-10-20; its [status](runs/bar-overnight-2026-10-20/status.json) records checkpointed work. The four choices are Direct, Screen, Pincer and Regroup. One network serves the platoon; squads keep their own assignments and executor state. Withdrawal and expired authority remain scripted.

The run saves `best-policy.json`, `checkpoint.json`, `training.jsonl` and `report.json`. To add 32 generations with the same sources and inputs:

```powershell
cargo run --release -p ach-train --locked -- --resume runs/my-platoon-campaign --generations 32
```

Resume restores optimizer and random state. It refuses changed source, catalog, map or configuration identities. Run a new campaign after implementation changes; loading old weights for a separately recorded evaluation is supported. Use a new output directory for each campaign.

Run your selected policy and open its decisions:

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/bar-platoon-curriculum/development/raid-ringed-nest.json --platoon-model runs/my-platoon-campaign/best-policy.json --out runs/my-platoon-replay
Start-Process .\runs\my-platoon-replay\replay.html
```

The mission panel shows the recorded plan, stage and each squad's role, anchor and requested mode. To compare the same policy against six scripted controls:

```powershell
cargo run --release -p ach-runner --locked -- --compare-platoons examples/bar-platoon-curriculum/assessment --platoon-model runs/my-platoon-campaign/best-policy.json --out runs/my-platoon-comparison
```

Comparison defaults to seeds 53/67/79/97. The BAR-backed families derive from inspected synthetic geometries, so they are not an untouched sealed test. New model results require their own evaluation. For historical context, the previous **synthetic** V4 experiment selected the eight-hidden-unit seed-1 model at generation 53 by development score 685.566. It passed the original 24-case functional assessment (24/24, 24 combat losses, zero rejects), matching coordinated and fixed Pincer on goals while using fewer losses than either (35 and 32). On six separately authored transfer families, it completed 16/24 (RAID 8/8, DEFEND 8/8, WITHDRAW 0/8), with 48 combat losses and zero rejects; fixed Pincer also completed 16/24 with 46 losses. These are exposed synthetic regressions, and ambush withdrawal/generalization remain open. The selected weights remain experimental and unpromoted. The [v4 qualification receipt](design-docs/qualification/2026-10-20-functional-platoons.json) is authoritative for the final results; see the [results](design-docs/ACH-Functional-Platoons-Results.md), [curriculum](examples/platoon-curriculum/README.md) and [functional platoon plan](design-docs/ACH-Functional-Platoons-Plan.md) for context and experiment boundaries.

## Code and checks

| Crate | Responsibility |
| --- | --- |
| [ach-core](crates/ach-core/src/lib.rs) | Contracts, observations, ownership/budget services, formations, controllers and runtime |
| [ach-minibar](crates/ach-minibar/src/lib.rs) | Stateful MiniBAR Strategy adapter, native-tick episodes, legal feedback and separate evaluation |
| [ach-runner](crates/ach-runner/src/main.rs) | Scenario CLI and evidence artifacts |
| [ach-train](crates/ach-train/src/lib.rs) | Parallel native policy training, checkpoint/resume and development comparisons |

```powershell
cargo test --workspace --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
node --test crates/ach-runner/viewer/model.test.js
pwsh -NoProfile -File tools/validate-ach.ps1 -Profile Smoke -OutputRoot runs/my-smoke
```

The smoke script builds release mode, runs the 13 scenarios with seeds 7 and 19, checks evidence/controller coverage, continuous per-tick HOLD semantics, attacker pressure and engine rejection counts, and records a verification receipt with the executable's SHA-256. The final v4 smoke receipt covers all 26 cases with zero rejects. Final v4 verification also recorded 282 workspace tests, 16 JavaScript tests, 497 MiniBAR engine tests and this 26-case smoke run. Source/configuration fingerprints in the portable runner are explicitly labeled FNV-1a-64, not cryptographic hashes. Timing counters separate formation selection, deterministic geometry, observation conversion, overall controller work and world stepping.

Node is needed only for viewer development tests. `tools/check-inspector.cjs` exercises the actual offline UI using development-only Playwright/Chromium; pass `--replay`, `--radar`, `--combat`, `--screenshots`, and, if necessary, `--playwright-module` and `--browser` paths. Opening an exported replay requires only a browser.

## Scope and coordination

This is a ground-combat and small-production prototype for two sides. It does not provide competitive full-game strategy, a general economy/tech planner, team coordination, special-ability control, or full BAR loading. Learned plan selection is experimental; the scripted fallback remains available. MiniBAR remains an approximate simulator; BAR/Recoil fidelity and formation rankings have not been validated. Success in a fixture is not evidence of bot strength.

The first mission receiver binds Operations controller 2 to platoon controller 10. It supports the primary movement circle and no-pursuit constraint; unsupported preservation, nested-region and budget constraints are rejected explicitly. Production budgets are enforced separately by the ledger. General reflex leases and per-unit learned decisions remain future work.

- [Implementation results and remaining limits](design-docs/ACH-First-Milestone-Results.md)
- [Replay inspector results and qualification](design-docs/ACH-Replay-Inspector-Results.md)
- [Target defense and contested scenario results](design-docs/ACH-Contested-Objectives-Results.md)
- [Formation baseline comparison results](design-docs/ACH-Formation-Baselines-Results.md)
- [Platoon implementation, training and remaining performance gaps](design-docs/ACH-Functional-Platoons-Results.md)
- [MiniBAR bridge qualification](design-docs/MiniBAR-Bridge-Qualification.md)
- [Approved first milestone](design-docs/ACH-First-Milestone.md) and [implementation plan](design-docs/ACH-First-Milestone-Plan.md)
- [Hierarchy design](design-docs/Hierarchical-Brains-v2.md) and [training workflow](design-docs/AI-Training-Workflow-v2.md)
- [Agent board](agent-board/index.md) for task ownership, reviews and handoffs
