# ACH-1305 delivery report: offline report destinations (Claude board_1305)

Status: delivered for Root review. No Cargo, native run, training, commit, stage or real-run access. Tests used
temporary directories only; the real E: campaign was neither read nor re-analyzed.

## Reproduction (before any change)

Temporary fixtures; the unrestricted `write_text` in all three CLIs replaced source evidence in 9 of 9 attempts
(sha256 prefixes before to after, same run):

| CLI and destination | Result |
| --- | --- |
| analyzer `--json-out` = `journal.jsonl` | replaced |
| analyzer `--markdown-out` = lane `final/winner.json` | replaced |
| analyzer `--json-out` = `resilient-manifest.json` | replaced |
| analyzer `--json-out` = hard-link alias of `winner.json` | replaced |
| analyzer `--json-out` = symlink to `winner.json` | replaced |
| auditor `--json-out` = `checkpoint.json` | replaced |
| auditor `--markdown-out` = `manifest.json` | replaced |
| auditor `--json-out` = hard-link alias of `checkpoint.json` | replaced |
| scout `--out` = its own `--input` | replaced |

Also reproduced: analyzer `--json-out` and `--markdown-out` naming one file silently kept only the Markdown.
After the change the same script gives exit 2, bytes unchanged, 0 of 9 hazards.

## Changes

- `tools/report_output.py` (new): `check_destinations` (nonmutating validation), `publish_reports` (validate every
  destination, stage same-directory temp files with fsync, re-validate, link/replace into place, roll back on failure),
  `discover_package_sources` (package, lane roots, continuation source root and manifest-pinned files).
  Refuses: inside a source root (through `..`, case, symlinks, junctions); equal to or aliasing a source file
  (symlink, hard link via inode scan of the package, junction); links as destinations; colliding or nested
  destinations; existing files unless `--replace-existing`; directories, non-regular files, ADS or odd names, file
  ancestors; existing files over the 16 MiB report bound (so a big evidence file cannot be "replaced"); oversize reports.
- `analyze_resilient_training.py`, `audit_training_lineage.py`: `--replace-existing`; destinations validated before
  analysis and again before the first write; refusal prints to stderr, writes nothing, exit 2 (distinct from 0/1).
  Added `launch_authority` to both reports (`relaunch_permitted` is always `False`; the auditor's
  `checkpoint_bytes_complete` mirrors `resumable`; the analyzer says it does not assess bytes) plus a Markdown line.
- `scout_information_metrics.py`: only the `--out` path, via the helper; `--input` is a protected file.
- Analyzer behavior change (flag for Root): a journal/summary final row with no matching raw request+result pair is
  now `unverified_raw_evidence:<key>` and refuses the lane. Before, such a lane reported `complete`/trustworthy with an
  empty `result_sha256s`. Root's manifest-name and authority-conflict fixes are untouched. The saved
  `.review/overnight-20261113-v1/analysis.json` shows 64 raw hashes per completed lane, so the real run should still
  pass, but it was not re-run here; Root should re-run it into a new review directory.
- Existing tests: the two CLI tests that rewrote their own report now pass `--replace-existing` (one line each).

## Tests

`tools/test_report_output.py`, 37 tests: boundary matrix (including skip-clean symlink, hard-link and junction cases,
rollback and staging failure); campaigns produced by the real `Scheduler` and checked-in fake native boundary
(canonical resilient, fixed, unused reserve after cutoff, retired lane with activated reserve, malformed manifest,
torn journal, generic manifest name, status/journal disagreement, missing raw evidence, missing checkpoint,
bytes-complete versus relaunch); CLI refusal for every source file, collisions, preserved reports, aliases, scout.
A mutant that restores unrestricted writes fails the CLI tests (8 tests, 46 failures including subtests).

Limitations: the fake native boundary's one-parameter actors are not DensePolicy, so the auditor correctly refuses
the producer-built campaign (asserted); a passing audit is covered only by the fixed-package fixture. Hard-link
detection scans the package only when the destination has multiple links, capped at 250k entries (then refuses).
Link races between validation and publication are narrowed (re-check, exclusive link) not eliminated.
`tools/engagement-order-metrics.py` (ACH-1299) was outside this claim and is unchanged; use
`check_destinations`/`publish_reports` with `protected_files=[<run>/replay.json]`.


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
