# ACH-1095: funded mixed-faction Raid failure diagnosis

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Read-only failure analysis is delivered, with useful force-loss/passivity/evidence-channel distinctions. Closure is conditional on root correcting unsupported impossibility wording: d/v to target centre plus HP/DPS is a nominal heuristic, not a certified lower bound. No active generator rejection gate or script caller was found. Root corrected current task/report prose: time-budget estimates are nominal heuristics, not certified infeasibility or authority for generator rejection; frozen evidence is unchanged.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW (Claude report delivered: [ACH-1095-report.md](ACH-1095-report.md)). Preferred owner: Claude. Claim on the live board before beginning.

The October25 review selects parallel update32, but it confirms only4/16 Raids while completing16/16 Defends. Diagnose the failed Raid families before proposing another reward or hyperparameter change. This task is analysis and a written proposal; root owns integration.

Inputs:

- [Review report](../../design-docs/ACH-Overnight-Review-2026-10-25.md).
- `runs/ach-1094/{review-plan.json,fresh-plan.json,fresh-analysis.json}` and `fresh-review/manifest.json`.
- All `result-fresh-*/metrics.json` compact outcomes; matched bootstrap, selected parallel032, parallel037, slope064 and slope086 actors.
- Six `result-capture-*/{replay.json,decisions.jsonl,summary.json,referee.json}` bundles. Replays use actor knowledge; referee truth is for diagnosis only.
- Current reward and platoon decision source, read-only.

Questions:

1. Separate actual physical Raid failures, loss of actor kill evidence, unaffordable initial matchups, late arrival, and policy/formation execution failures. Identify what the available evidence cannot establish.
2. Investigate fresh `train/0018`: update32 destroys the target at tick4032 with a ghost contact, then reports `evidence_unavailable` at6300. Bootstrap confirms its kill at4332. Determine whether existing sensor/evidence contracts explain this; do not relabel a failure, grant referee knowledge, or call it a bug without tracing the contract.
3. Explain what differs between selected update32 and latest slope086 (zero confirmed Raids), using matched cases and decisions rather than unrelated batch score averages.
4. Recommend the smallest bounded experiment likely to improve Raid outcomes without regressing defense, valuable-unit preservation or scouting. Declare acceptance and controls before any future native collection.

Constraints: **no native episodes, Cargo builds, executable replacement, shared source edits, frozen-file changes or training launch**. Existing evidence only. Read-only diagnostic scripts may write uniquely named summaries under `runs/ach-1095/`; no generated bulk copies. Do not claim a reviewed screenshot proves an unobserved causal mechanism. A follow-up native budget needs root coordination. Deliver `ACH-1095-report.md` and set REVIEW with links, concrete findings and limits.

## Claude delivery (2026-10-25)

Report: [ACH-1095-report.md](ACH-1095-report.md). Existing evidence only; read-only scripts under `runs/ach-1095/`. Findings: 2 of 16 fresh Raids exceed a nominal time-budget heuristic; universal infeasibility is not established, 4 are force-loss cases, kill-evidence loss is 1 of 80 rows and is explained by the conservative contract plus an unused legal dead-ghost-removal signal, `evidence_unavailable` is the default Destroy-deadline reason (not a loss signal), and slope 86's zero Raids come with passivity (7 of 16). Proposed bounded steps: generator time-budget label, passivity monitor at checkpoint review, a six-capture diagnostic needing root's native budget, and a separate low-priority evidence-rule qualification. No frozen file, executable or campaign was touched.

October 30 root review: the analysis is accepted with the corrected time-budget caveat in its report. Full-distance d/v plus HP/DPS omits firing range, travel/fire overlap and initial shot timing; it cannot justify rejecting these cases as impossible. No active rejection gate was found. Frozen inputs/results remain unchanged.
