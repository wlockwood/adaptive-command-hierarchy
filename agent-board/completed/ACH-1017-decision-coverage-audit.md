# Decision coverage before extended training

Status: DONE (see [report](ACH-1017-report.md)). Analysis only; no native episodes, builds, training, source edits, or evaluation-set execution. Claim this row in the agent index before starting. Write findings in ACH-1017-report.md; leave integration and any later experiment to Codex/user review.

The [completed broader study](../../design-docs/ACH-Diverse-Training-Results-2026-10-22.md) ran 30,520 optimization episodes. The selected policy improves five exposed clocks in total, retains all 40 exposed/stress gates, and saves one unit. All eight held-out final native states are identical to the warm start. More wall-clock training on the same recipe has not demonstrated more useful behavior.

Use the existing paired full replays in runs/ach-1012/replay-review and runs/ach-1015/replays, tracked shared-policy input/output definitions, the saved old/new models, and frozen curriculum descriptions. Do not open other historical assessment/transfer suites or tune against the consumed held-out cases. Do not attribute projectile victims from focus labels. Missing replay artifacts should be reported, not regenerated within this task.

Produce a concise evidence-based answer to:

- Which learned plan transitions actually changed in the observed improvements? Which decisions remain controlled by scripted execution?
- Which relevant situations do the exposed scenarios fail to distinguish through the shared policy's inputs: legal witness retention, lagging units, mixed ranges, arrival spacing, surprise contact, and competing force strength?
- Do current observations support a curriculum deficiency, insufficient policy inputs/actions, optimizer limitations, or an unresolved execution issue? Separate measured facts from hypotheses.
- Propose a small next experiment with a common baseline, bounded budget, participation/spacing/witness checks, and a new reserved evaluation set. Explain what result would make a day-scale campaign worthwhile. Do not implement the proposal.

Preserve existing mission definitions, real unit statistics, casualty constraints, runtime defaults and negative results. The goal is to identify useful learning headroom, not to widen goals until more policies appear successful.
