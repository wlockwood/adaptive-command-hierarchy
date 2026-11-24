# ACH-1284 report: archive transaction contract, diagnostics and recovery

Worker: Claude board_1284. Status: delivered for root acceptance (REVIEW). Temporary boards only; no
real `agent-board/completed` archive was read, packed, compacted or repaired.

## Changed paths

- `tools/board_archives.py` (edited in place, baseline sha256 prefix `2a2d0f4b3a6cac65`; public API kept).
- `tools/test_board_archives_recovery.py` (new, 36 tests).
- `agent-board/ACH-1284-report.md` (this file).

## Transaction contract

- `transaction(timeout=None)` is reentrant per manager and records `{schema, token, pid, host, created}` in
  `.archive.lock`. The creating handle stays open for the whole transaction, so "a live process still has the
  file open" is observable (Windows share modes).
- `pack`, `compact`, `restore`, `verify`, `write_inventories` and `recover` take the transaction themselves.
  The CLI (which also wraps them) and any outer library block therefore never deadlock. The private
  `_pack/_compact/_restore` refuse to run unlocked.
- A second manager or another thread gets `ArchiveBusy` (a `FileExistsError` subclass, so the old contract
  holds) at once, or after the optional wait (`timeout=` / `BoardArchives(lock_timeout=)` / `--lock-timeout`).
  A second manager in the same thread fails immediately even with a timeout, because waiting would deadlock.
- Release retries a bounded 10 s on sharing violations (a contender reading the lock) and never unlinks a
  successor's lock (file identity check). The owner is read only when giving up, not on every poll.
- CLI: `ArchiveBusy` exits 3 with `archive busy: ...` on stderr; `ValueError` exits 2 with `error: ...`.

## Diagnostics (`inspect`, read-only, no lock; CLI `inspect [--no-integrity]`, exit 1 if action needed)

`lock-held`, `stale-lock`, `ambiguous-lock`, `abandoned-pending-archive` (state duplicate / complete /
incomplete / unchecked / unreadable), `unpublished-archive`, `unknown-archive`, `old-catalog` (unreadable or
unsupported catalog, unpublished archives, stale inventories), `catalog-unreadable`,
`catalog-schema-unsupported`, `catalog-archive-missing/changed/unsafe`, `stale-inventory`,
`missing-inventory`, `leftover-workspace`, `catalog-temp-fragment`. Unreferenced archives get a 7z list and
test only (no extraction); a test asserts the board snapshot is identical before and after.

## Recovery (`recover(actions, ...)`; CLI `recover --action NAME` repeatable or `all`)

Every action reports `performed` and `refused` (with reasons); nothing is raised for a refusal and a rerun is a no-op.

| Action | Proof required before acting |
| --- | --- |
| `clear-stale-lock` | Lock reopened with delete access and no write sharing (no live owner, whatever the recorded pid says); same host. A running recorded pid, a legacy pid-only lock, or unreadable content additionally needs `--confirm-lock-sha256` equal to the lock's digest; a running legacy pid or foreign host is never cleared. Windows only. |
| `remove-redundant-pending` | Pending archive is byte-identical (size and SHA-256) to another archive; deleted through the same locked handle. |
| `promote-pending` | Pending archive locked against writers, manifest read, full `verify_month` (listing, 7z test, extraction, every payload and manifest hash), generation/name checks, no changed loose file; hard-linked (never overwriting) under its generation name, then pending removed. |
| `discard-pending` | Operator's exact SHA-256 (`--confirm-discard NAME=SHA256`), and the archive fails verification. Excluded from `all`. |
| `adopt-archive` | Whole current generation verifies; the unreferenced `agent-board-YYYY-MM[-digest16].7z` is locked, fully verified, its name matches its manifest digest, it preserves every published member and the historical index, no member lives under another month, and no loose file differs. One candidate per month; several candidates, corruption, wrong name or a changed loose file leave everything untouched. Publishes one atomic catalog (previous generation retired), refreshes the affected inventories, re-verifies. |
| `refresh-inventories` | Whole catalog verifies, then rewrites only inventories that differ from the deterministic rendering. |

Loose completed files are never removed by recovery; unknown destinations are never overwritten.

## Acceptance evidence (all with real 7z on Windows)

- Four separate library clients plus a CLI client serialize or fail with exit 3; threads serialize behind
  the holder with a timeout and fail clearly without one.
- Second-month failure, catalog-publication failure on an existing catalog, and first-generation catalog
  failure each leave the old catalog byte-identical and verifiable; `adopt-archive` then publishes the
  already verified archives, a retried `pack` resumes, `compact` and `restore` still work.
- A killed owner process leaves a provably stale lock that is diagnosed and cleared once, idempotently; a lock
  whose pid is dead but whose file is held open by a live handle is never cleared.

## Validation

See the commands and counts in the delivery message from the worker (run from `tools/`):

```powershell
python -B -m unittest test_board_archives test_board_archives_recovery
```

## Limitations

- Lock clearing and all payload-removing/adopting steps need Windows share locks (as compaction already did);
  elsewhere they are refused with a reason and files are left alone.
- Rewriting a hand-edited generated inventory (`refresh-inventories`) overwrites it, as `pack` already did.
- A recorded pid is advisory only; there is no process-start-time check.
- A lock written on another host (SMB share) is refused, not cleared; remove it manually after investigation.
- Not exercised: the real board archives, other platforms, `board_check.py`, Cargo or native runs.
