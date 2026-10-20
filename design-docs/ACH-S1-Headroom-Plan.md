# S1 headroom development implementation plan

> **For agentic workers:** Use superpowers:executing-plans for inline integration; Claude has the independently testable core-policy task. Existing user authorization is to proceed with the next implementation step in this shared checkout.

**Goal:** Measure a credible candidate heuristic across distinct development families before implementing learned squad selection.

**Architecture:** Add `tactical` beside the unchanged heuristic and fixed controls. Reuse the ordinary MiniBAR runner, five frozen executors and matched report format. External synthetic catalog/map files provide variation without engine changes.

**Spec:** [Training workflow S1](AI-Training-Workflow-v2.md#42-s1--establish-selection-baselines-and-headroom), [checkpoint](ACH-Plan-Checkpoint.md), and [active sequence](../TODO.md).

## Constraints and review focus

- Only legal own state, mission contracts and current contacts/identified profiles may affect choices. Unknown radar contacts do not disclose type/range; ghosts do not become live targets.
- Keep default heuristic, five executors, cadence/dwell/slot state, withdrawal and terminal authority behavior unchanged.
- Do not modify MiniBAR. Native angular spread supplies stochasticity; no synthetic hit roll or accelerated physics approximation.
- Leave the original 13 fixtures intact. New families are development data, not held-out tests. Explicitly disclose whole-map authority required by the adapter for external data.
- Compare both learner sides with unchanged opponents. Distinguish requested and revised goals, and candidate policies from fixed-mode hindsight lists.
- Inspect whether damage/engagement and contact transitions actually happen, rather than inferring them from fixture names. Disclose missing support/temporal cases and execution failures before claiming S1 complete.

## Tasks

- [x] ACH-404, Claude: add `SelectorPolicy::Tactical`, explain range/composition/goal-aware decisions, test legality and state retention; [scope and handoff](../agent-board/completed/ACH-404-tactical-baseline.md).
- [x] ACH-405, Codex: test seven-policy reports and candidate/fixed distinctions, observe failure, integrate CLI/reporting.
- [x] ACH-405, Codex: test and supply eight separate families: range advantage/disadvantage, mixed ranges, numerical advantage/disadvantage, offset cover, spread duel and approach/contact transition. Prove same-seed replay and differing seeded outcomes/counts.
- [x] Qualify old and new suites for both sides; retain truthful gains, regressions, seed diagnostics and build/input identities. Export representative replays.
- [x] One fresh integration review, fix consequential findings with regressions, then run final workspace tests/format/lint and publish [results plus remaining S1 work](ACH-S1-Headroom-Results.md).

Native parallel optimization remains BACKLOG ACH-410; this task adds no trainer or weights.
