# Adaptive Command Hierarchy

Adaptive Command Hierarchy (ACH) is a Beyond All Reason bot prototype running inside MiniBAR. Its simulator-independent Rust core coordinates persistent squads through complete platoon plans. Scripted controllers provide the baseline; a small shared neural policy can select plans and train through native parallel episodes. Full BAR hosting remains future work.

From this repository in PowerShell:

```powershell
pwsh -NoProfile -File tools/bootstrap-minibar.ps1 -CloneIfMissing -ApplyRoutingPatch -ApplySplashPatch -ApplyEvidencePatch -ApplyVelocityPatch -ApplyArrivalPatch -ApplyTurretPatch -ApplyTelemetryPatch -ApplyFireTargetPatch
cargo run --release -p ach-runner --locked -- --scenario examples/bar-formation-combat/raid-ringed-nest.json --seed 31 --platoon-model models/platoon/geometric-headroom-candidate-2026-10-20.json --out runs/first-platoon
Start-Process .\runs\first-platoon\replay.html
```

Setup requires Git, Rust/Cargo supporting edition 2024, and MiniBAR at `../minibar`. The command above creates it if missing and applies the eight reviewed native patches. An existing checkout is never reset: bootstrap verifies the qualified layers in a scratch copy and rejects unexpected edits to affected files before writing. Unrelated changes are preserved.

The qualified native revision is `12c6356013df8399c8c18c62e982b2d2e6486f43`; bootstrap also accepts pinned base `8994234ef8ec954c729a3d4fb72664337949964b` and routing revision `3d758b07029cb54fdd01a886fe3588d22291ae8a`. The portable patches cover [routing](patches/minibar-route-start.patch), [splash surfaces](patches/minibar-splash-surface.patch), [witnessed destruction](patches/minibar-witnessed-destruction.patch), [blocked-target velocity](patches/minibar-blocked-velocity.patch), [ground arrival/braking](patches/minibar-ground-arrival.patch), [physical turret limits](patches/minibar-turret-state.patch), [read-only launch counters](patches/minibar-shot-telemetry.patch), and [nonpursuing fire-target preference](patches/minibar-fire-target.patch). With all layers already present, running bootstrap without flags verifies them. Cargo uses this repository's lockfile; the first dependency fetch requires network access unless crates are cached.

The demo explicitly selects an unpromoted development candidate: six ordinary development cases pass, with one and two losses on its two raid seeds. The production model default is unchanged; independent assessment and transfer qualification remain open. [Current results](design-docs/ACH-Motion-Learning-Results.md).

Independent aiming is available as an experimental per-side config option. Its first shared-focus policy fails ringed-nest casualty gates and remains off by default; see [usage, validation and retained failures](design-docs/ACH-Shared-Fire-Target-Results.md).

The current demo uses BAR-backed units, separated destinations, bounded travel avoidance and legal destruction confirmation on both sides. Artillery retains useful firing positions; Shellshocker's barrel obeys the source script's +/-90-degree limit. These mechanics are approximations; transient close passes and hard raid failures remain. Turn-aware travel and approach-ordered stations are [explicit experiments](examples/bar-motion-experiments/README.md), disabled by default. The original radius24 withdrawal goal cannot contain a widely spaced platoon; [separate radius128 arrival probes](examples/bar-formation-arrival/README.md) preserve that distinction.

The runner prints mission outcomes and writes an evidence directory. Choose a new output path for each run; existing paths are refused. `--seed`, `--max-ticks`, and `--doctrine preserve|raid|sacrifice` override the scenario; doctrine applies to side 0. Run `cargo run -p ach-runner -- --help` for the command syntax.

For a single full-evidence episode, `--artifact-format machine` keeps the complete JSON replay value and separate decisions, actions, referee, summary and manifest files, with compact JSON and no optional `replay.html`. The default `viewer` format retains the usual pretty JSON and offline HTML. This option changes output packaging only; it does not reduce simulation steps or remove replay fields. Frame sampling is independent: add `--replay-full-rate true` when every native tick must be retained. `--evidence metrics` omits the replay and cannot be combined with this option.

```powershell
cargo run --release -p ach-runner --locked -- --scenario examples/defend.json --evidence full --replay-full-rate true --artifact-format machine --out runs/machine-defend
cargo run --release -p ach-runner --locked -- --inspect runs/machine-defend --out runs/machine-defend-view.html
```

The second command renders the recorded JSON offline without a new simulation. Use a fresh output path. A stopped export can leave incomplete files; a summary alone does not establish a complete replay.

Multiple platoons can now pursue simultaneous Raid and Defend objectives under one team commander, with explicit reserves and separate outcomes. See [run multiple platoons](docs/MULTIPLE-PLATOONS.md) and the [finite pilot results/replays](design-docs/ACH-Multiple-Platoons-Results.md). Operations allocation is currently a deterministic baseline; current PPO training remains single-platoon.

A five-minute Armada commander opening now constructs an economy, produces a mixed force and runs simultaneous objectives. The separate `ach-opening` qualifier records real income, project lifecycle and terrain-aware defense sites. See [opening results, replays and runnable commands](design-docs/ACH-Five-Minute-Opening-Results.md). It is a deterministic baseline; meaningful defense selection remains the next qualification gate before extended opening learning.

Before running an opening, use `ach-opening --preview SCENARIO.json` to print the exact initial jobs, dependencies, wind choices and input SHA256 receipts. Execution consumes the same prepared program and records it as `effective_plan` in its manifest. Preview runs no simulation and reserves no qualification calls; later adaptive building offers remain outside this initial program. See [preparation and verification](design-docs/ACH-Opening-Preparation-Results.md).

Opt-in [adaptive opening qualification](docs/ADAPTIVE-OPENING.md) adds rolling metal/power/defense construction, protected forward builders and temporary streamed build priority with automatic stop conditions. See [current evidence and limitations](design-docs/ACH-Protected-Expansion-Results.md) before starting another evaluation.

Separate [defense-template experiments](examples/bar-defense-templates/README.md) search completed LLT/medium/HLT/dragon's-teeth layouts for extractor protection and region denial. Matched no-defense controls account for deposit richness and access; source archive terrain/metal and explicit movement approximations support the first real-map study. See [results and retained failures](design-docs/ACH-Defense-Templates-Results.md).

## Build a defense example

The [defense workshop guide and visual tour](examples/bar-defense-templates/WORKSHOP.md) walk through placing Armada/Cortex defenses on real source terrain, testing fresh 50%, 60%, 70% attack waves, inspecting replays and saving demonstrations. Open http://127.0.0.1:8877; if needed, start it with `python -B tools/serve-defense-workshop.py`. The workshop's **Guide** link opens the instructions beside your layout, and **Quick first test** prepares a small test without starting it.

## Watch and inspect a recording

By default, full-evidence runs write an offline `replay.html`. Open it directly in a browser; it needs no server, frontend install, or network connection. Play/pause, step, change speed, or jump to a tick. Select a unit on the map or in the hierarchy to inspect its owner, ownership epoch and latest command. The timeline links recorded events to exact decision ticks.

Use the mouse wheel to zoom, middle-button drag to pan, and **Fit map** to reset. Identified units use BAR's source strategic icons. See [navigation, icon mapping and refreshing older pages without simulation](docs/REPLAY-NAVIGATION.md).

To open your earlier `ach-demo` recording:

```powershell
cargo run -p ach-runner --locked -- --inspect runs/ach-demo
Start-Process .\runs\ach-demo\replay.html
```

Inspection reconstructs the logged engine actions and verifies every recorded world hash. It leaves the five original evidence files unchanged and refuses to overwrite an existing HTML file; use `--out runs/ach-demo/another-view.html` for another export. Restore the original MiniBAR source and external map/catalog files if verification reports a mismatch.

**Side 0/Side 1** show owned units and legally disclosed contacts. Unknown radar type/health remain unknown; remembered contacts keep their last reported positions and ages. **Referee** shows the authoritative world and both mission regions, with a separate brain selector. Final referee outcomes appear only at the final tick in referee mode. The exported developer file contains both perspectives; these display filters are not access controls.

The hierarchy shows Strategy, Operations, Platoon, Squads and their units, with a separate Quartermaster production branch. In reinforcement, scrub across the `handoff` event to see the new unit move from Quartermaster to its squad. White arrows show body direction; gold lines show the modeled primary weapon direction, not evidence that a shot was fired. No shots or target locks are invented.

Current recordings also include native weapon-launch counters. Selecting an owned unit shows its cumulative and per-weapon launch events; a brief halo marks a recorded increase. One event can contain several projectiles. Enemy contacts do not receive hidden counters, and older recordings say when launch data was not recorded.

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

For opt-in training that rewards earlier successful Raid/Withdraw completion below casualty cost, use the [completion-efficiency guide](examples/bar-efficiency/README.md). It includes portable inputs, a saved executable and exact-resume commands.

The general training direction is [procedural faction encounters](examples/bar-procedural-battles/README.md): random force sizes from one to hundreds, faction-consistent mixes, usually matched resource value and occasional numerical/value disadvantage. Initial squad membership also varies. Fixed-size examples remain regression diagnostics. The [fresh encounter training guide](examples/bar-procedural-training/README.md) starts the implemented v3 scale/value PPO path: fresh immutable batches, full optimizer-state transfer, exact resume and an absolute cutoff.

For longer hybrid sessions with automatic experience cleanup, compact model history and full-run pins, use the [training storage and launch guide](docs/TRAINING-STORAGE.md).

The [bounded native training guide](docs/BOUNDED-TRAINING.md) preserves the historical 64-input fixed-curriculum experiments, frozen executable/inputs, finite limits and exact resume. Completed plateaued recipes do not justify a day-long extension or replace the procedural training direction.

The [formation experiments](examples/bar-formation-combat/README.md), [gradient reference](docs/GRADIENT-TRAINING.md) and [earlier results](design-docs/ACH-Gradient-Training-Results.md) retain the historical PPO workflows and their limits. Current weights remain experimental. Review spacing, actual weapon launches, target damage and losses alongside mission success.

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
