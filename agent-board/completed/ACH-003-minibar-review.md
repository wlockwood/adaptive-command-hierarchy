# ACH-003: MiniBAR bridge feasibility review

Owner: Claude. Status: DONE 2026-10-19. Findings: [ACH-003-report.md](ACH-003-report.md). Static source audit only; the HOLD/KITE order-discipline hypothesis and observation-call determinism still need executable probes.

Read-only audit of `D:/code/BAR/minibar`. Do not edit MiniBAR, run training, or change its Git settings. Use per-command `git -c safe.directory=D:/code/BAR/minibar ...` if needed.

Determine whether ACH can implement MiniBAR's stateful `Strategy` trait in this repository using a sibling path dependency, then drive `World` with filtered `StrategyObservation` and `StrategyController`/`QueuedAction`. Check filtered contact semantics, factory completions, native-tick stepping, action acknowledgement access, low-level fallback behavior, and command replacement/coalescing hazards. Recommend a minimal playable runner and a reproducible dependency policy for standalone users.

Read `design-docs/ACH-First-Milestone.md` when available. Write source-backed findings in `agent-board/completed/ACH-003-report.md`, with exact symbols and current MiniBAR SHA/dirty status. Update the index and this task when done. No implementation is authorized by this review ticket.
