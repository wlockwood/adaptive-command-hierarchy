# ACH-1102: disk cleanup

Status: COMPLETE / VERIFIED. Owner: Codex. User requested reclaiming space on October 25, 2026.

The initial inventory found about 132.1 GiB in this checkout, including 29.4 GiB in root `target/` and 102.7 GiB in `runs/`; drive D had about 16.7 GiB free.

Scope: remove retired Cargo output profiles last modified more than 48 hours ago, and transparently compress older large text artifacts on NTFS. Preserve source, cloned workspaces, reports, replays, models, frozen executables, campaign contracts and failed-attempt evidence. Compression retains original filenames and bytes. No source/build/native or training work is part of this cleanup.

Keep `runs/ach-809/target`, root `target/debug` and `target/release`, recent build/test outputs, all open-task run artifacts and overnight/continuation campaign directories untouched. Other agents may continue using those paths. Retired build-profile deletions must remain within this workspace, contain no reparse points or tracked files, and pass a fresh age/content check before removal.

Detailed inventory, exact deletion/compression targets, hashes and receipts: `runs/cleanup-2026-10-25/`. Verify every compressed file's content hash and measure drive free space after cleanup. Leave current training recovery and runtime ownership with their existing tasks.

## Results

Cleanup completed October 25, 2026. Free space on D increased from **16.710 GiB to 67.338 GiB**, a measured net gain of **50.628 GiB**. Drive-wide changes can also reflect concurrent activity; detailed file and allocation receipts are retained separately.

- Removed 43 retired Cargo output profiles: 60,044 generated files and 27.695 GiB of logical build output. All paths were checked within this workspace, with no tracked files, reparse points or new activity in their trees. Every planned removal was confirmed.
- Transparently compressed 4,750 older text artifacts representing 45.639 GiB of logical data. All original paths, content hashes, lengths and modification timestamps were retained. No archived evidence was deleted or renamed.
- `compact.exe` aborted three batches when it encountered Windows path-length limits, leaving 54 files uncompressed. Native `FSCTL_SET_COMPRESSION` with extended paths completed those files; all were hash-verified again. No compression errors remain unresolved.
- Rechecked 508 protected campaign/model hashes and preserved all 11 original reparse points. Shared/recent caches, campaign directories, frozen executables/contracts and failed-attempt evidence remain intact. No build, native run, training restart or process termination was performed.

Machine-readable final verification and full inventory/deletion/compression receipts are under `runs/cleanup-2026-10-25/`. In particular, `final-verification.json` records measured free space and checks; `compression-before.jsonl`, `compression-after.jsonl` and `compression-retry-receipt.json` retain all content-verification records.

The largest retained build cache is `runs/ach-809/target` (about 41.9 GiB logical at inventory time). Continue using the shared cache for active development; creating more isolated caches will regrow disk usage. The three retained build roots and current campaign artifacts were deliberately excluded from cleanup.
