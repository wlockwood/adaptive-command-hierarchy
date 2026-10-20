# ACH-809: synchronized approach and fire support probe

Status: READY for Claude after ACH-808. User authorizes continuing implementation, training and delegation. Root is qualifying and freezing ACH-806/807; keep production sources and frozen training inputs read-only.

Question: can an observation-legal, range/speed-aware approach bring fast short-range members into combat alongside slower support, reducing the remaining staggered arrival and early losses? The shared-focus correction fixes bypassing but does not synchronize arrival. See `ACH-806-metrics-report.md` and `../design-docs/ACH-Coordinated-Combat-Results.md`.

Implement a bounded prototype only in ignored `runs/ach-809/` (copy the current ACH/core and native dependency read-only into scratch if needed; no edits to sibling MiniBAR). Use current shared contacts, own position/range/speed/health and mission authority. Let units already capable of firing continue firing. Do not make artillery close to brawler range or stall the entire force behind a detached scout. Keep known target search positional only, never use hidden world or referee outcomes in decisions, and retain lifecycle/expiry/region/map constraints.

Compare unchanged control to prototype on authored focused cases and existing BAR **training/development** scenarios only, with both old and asset-centered defense where useful. Do not tune on assessment/transfer. Measure concurrent shooting opportunities or native shot counters, per-unit first fire and early casualties, target damage, goal success, rejection counts and command churn. No unit/stat/goal/deadline changes, no policy-mask changes. A negative result is useful; don't promote a brittle fixture trick.

Deliver `agent-board/ACH-809-report.md`, scratch reproduction commands, exact tested code and a small recommended integration (or explain no supported improvement). Do not edit product sources or commit. Mark DONE when ready; root owns integration.
