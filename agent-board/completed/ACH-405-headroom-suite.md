# ACH-405: S1 headroom development suite

Status: DONE, Codex. Base checkpoint: `bfd789c`. Core policy handed off by Claude in ACH-404; coordinator review correction integrated. [Results and remaining S1 limits](../../design-docs/ACH-S1-Headroom-Results.md).

Build a separate, reproducible development suite under `examples/selection-development/`, using explicit synthetic catalog/map files under a subdirectory so the existing top-level comparison loader finds only scenarios. Cover range disadvantage/advantage, mixed ranges, force ratio, obstructed terrain and seed-sensitive weapons, with opposing missions. Preserve the original 13 scenarios and MiniBAR/formation execution semantics. These are development families, not held-out qualification.

Integrate `tactical` into CLI and matched comparisons alongside the original six selectors. Keep fixed-mode diagnostics restricted to actual fixed controls; report pairings against the legacy heuristic transparently. Add end-to-end scenario and report regressions, qualify seed variation and compare both learner sides. Record actual gains and regressions; do not tune scenario names or thresholds to manufacture success.

Codex owns runner integration, fixture catalog/map/scenarios, integration tests, README/TODO and results/receipts. Claude owns only the core paths listed in ACH-404. A small independent review can inspect suite coverage and a single fresh final review can inspect integration once ready.

Completion: validated runnable suite, candidate comparison with reproducible identities, explicit evidence of stochastic seed effects (or a clear unresolved limitation), no engine rejection, results that identify remaining S1 gaps. Do not start optimization or the deferred ACH-410 worker pool.
