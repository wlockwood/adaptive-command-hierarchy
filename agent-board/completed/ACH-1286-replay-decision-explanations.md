# ACH-1286: Explain why replay units received or ignored an order

Status: DONE. Owner: Claude board_1286. Priority: P1.

## Root review, November 18

Accepted in the live inspector. The Why this order? panel distinguishes recorded, inferred and unavailable evidence and shows the native proposal and tick when present. Browser smoke and runner embedding checks pass. Missing telemetry remains explicitly unavailable.

Claim (new files only): `crates/ach-runner/viewer/explanations.js`, `crates/ach-runner/viewer/explanations.test.js`, fixtures under `crates/ach-runner/viewer/fixtures/explanations/`, `agent-board/ACH-1286-report.md`, `agent-board/ACH-1286-viewer-hook.patch` (patch only).

Next action: map existing decision/proposal/ACK fields to a pure explanation
model and cover common refusal/lifecycle states with fixtures.

Blocking dependency: none. Awaiting Root review and viewer-hook integration.

Delivered 2026-11-16 (see [report](ACH-1286-report.md)): `explanations.js`, `explanations.test.js`, four fixtures
under `viewer/fixtures/explanations/`, and the unapplied [viewer hook patch](ACH-1286-viewer-hook.patch).
Coordinator reran `node --test crates/ach-runner/viewer/explanations.test.js`: 21 of 21 pass, and
`git apply --check` on the hook patch exits 0 against the current tree. Not run: Cargo (the Rust
`include_str!` hook in `viewer_payload.rs` is uncompiled), any browser/DOM render of the new card.
Limits: the trace has no per-proposal suppression, scheduler rejection records, aim or physical-stop
observation, so those show as unavailable/inferred; range/arc causes are keyword labels over free-form
adapter text. The patch is based on app.js f16ab7e, style.css 00a3ac7, viewer_payload.rs 03a5f5f (CRLF
files); regenerate it if Root edits those first.
Next action: Root applies the hook, compiles with Cargo and checks the card in a browser. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [viewer model](../../crates/ach-runner/viewer/model.js),
[scheduler](../../crates/ach-core/src/scheduler.rs), and
[runtime trace](../../crates/ach-core/src/runtime/step.rs). Own a new viewer
explanation module and tests. No runtime trace/schema changes are authorized;
missing data must remain explicitly unavailable. Deliver app hooks separately.

Connect mission/owner to proposed plan, final issued command, suppression,
adapter ACK/rejection and the latest executing order. Explain known causes such
as formation wait, shared target, unknown contact, range/arc refusal, delivery
gate, stale revision and stopped movement. Never infer “took cover” or “did not
fire” from an arrow alone; launch evidence, damage and aim are distinct.

Acceptance: reordered/delayed ACKs, off-cadence decisions, missing records,
multiple platoons and replaced commands yield consistent explanations. The
viewer distinguishes a recorded reason from an inferred association and shows
native ticks. New module fixtures require no historical run or training result.

Viewer patch composition (coordinator-verified 2026-11-16 on scratch copies): the hook patch applies after each of the ACH-1285 and ACH-1288 patches individually, but those two conflict with each other at `app.js:8`; Root should check all three together.
