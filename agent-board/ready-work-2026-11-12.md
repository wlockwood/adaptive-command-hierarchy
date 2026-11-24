# Work that can proceed without training results

Created November 12, 2026, at the user's request. The 28 tasks ACH-1275 through
ACH-1302 are independently claimable. They expand the upper layers and improve
training/review infrastructure without waiting for optimizer outcomes. This
document defines their common execution boundary; individual pages define scope.

## Claim and source ownership

- Claim a READY row before editing. Leave other existing assignments intact.
- Claude, Gemini or Codex workers may take these tasks; unclaimed means no agent
  owns it. Use a distinct provider/worker name and verify the published claim
  before editing source. Re-read the index before writing; preserve other claims.
- One owner per named file. Different files in the same subsystem can proceed in
  parallel. Announce edits to shared entry points before making them.
- Use the additional capacity across work groups rather than assigning several
  implementers to one shared entry point. Independent peer review is useful
  while an integration window is occupied; record who reviewed each delivery.
- Root coordinates `lib.rs`, Cargo manifests, shared CLI/runtime/viewer entry
  points, and integration. Supply a narrow integration patch when those paths
  are reserved; independent modules and portable fixtures can proceed meanwhile.
- Read [coordination](completed/ACH-1217-parallel-root-coordination.md), but distinguish
  dated historical windows from current owners and actual lock receipts.
- Use the existing owner-matched Cargo lock protocol. Do not start simultaneous
  workspace builds, steal locks, switch branches, stage, commit or push.

## Live campaign and evidence boundary

- No task here needs a training outcome, native episode, calibration, replay
  recapture, optimizer run, promotion decision, or new simulation allowance.
- Source changes target future packages. Do not modify running/frozen helpers,
  profiles, manifests, policy bytes, checkpoints, ledgers, or historical evidence.
- Do not pause/stop/restart a real campaign, suspend an external PID, migrate
  files, or compact real runs as part of these tasks. Explicit control features
  are tested with owned disposable Python workers and synthetic campaigns only.
- Use [storage routing](../tools/ach_data_paths.py); the checkout is on D: and
  configured data is on E:. Do not hardcode either drive in portable tests.
- Development fixtures are authored or generated independently of held-out
  outcomes. No outcome-guided curation, hidden-world policy inputs, or threshold
  reductions to make a gate pass.
- Pure geometry/accounting/API tests and fake workers are permitted. Tests must
  run from source-controlled fixtures and temporary folders, without ignored
  historical runs. Any unavoidable native test belongs in a separately proposed
  finite follow-up and does not block this task's stated source deliverable.

## Priorities and delivery

P1 is the first pickup queue; P2 is valuable parallel work, not blocked work.
Each ticket's next action can start now. Related tickets are context, not
prerequisites unless a new concrete dependency is discovered and recorded.

Deliver a concise report with changed paths, exact validation, limitations and
integration instructions. Use REVIEW when work awaits root acceptance or wiring;
never describe source tests as tactical qualification, model improvement, or
permission to start training. Keep the old blocked parents open until their
actual dependencies are resolved. This wave does not reset them.

## Work groups

| Group | Tasks |
| --- | --- |
| Campaign operation, analysis and recovery | ACH-1275–ACH-1282 |
| Board and archive tooling | ACH-1283–ACH-1284 |
| Replay and human feedback | ACH-1285–ACH-1288 |
| Architecture, Operations and Quartermaster | ACH-1289–ACH-1295 |
| Evaluation preparation and tactical diagnostics | ACH-1296–ACH-1302 |

The architectural references are [Hierarchical Brains V2](../design-docs/Hierarchical-Brains-v2.md)
and [Training Workflow V2](../design-docs/AI-Training-Workflow-v2.md). Practical
priorities are upper-layer decision quality, resource/command ownership,
time-to-useful-effect, honest observation, and clear human review.
