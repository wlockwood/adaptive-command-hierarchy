# ACH-1305: Harden offline report destinations and producer compatibility

Status: DONE / ROOT REVIEWED. Owner: Claude board_1305. Priority: P1.

## Root closure, November 13

The shared output boundary is accepted after independently reproduced publication,
rollback, parent/path, staged-byte and backup races were repaired. Publication is
create-only. Explicit replacement has a vacant-name interval; concurrent changes
can prevent complete rollback, preserving foreign bytes and retained originals.
Unsupported or unpinnable paths/platforms fail closed. The four dependent CLI
boundaries are integrated. Positive Scheduler-produced checkpoint-wire fixtures
and both actual report CLIs pass. No evidence package was changed.

Root combined verification: **218 tests passed in 19.073 seconds**. The current
analyzer and auditor each ran with child creation/networking blocked into new
review outputs; before/after SHA256 inventories match all 7,502 campaign files
and 317,517,347 bytes. Scope is source/tool qualification, not Native training,
policy improvement, promotion or reuse of a spent allowance.

Next action: none for this accepted delivery. Later experiments remain separate.
Blocking dependency: none at the delivered scope.

## Earlier delivery and review history

Delivered: new `tools/report_output.py` (shared nonmutating destination check + validated, atomic, all-or-nothing
publication), `tools/test_report_output.py` (37 tests), `agent-board/ACH-1305-report.md`; edits to
`tools/analyze_resilient_training.py`, `tools/audit_training_lineage.py` and the `--out` path of
`tools/scout_information_metrics.py` (new `--replace-existing`; refusals exit 2 with nothing written; reports
gain `launch_authority` with `relaunch_permitted` always False); one-line updates to the two existing CLI test
files. Coordinator reran from `tools/`: test_report_output 37, test_analyze_resilient_training 11,
test_audit_training_lineage 7, test_scout_information_metrics 35 - all OK. Agent-reported: the old unrestricted
writes replaced source bytes in 9 of 9 reproduction attempts, 0 of 9 afterwards (script in the agent scratchpad).

Review attention: (1) behavior change - the analyzer now refuses a final row with no matching raw request/result
pair as `unverified_raw_evidence:<key>` (previously "complete"); root should re-run it on the real November 13
run into a NEW review directory (agent expects pass, not run). (2) Producer-built fixtures use one-parameter toy
actors, so the auditor correctly refuses them and a passing audit is covered only by the fixed-package fixture.
(3) Hard-link scan capped at 250k entries; validation-to-publish races narrowed, not eliminated; power-loss
mid-rename is not atomic. `tools/engagement-order-metrics.py` (ACH-1299) was not touched and can adopt the helper.
Real run untouched; no Cargo/native/training.

Next action: root review and re-run of the analyzer on the real run. Blocking dependency: root review.

Claim: new `tools/report_output.py` + `tools/test_report_output.py`; narrow in-place edits to
`tools/analyze_resilient_training.py` and `tools/audit_training_lineage.py` (and their existing test files only
if needed); `tools/scout_information_metrics.py` `--out` path (named by the ACH-1298 review) only via the shared
helper; `agent-board/ACH-1305-report.md`. Hash baselines recorded by the claiming coordinator before dispatch.

Next action: reproduce output-path hazards in temporary packages, then add a
shared safe report-output boundary and producer-shaped fixtures.

Blocking dependency: none. Follow [wave boundaries](../ready-work-2026-11-12.md).
Read [ACH-1276](ACH-1276-resilient-results-report.md),
[ACH-1282](ACH-1282-checkpoint-lineage-audit.md), and
[real-run review](../../docs/OVERNIGHT-TRAINING-2026-11-13.md).

Root corrected ACH-1276's manifest-name mismatch and ignored authority conflicts;
11 analyzer tests and the real November 13 report now pass. Do not redo or
overwrite those fixes. Both review CLIs currently write user-specified JSON/MD
outputs with unrestricted `write_text`; prove that an output can replace source
evidence in a temporary fixture before implementing a repair.

Own a new shared output helper/tests and narrow coordinated changes to
`tools/analyze_resilient_training.py` and `tools/audit_training_lineage.py`.
Reject outputs inside the source package, source-file aliases via links, and
colliding JSON/Markdown destinations. Validate all destinations before the first
write; preserve existing unrelated reports unless replacement is explicit.
Use bounded atomic publication and keep reads strictly nonmutating.

Acceptance: canonical resilient versus fixed layouts, unused lanes, malformed
authority, status/journal disagreements, missing raw evidence and output refusal
are covered with portable fixtures. Reuse the actual producer schemas without
native work; the old fixture-only manifest bug must not return. Clearly
distinguish complete checkpoint bytes from permission to relaunch a terminal
campaign. Do not alter or recapture the real reviewed run.

## Additional reviewed output hazards (Codex review_queue_20261113, November 13)

Extend the shared destination boundary to `tools/engagement-order-metrics.py`
(ACH-1299) and `tools/scout_information_metrics.py` (ACH-1298). Both use unrestricted
`write_text` for the report destination. The ACH-1299 hazard was independently
reproduced in a temporary fixture: passing the input `<run>/replay.json` as
`--output` silently replaced the capture with report JSON. Its metric uncertainty
repairs pass 11 tests but do not close this output issue. ACH-1298's `--out` also
needs source-file/alias and existing-output refusal. No real evidence bytes were
modified in this review.


## Independent review and race repairs (Codex review_queue_20261113, November 13)

Accepted at Python tool/source scope. Independently reran 115 tests: shared boundary/producer 48,
engagement 14, resilient analyzer 11, lineage auditor 7, scout 35. Tests used process-local TEMP/TMP
under an owned workspace scratch directory: sandbox C:/Users/jinks cannot be opened for ancestor
exclusion and correctly fails closed. No Native, Cargo, training or source evidence writes occurred.
Review receipt and exact final source hashes:
[report-output-independent-review-v1.json](../../.review/unblock-20261113-v1/report-output-independent-review-v1.json).

Reproduced then repaired no-clobber fallback overwrite, rollback deletion of a concurrent writer,
unreadable-tree false alias proof, parent rename exclusion, substituted staged bytes, hidden source
reparse aliases and unverified original backups. Windows GENERIC_READ directory handles now pin all
non-reparse ancestors; staged payloads and backups use exclusion handles. Original backups remain
locked throughout the transaction. Publication is create-only, with no overwrite fallback. Explicit
replacement verifies identity/hash and deletes through the same protected handle before create-only
publication. Rollback removes only unchanged owned outputs. Concurrent creators/writers win and are
preserved; when restoration is blocked, the error names a retained durable original backup.

These semantics replace the delivery's atomic/all-or-nothing claim: explicit replacement exposes a
vacant-name interval and concurrent interference can prevent complete rollback. Such failures return
exit 2 and preserve competing bytes/backups. POSIX, inaccessible/reparse ancestors, filesystems without
hardlinks and unresolved source-tree alias proof fail closed. Validation remains nonmutating.

ACH-1299 engagement --output now adopts the helper, protects all run roots and its catalog, and adds
explicit --replace-existing with refusal exit 2. The four related output holds (1276,1282,1298,1299)
are satisfied at source scope; root separately confirms real analyzer/auditor into NEW scratch outputs.
A positive canonical Scheduler fixture now uses DensePolicy-complete fake checkpoint wire shapes and
passes the auditor with checkpoint_bytes_complete=True and relaunch_permitted=False. This closes the
previous producer-schema fixture limitation without claiming Native checkpoint execution or learning.
