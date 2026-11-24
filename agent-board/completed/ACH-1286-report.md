# ACH-1286 report: replay decision explanations

Worker: Claude board_1286 (resumed fresh; the earlier claim had written nothing). Status for root: REVIEW,
awaiting wiring of the hook patch. No runtime trace, schema, Cargo, native, World, training or `runs/` change.

## Delivered paths

| Path | Purpose |
| --- | --- |
| `crates/ach-runner/viewer/explanations.js` | Pure module `globalThis.ACHExplanations` (also `module.exports`). |
| `crates/ach-runner/viewer/explanations.test.js` | 21 plain-`node:test` tests. |
| `crates/ach-runner/viewer/fixtures/explanations/{legacy-lifecycle,reordered-acks,multi-platoon,sparse-missing}.json` | Synthetic fixtures; no historical run or training result. |
| `agent-board/ACH-1286-viewer-hook.patch` | Patch only; not applied. Touches `viewer_payload.rs`, `app.js`, `style.css`. |

`model.js` and every other viewer file are untouched.

## API

- `prepare(data)` indexes `data.decisions` once (legacy single-brain and team records; children are read before the aggregate root so a command is labelled with its platoon; root/child duplicates of commands, ACKs, events and order ACKs are collapsed).
- `explainUnit(prepared, {side, tick, unit, platoon?, limit?}, evidence?)`. `evidence` takes the existing `state.launches[id]` / `state.damage[id]` shapes from `model.js`.
- `explainPlatoons(prepared, {side, tick})` lists simultaneous platoons plus the reserve, built from the same unit explanations.
- `rows(explanation)` gives plain-text display rows `{section, basis, tick, tickLabel, text}`; callers must use `textContent`.
- `classifyReason(text)` and `commandSummary(command)` are exported for reuse.

Every item carries `basis` = `recorded` | `inferred` | `unavailable` and a native-tick label (`tick N`). The module never converts ticks to seconds.

## Mapping of existing trace fields

mission/owner: `ownership[]` (owner, epoch) and `mission` of the platoon's own decision (child decision in team records; unit to platoon via `team.assignments`). Plan: latest `platoon_plan` event for the same mission key `id:revision`; squad row via `squad_owners` bindings (team) or the legacy `owner - 10` numbering (labelled as such). Plans are logged only on text change, so the plan row reports `recordedAt` and `ageTicks`. Command: `issued[]`. ACK: `feedback.commands[]` matched by proposal id, first answer strictly after the issue tick, only answers at or before the viewed tick. Order-level ACKs: `order_acks[]`. Executing order: latest accepted primary command in ISSUE order (ACK order only limits what is known), downgraded to `inferred` when a newer proposal is rejected or unanswered. Suppression: `shared_fire_target.delivery == "suppressed"` and `terrain_refusal.gated` are per-unit recorded; `proposed/issued/suppressed` are aggregate counts, explicitly "unit attribution unavailable".

Known causes emitted (with `basis`): formation_wait (recorded from `approach_held`, plan rationale text, squad `requested != executing`; inferred from plan stage staging/assemble), shared_target, unknown_contact (recorded from plan `target_state` hidden/live_unidentified, blocker `target_not_observed`, rejection `UnknownIdentity`/`InvalidTarget`), range_refusal / arc_refusal (recorded from rejection text or `front_limited`; inferred when only shared-fire distance exceeds range), delivery_gate (recorded suppression or gate; inferred for an unanswered proposal past `valid_until`), stale_revision (recorded from `order_acks` or an ACK reason; inferred when an older-revision command or a missing plan for the new revision), ownership_changed, stopped_movement (recorded from `terrain_refusal` observed_stopped or an accepted stop/cancel order, with the physical stop stated as not observed), destination_redirected (`assault_navigation`), replaced_command, plan_dwell.

Launch evidence, observed HP loss, aim and cover are separate fields. Aim and cover are always `unavailable`. An absent launch increase is worded as "no increase between sampled frames", never as a statement about intent. Nothing in the module output says a unit took cover or did not fire (a test scans every fixture, tick, unit and evidence combination).

## Validation (this checkout, Node v22.18.0)

- `node --test crates/ach-runner/viewer/explanations.test.js` -> 21 tests, 21 pass, 0 fail.
- Mutation check (scratch script, 12 single-line mutations of `explanations.js`, e.g. future ACKs visible, ACK-order executing order, premature ACK accepted, merged channels, un-deduped root ACK, cover wording, bigint ordering, other-side events): initial run left one survivor (side filter); a test was added; final run 12/12 killed.
- Regression sanity: `node --test` on `model.test.js` and `annotations.test.js` -> 68/68 pass (read-only, unaffected).
- Hook patch: `git apply --check agent-board/ACH-1286-viewer-hook.patch` from the repo root exits 0 against the working tree; `node --check` on the patched `app.js` passes. Patch base blobs: app.js `f16ab7e`, style.css `00a3ac7`, viewer_payload.rs `03a5f5f`. `app.js` and `style.css` are CRLF in this checkout and the patch keeps their lines CRLF. Re-generate if those files change before it is applied.
- The Rust hook (`include_str!("../viewer/explanations.js")`) was NOT compiled; no Cargo was run.

## Integration (root)

1. After the viewer entry-point window is free: `git apply agent-board/ACH-1286-viewer-hook.patch`. It embeds `explanations.js` into the page script and adds a "Why this order?" card under the selected owned unit.
2. Build and smoke-check the viewer under the normal Cargo lock protocol; optionally register the new test next to the other viewer tests.

## Limits

- The trace stores no per-proposal suppression or scheduler rejection (`Scheduler.rejected` is not recorded), no adapter-side reason vocabulary beyond free text, no weapon aim, and no physical stop observation. These stay `unavailable` or `inferred` by design; closing them needs a runtime trace change that this task does not authorize.
- Keyword classification of rejection text (range/arc) is a viewer label over the recorded text, reported as `classifiedBy: "keyword"`; the raw reason is always shown.
- `ticks_per_second` is not used. Legacy (non-team) squad binding uses the controller-numbering convention noted in `model.js`.
- Fixtures are synthetic and hand-authored; they say nothing about tactical quality, model improvement or training.
