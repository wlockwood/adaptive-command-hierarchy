# Defense template research and implementation

User authorization: October 26, 2026, research and implement a separate defense-template training setup. Missions are protect specified metal extractors and prevent enemies entering a specified region. Faction-specific special extractors are deferred.

## Design

Use a separate completed-defense native evaluator and a bounded offline parameter search, reusing MiniBAR's current catalog, placement, resource generation, routing and combat. Existing ACH policies and experiments remain unchanged. A separate evaluator isolates composition/geometry from constructor scheduling; an integrated opening learner would confound those decisions, while a purely geometric score cannot establish combat effectiveness. The selected first approach is completed-defense search with actual native episodes.

Seeds include no defense, wall only, LLT/medium laser/HLT lines and mixtures, with and without dragon's teeth. Parameters include count, clear turret spacing, barrier spacing, barrier setback, rotation and anchor. All placements snap and validate natively; illegal candidates are recorded rather than silently moved. Keep separate metal/energy/build-work/upkeep costs and an explicit energy-to-metal ranking conversion. The search can choose zero investment. No universal cluster-size assumption or height bonus.

Protect missions retain individual extractor identity, source node identity, actual native generation, survival and losses. Region denial measures unique attackers entering the goal and first entry time, including swept segment entry between steps. Rank incremental benefit against the matched no-defense episode, charging the entire installed defense cost; rich clusters can justify more investment and naturally inaccessible sites gain no free credit. Report raw metrics independently of the scalar objective. Baseline accessibility includes route status, distance and travel time for each attacker; unreachable baselines are diagnostics, not evidence of successful defense.

Use source-derived catalog data with hashes, explicit approximations, and opt-in height-aware weapon envelopes. Preserve actual cluster coordinates and per-node yields. Native map acquisition is preferred for transfer; coarse replay-derived maps are rejected as accurate inputs. Synthetic flat/choke/ridge/depression fixtures provide controlled mechanics and richness tests, explicitly labeled synthetic. Real-map import must preserve full terrain/movement/metal data and reject missing masks rather than inventing passability. No faction-specific cloak/armed extractor optimization, construction training or long unattended campaign in this milestone.

Attacks use a fixed, named policy with visible-contact targeting and route-aware movement, including attacks on visible blocking defenses. Search uses train/development splits; held-out maps stay outside optimizer ranking. Produce compact scorecards, input and executable hashes, a finite preregistered call budget and selected trajectory artifacts. Results are development evidence, not a promoted in-game policy.

## Implementation plan

**Goal:** A runnable, separately bounded template search for the two missions.

**Architecture:** New `ach-defense-template` binary in ach-minibar (automatic Cargo binary discovery); new Python preparation/search module and CLI. Keep code isolated from existing opening/trainer files in the dirty shared checkout. Reuse `runs/ach-809/target` only after checking processes and released reservations.

**Tech stack:** Rust, existing serde/MiniBAR dependencies; Python standard library.

### Task 1: Sources, fixtures and template search contracts

Files: `tools/defense_templates.py`, `tools/prepare-defense-templates.py`, `tools/test_defense_templates.py`, `examples/bar-defense-templates/`.

- [x] Write and observe failing tests for 1.0 versus 2x8.6 yield, variable cluster counts, footprint-aware spacing/rotation, barrier gaps, no-defense option, rejection of coarse/missing real-map data, deterministic finite search and matched incremental fitness.
- [x] Export a small source-backed defense/attacker/extractor catalog with provenance. Prepare controlled terrain and preserve source metal units; native extraction must reconcile individual yields rather than double-count neighbors.
- [x] Implement reproducible candidate enumeration, explicit cost conversion, input validation, training/development separation and bounded native orchestration.
- [x] Run Python tests and fixture regeneration checks.

### Task 2: Native completed-template evaluator

Files: `crates/ach-minibar/src/bin/ach-defense-template.rs`, `crates/ach-minibar/src/bin/defense_template/{config,evaluate}.rs`.

- [x] Write and observe failing pure tests for region crossing, score/loss accounting, per-extractor identity and invalid mission/geometry/budget data.
- [x] Implement JSON request -> JSON result, native placement rejection, legal-contact attacker policy, route accessibility, per-extractor generation, unique breakthroughs, firing participation and retained trajectory samples.
- [x] Register every native evaluation before World creation in a fresh bounded run ledger. Output errors are retained; no retries or hidden extra calls.
- [x] Run focused Rust tests, strict scoped Clippy and isolated release build.

### Task 3: Research qualification and usable workflow

Files: `examples/bar-defense-templates/README.md`, `design-docs/ACH-Defense-Templates-Results.md`, fresh ignored run directory.

- [x] Verify source wall/fire/routing mechanics and actual income for neighboring deposits. Run a finite matched pilot with no-defense, wall, turret and barrier variants for both missions, including poor/rich/access contrasts.
- [x] Run a bounded search, retaining all rejection/failure evidence and per-case results. Capture selected trajectories and show terrain/template geometry.
- [x] Review complete changes independently, fix material findings, rerun relevant tests and document runnable commands, provenance, measured results and limitations.

## Review focus

Do not confuse map-native yield with displayed metal/second; do not add neighboring node yields to every extractor; charge defense cost even when it survives; never reward a naturally unreachable baseline as incremental defense value; reject illegal placements without quietly shrinking the design; detect brief region crossings; keep development/held-out data out of training selection; retain launch counts from dead defenses; a routing failure cannot establish wall strength.

No commit, merge or push was requested. Preserve concurrent work and report focused validation separately from repository-wide verification.

Implementation delivered; measured evidence, retained failures and limits: [results](ACH-Defense-Templates-Results.md). Broad global qualification failed on two routing-stalled controls; no universal policy was promoted.

## User-selected real maps

User subsequently selected Supreme Isthmus and All That Glitters to contrast a contested choke with open high ground. Add source-exact crops and map-specific source deposit cases for both, independently qualify no-defense approaches before comparing templates, and retain the same movement/feature approximation limits.

- [x] Prepare Supreme Isthmus terrain, actual metal cluster, projected catalog and two mission cases.
- [x] Prepare All That Glitters terrain, actual metal cluster, projected catalog and two mission cases.
- [x] Run finite registered comparisons, inspect terrain and trajectories, and add evidence to the report/workflow.

Final map preparation and finite studies delivered October 27. Enhanced actor v5 is isolated behind case configuration, uses public body-clear routes and legal raid itineraries, and leaves legacy exact-hash controls unchanged. The long Supreme protection control remains excluded; no global readiness claim or long campaign was made.
