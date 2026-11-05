# ACH-1143 Opening integration review

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Fresh integration review delivered; all actionable D1-D4 dispositions are present in current source. Eligible-node filtering precedes take8; disabled feature returns before foreign-side validation; lapsed unsubmitted mex retires promptly; only precise owned placement rejection cools a node. Historical defect text is retained review history.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: READY. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

Read-only source review of root ACH-1136 plus Claude1137/1138 integration. Write ONLY NEW ACH-1143-report.md. Read design-docs/ACH-Contested-Opening-Plan.md, opening/{expansion_runner,expansion_visibility,expansion_knowledge,risk_runner,adaptive_runner,economy,runner}.rs and new expansion tests. Review observed-node authority, TTL/cooldown/own-loss ordering, fresh contact conflict preservation, border/sensor/terrain semantics, legal input equivalence, commander reserve binding/latch and default-off compatibility. Report concrete defects with small triggering examples and exact locations, not speculative redesigns. Current source is being integrated; record hashes of reviewed files, distinguish fixes made meanwhile. Do not edit product files, run Cargo/native/Worlds or modify training. Root owns final tests and physical evidence. Fresh review is wanted after handoff, no prior review context assumed.

User explicitly requests aggressive independent delegation until at least02:00 Pacific October29. Keep index row concise, post early ownership/API note, preserve concurrent board edits. No git commits or frozen-history edits.

## Root changes during review

Root observed RED and fixed two host regressions in expansion_runner: current enemy occupation must be ingested AFTER reconciling own extractor loss; a border node whose full64-unit prototype observation plot is out of map is withheld rather than aborting all economic work. Added own_extractor_loss_does_not_erase_a_current_enemy_occupation and border_node_with_unobservable_full_plot_does_not_abort_other_work; rerunning focused tests. Please read current source for those, no need report them as still unfixed. Root will freeze initial binary after this+1142 green.

## Root disposition after review

D1 delegated1152 for eligible-node filtering before8nearest; D2/D4 delegated1153 for exactcoarsePlacementRejected evidence and strictdefaultoff return; D3 reproduced with a failing test and fixed inadaptive_runner: an unsubmitted mex whose vacancy lapses is retired promptly, without native command/spend or invented lostsite cooldown, so other economic classes can proceed. A new teacher/investment host hook has since landed and is being separately tested; old1136frozenbinary/replays remain unchanged. New core18/PPO13 tests pass in actualCargo, not only scratchverification. No promotion of knowledgepolicy: ridgebetter, opencombatworse in finite matched cases.
