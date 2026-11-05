# Side-scoped opening learning implementation plan

> **For agentic workers:** Execute inline with superpowers:executing-plans. The active project goal continues the existing approved opening-learning boundary. Review the complete change independently before native qualification. Preserve concurrent workshop/UI and frozen campaign work.

**Goal:** Run a candidate economic selector against a frozen opponent through the existing opening runtime, evidence adapter and bounded pilot driver.

**Architecture:** Resolve policy/economy by side, keep deterministic safety/parent ownership unchanged, and bind fixed-opponent identity into newly scoped experiment records. Retain legacy shared-policy behavior and strict periodic decision evidence.

**Tech stack:** Rust runtime/evidence, Python pilot executor, existing masked four-class investment policy and PPO artifacts.

**Spec:** design-docs/ACH-Side-Scoped-Opening-Learning.md.

## Constraints and review focus

- No global/scoped ambiguity or disabled-side fallback.
- Never overwrite the opponent policy, seed or interval; independent deep copies when splitting global economy.
- Keep old pair keys and default serialization unchanged; new scope cannot reuse shared-policy references.
- Macro budgets still filter offers before investment selection; do not add resource/movement ownership.
- Event-driven learned clocks remain unsupported; fixed cadence and 256 decisions stay enforced.
- Preserve actor legality, receipt/model/logit/feature/job validation and all closed qualification budgets.

### 1. Runtime and policy resolution

- [x] Add failing config/actual-host tests under opening/investment_scope_tests.rs.
- [x] Implement `OpeningConfig::investment_for(side)` and mutually exclusive optional per-side policies in runner.rs.
- [x] Validate local economy, model, clock, services and legacy restrictions. Permit explicitly scoped selectors under the scripted macro parent.
- [x] Resolve the actual host InvestmentRuntime by side and pass focused tests.

### 2. Evidence and fixed-opponent executor

- [x] Add converter regressions in tests/support/side_scope_evidence.rs, included by opening_evidence.rs.
- [x] Resolve focal policy/economy without weakening receipt, behavior, side, cadence, model or job checks.
- [x] Add pure executor scope tests, then implement fixed-opponent scenario materialization, pair identity and truthful scope metadata.
- [x] Test full bounded fake-child registration/reference/learning flow and unchanged legacy cases; no World from these tests.

### 3. Native qualification and handoff

- [x] Independently review the whole slice and fix material findings.
- [x] Run focused suites/workspace checks, freeze source/build identities and register at most six new native calls before execution.
- [x] Demonstrate real scoped decisions and conversion, unchanged opponent configuration and baseline/identity parity where required.
- [x] Report headroom, unknowns and remaining gates. Publish a bounded runnable example, update the board and archive only delivered scope. No extended training or promotion.

Qualification note: V2 is closed after one native baseline rejection, five unused slots retired. A separately reviewed V3 amendment permits at most six NEW calls (task cumulative ceiling seven), with actor-observed vacancy required on both sides and no source changes. See the design/task amendment and runs/ach-side-learning-20261103/qualification-v3-amendment.json.

V5 completes the six-arm matrix with four new calls and exact prior-control reuse. Seven task-wide native calls are exhausted; all windows closed, no optimizer. Real Teacher/Sampled conversion and physical parity pass, but only six actor samples per sampled episode and no multiple-build-class choice. The detailed result report and portable examples are delivered; final independent audit and task archival remain the last handoff checks.

Final independent native audit accepted: runs/ach-side-learning-20261103/independent-native-v5-audit.md. All bounded milestone steps complete; training quality/continuity follow-ups are separate tasks. No extended training or policy promotion.
