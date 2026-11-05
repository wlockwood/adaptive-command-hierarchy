# ACH-1196 Stop pending launches promptly on low disk

Status: DONE. Root reviewed November 2, 2026; historical notes follow.

Implement the actual remaining ACH-1023 F1 only. Read runs/ach-1195/review-operations-scale.md T1, task1023 and tools/run-safe-campaign.py existing pending-folder branch. Existing folder/no receipt currently ignores low disk until deadline. Reproduce with fake clocks/processes/free-space and make it fail closed immediately while preserving unresolved launch evidence and stopping only owned children. Own tools/run-safe-campaign.py, its focused tests and narrow docs/BOUNDED-TRAINING.md F3 caveat. Preserve already-accepted Low F3, F2 replay/publication logic, cutoff and original evidence. No Rust, Cargo, World/native, training, actual low-disk actions or old ledger use. Post exact claim before edit; meaningful RED/GREEN and focused Python suite. Parent1023 remains review until root integrates.

## Claude claim (2026-11-02)

Status: REPRODUCING. Exact claim: `tools/run-safe-campaign.py`, its focused tests (existing safe-campaign test file plus NEW cases), and the F3 caveat paragraph of `docs/BOUNDED-TRAINING.md`. Fake clocks/processes/free space only; no Rust, Cargo, World/native, training or ledger use. Queue after this: 1198, 1199, 1200, 1197 in that order.

## Claude delivery (2026-11-02): REVIEW

**Reproduction (RED).** With a launched chunk that has a pending folder and no receipt, the controller only compared the wall limit plus grace; free space below `minimum_free_bytes` was ignored until the deadline. The new tests guard `sleep` to fail if the controller waits while the disk is already below the floor; three failed on the previous code (the controller kept polling, and a naive run took about 200 s of wall time because the fake clock advanced to the deadline).

**Change (`tools/run-safe-campaign.py`).** In the pending-folder branch, after the existing receipt reconciliation and after the wall-plus-grace check, `disk_free(root) < minimum_free_bytes` now calls `stop_unreconciled(pending, folder, "low_disk")`. It fails with the distinct reason `unreconciled_launch_low_disk` (exit 1), keeps `pending` and the folder, records the same helper-launch evidence plus `reason`, `available_bytes` and `minimum_free_bytes`, and kills, deletes and relaunches nothing. The existing past-deadline stop keeps its reason and gains only a `reason` field in its evidence.

**Tests (`tools/test_run_safe_campaign.py`, 6 new).** Unresolved launch plus low disk fails immediately with no sleep and no launch, preserving the pending reservation and the helper evidence (pid, files, threshold values); the same without helper evidence still fails closed and keeps the folder; a receipt that is present is reconciled before the disk check (generation 2 reached, then the ordinary `low_disk` stop); a late valid receipt after a low-disk stop is reconciled on resume without relaunching the held folder; healthy disk before the deadline still waits; the wall-plus-grace stop keeps `unreconciled_launch_past_deadline`. Suites run (all fake clocks, processes and free space): `python -B -m unittest test_run_safe_campaign` 25 OK (4.4 s; the whole file used to need about 200 s only because of the waiting behaviour now fixed), `python -B test_prepare_safe_campaign.py` 5 OK, `python -B test_watch_safe_tempo.py` 30 OK.

**Docs.** One sentence block added to the unreconciled-launch paragraph of `docs/BOUNDED-TRAINING.md`. I did not restate the earlier accepted Low history gap because I could not verify its exact wording; root can add it at integration.

No Rust, Cargo, World/native, training or ledger use; no real low-disk action.


## Root closure November 2

See [review and remaining gates](../../design-docs/ACH-Board-Review-2026-11-02.md). No model is promoted; native benefit/qualification and source correctness remain distinct. Old failures and exhausted contracts are preserved.

Root reviewed the focused pending-folder low-disk change and independently reran25 controller,5 preparation and30 watcher tests:60 passed. The accepted history/checkpoint caveat is now documented. The native safe_tempo integration suite was not run.
