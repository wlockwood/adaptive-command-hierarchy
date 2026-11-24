# ACH-1313: Integrate teacher refill configuration and decision bounds

Status: DONE. Owner: Claude board_1313. Priority: P1.

## Root review, November 18

Accepted in live Host validation with ACH-1306/1314. Tests cover Teacher eligibility, unsafe configurations, omission/default parity, cap bounds and capture interactions. All 54 refill tests passed; no native attempt.

Blocking dependency: none for review; the optional test patch needs ACH-1306's patch applied first.

Delivered 2026-11-17 (see [report](ACH-1313-report.md)): independent review of the ACH-1306 config/validation
hunks (Set A), which meet every requirement on this page with no defect found, so no behaviour correction was
made. Added the optional test-only patch [ACH-1313-host.patch](ACH-1313-host.patch) (1 file, +63 test lines;
four tests appended to the file ACH-1306 creates: a learned policy beside a Teacher is refused, two Teacher sides
are both metered, a periodic bound alone over 256 with an allowance is refused, and wire values `-1`, `1.5`,
`"8"`, `true` fail to parse while `null` reads as absent). Coordinator re-ran `sh runs/ach-1313/run_verify.sh`
(plain `rustc --test` on the module plus 10 validation-logic tests: 23 passed, 0 failed) and
`sh runs/ach-1313/run_mutations.sh` (mutants fail the tests; the tail showed four, the worker reports 7 of 7).
NOT run: Cargo, Native. The four added tests and ACH-1306 Sets A/B/C are uncompiled; the validation extract is a
hand transcription of `OpeningConfig::validate` so Root's real compile is still required; serde behaviour is
established by reading only. Recommended answers to ACH-1306's open questions (Root decides): keep an allowance
without `event_driven_refill` a hard error; allow a Teacher with a non-None `model` (the Teacher branch never
draws the RNG); a side without an investment policy stays unmetered and is therefore NOT bounded by the
allowance (state this in the capture-bound delta; give both sides a Teacher policy to bound both); keep zero and
>= 256 refused; keep the `ach-train/src/opening_evidence.rs:208` rejection (its fixed-interval learned-trace
validator cannot accept off-cadence decisions; `tools/opening_pilot_executor.py:168` and
`tools/prepare-investment-opportunities.py:77` keep the same refusal). Pre-existing, left alone: the refill-off
expression `max_ticks / interval + 1 > 256` can overflow-panic in a debug build for `max_ticks = u64::MAX` and
interval 1. Next action: Root applies ACH-1306 then optionally this patch, and runs only the named filters
`refill_allowance_`, `refill_budget_`, `refill_wake_`, `investment_scope_`, `investment_refill_budget::`,
`completed_history`.

Next action: claim this ticket and prepare a small integration patch for the
configuration and validation portion of [ACH-1306](ACH-1306-budgeted-investment-refill.md).
The existing standalone budget module is delivered. A Host patch now exists at
`agent-board/ACH-1306-host-integration.patch`; review its configuration and
validation portions before preparing any correction, avoiding duplicate work.

Claim only new files `agent-board/ACH-1313-host.patch`,
`agent-board/ACH-1313-report.md`, and independent scratch paths. Inspect current
canonical sources and record their hashes; do not edit shared Host files. Add an
optional finite teacher-only allowance, preserving missing-field/default-off
serialization and learned-policy refusal. Check periodic upper bound plus extra
allowance using checked arithmetic against the existing 256-decision ceiling.
Use the existing budget module; do not increase the ceiling or relax guards.
Provide focused portable validation/serialization tests or a complete patch
with exact test commands, including zero, overflow, excessive bounds, existing
defaults and learned policy. Root will reconcile this patch with ACH-1314.

No native episodes, training, Cargo, frozen artifact edits or promotion. This
work supports ACH-1271 and blocked parents ACH-1240/1241; it does not establish
a paid opportunity or release either parent.
