# Defense Workshop Implementation Plan

> **For agentic workers:** Use superpowers:subagent-driven-development with independent disjoint tasks, then integration and review. No commits requested.

**Goal:** A usable local defense authoring, native testing and demonstration-saving workshop.

**Architecture:** Standard-library loopback Python service serves a buildless canvas editor. A freshly exported, source-hashed workshop bundle reuses the two frozen terrain maps without changing them. The evaluation service runs bounded native requests using workshop-only derived catalogs with stationary T1 mobile artillery.

**Tech Stack:** Python standard library, browser Canvas/HTML/CSS/JS, existing Rust native evaluator.

**Spec:** `design-docs/ACH-Defense-Workshop.md` (binding data/API contract).

## Global constraints

- M+E/60; independent work; all installed barriers/artillery counted; extractors excluded from defense cost.
- Fresh attacks 50%,60%,70%...; floor affordable integer packets and expose actual cost; no silent overspend.
- Preserve unknowns, paired controls, finite native ledger and evidence; no automatic policy promotion.
- Preserve frozen experiments and unrelated shared edits. New paths have disjoint owners. Root owns server/integration/docs.
- Operate locally, bind loopback, validate JSON/IDs, cap body/native work, support cancellation, no arbitrary path/shell input.

## Review focus

Stale evaluations after edits; footprint legality and overlapping extractors; mobile-artillery conversion provenance/weapon fidelity; discrete cheap/expensive force budgets; save/load/cancel/poll consistency and input isolation.

### Task 1: Workshop data (source agent)

Files: new `tools/defense_workshop_data.py`, `tools/prepare-defense-workshop.py`, `tools/test_defense_workshop_data.py`.

- [x] Write failing tests for stationary conversion preserving weapons/cost/health, faction entries and projected map identity.
- [x] Export source-backed Armada/Cortex palette and attacker recipes, project catalogs per map, explicitly convert armart/corwolv into stationary defensive forms while retaining original mobile forms for attackers.
- [x] Create a fresh bundle under `runs/defense-workshop-inputs-v1`, include public case metadata, hashes and limitations; communicate actual metadata to root.
- [x] Run focused tests and report source/export support limitations. Do not edit existing exporter, native source or frozen artifacts.

### Task 2: Evaluation domain (domain agent)

Files: new `tools/defense_workshop_core.py`, `tools/test_defense_workshop_core.py`.

- [x] Test 50/60/70 percentages; defense-value calculation includes walls and work; packet floor/no overshoot; faction/range/finite/footprint validation; conservative outcome classification.
- [x] Implement binding domain functions from spec. Use derived catalogs/map data; native path never taken from user JSON.
- [x] Implement finite fresh request/control calls with replay sampling and owned-process cancellation; output recorded immutable wave request/result files. Do not silently retry spent native slots.
- [x] Run focused tests, give exact return shapes/signatures to root, and add meaningful native integration probe if bundle becomes ready.

### Task 3: Browser editor (UI agent)

Files: new `tools/defense-workshop/index.html`, `workshop.css`, `workshop.js`.

- [x] Build a polished usable workshop against the binding API; no package/build dependency.
- [x] Support both map scenarios, faction palette including stationed artillery, visible costs/work, zoom/pan/fit, ghost placement, selection/move/rotate/delete/undo, saved examples/import/export, native evaluation progress/cancel and wave replay.
- [x] Label terrain approximations/nominal ranges without obscuring the editing workflow. Show actionable errors and stale-evaluation state.
- [x] Check JS syntax and test arithmetic/roundtrip helpers where useful. Root will perform real browser integration testing.

### Task 4: HTTP service and integration (root)

Files: `tools/serve-defense-workshop.py`, `tools/defense_workshop_server.py`, `tools/test_defense_workshop_server.py`; runnable documentation.

- [x] Write failing HTTP/storage tests: loopback routes, invalid input, immutable example saves, evaluation fingerprint binding, bounded/one-job semantics.
- [x] Serve UI/maps/bootstrap; job polling and cancellation; immutable example persistence with source/evaluation provenance and downloads; no file traversal/CORS cross-origin execution.
- [x] Integrate bundle/core/UI, run focused suites, launch native wave probes and browser interaction/replay tests; fix observed failures.
- [x] Independent source/code and newcomer UX review; resolve material issues, document launch command/results/limitations. No long training or publication.

Ruling: Existing authorized design plus this user's 'Build the workshop' permits ordinary implementation decisions without another approval step. Use existing dirty checkout to retain simulator dependencies. Independent tasks may run concurrently because their file ownership is disjoint.

Closure: all tasks delivered and independently reviewed. Fresh verification: 46 Python tests, 12 UI helper assertions, 18 domain native calls plus browser evaluation/cancellation, and final live HTTP readiness. User service runs at http://127.0.0.1:8877 with a clean library; QA artifacts are separate. No policy promotion, commits or publication.
