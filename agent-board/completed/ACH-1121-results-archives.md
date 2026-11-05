# ACH-1121: archive old result files

Status: COMPLETE / VERIFIED. Owner: Codex. User explicitly requests NanaZip archives for results older than two days, followed by removal of uncompressed originals.

Scope: generated result files under `runs/`, last modified before October 24, 2026 13:22:15 Pacific (48-hour cutoff). Preserve source-controlled files, nested working checkouts, build caches, reparse points, recent results and inputs still bound by retained launchers/configurations. Source snapshots inside retired non-Git experiment outputs are part of the restorable evidence.

Inventory/plan/script/archives/manifests/verification receipts live under `runs/archive-results-2026-10-26/`. NanaZip is installed as a packaged app and requires execution outside the restricted sandbox; its read-only help/package discovery succeeded via approved escalation.

Before deletion: archive explicit file lists, require NanaZip integrity test, list exact members, stream-decompress every member and compare its SHA256 and length against the source manifest. Reopen each original denying concurrent writers, verify canonical handle path, size/mtime/hash, then delete only that verified file. Changed/locked files remain with an explicit receipt. Remove empty directories only after confinement checks. No native/build/training processes will be stopped.

Results: **375 NanaZip `.7z` archives**, **85,417 backed-up files**, **48,862,735,696 logical source bytes (45.507 GiB)** into **1,228,002,681 archive bytes (1.144 GiB)**. Removed **85,276 original result files**. Retained/restored 141 source/dependency files (about 5 MiB) required by preserved junctions; their backups also remain in the archives. Cutoff was October 24 at 13:22:15 Pacific, not a moving cutoff.

Final read-only audit rehashed every archive, found zero changed archives, zero remaining selected result originals and zero missing unselected files. All 13 build roots and 10 reparse entries remain; all link targets are available. The original final audit caught two source dependency target folders included in the archive selection; restored both from their verified archives and checked all 141 original hashes before the successful repeat audit. Plan preparation now protects resolved targets of retained reparse points too.

Independent review corrected two deletion races before the first original was removed: deletion targets the verified Windows handle with DELETE access while denying concurrent renames/writes, and final canonical paths are compared independently against the authorized root/expected path. Real NanaZip self-tests covered Unicode/empty files, corrupt hash rejection, read-only deletion and attempted concurrent rename. No build/native/training processes were stopped.

Drive D free space at the successful final audit was **30,849,425,408 bytes (28.73 GiB)**, versus **12,213,563,392 bytes (11.37 GiB)** when execution began. This measured change can include concurrent activity; source sizes are logical because many originals were NTFS-compressed already. Both current hybrid and prior long-run readiness checks still pass, with zero active trainers.

Artifacts: `runs/archive-results-2026-10-26/README.md`, `index.csv`, `final-verification.json`, `retained-dependencies.json`, per-archive manifests and receipts. Restore example from the repository root: `NanaZipC.exe x runs/archive-results-2026-10-26/archives/ach-855.7z -oruns -aos` (skip existing files). No Git commit or memory update requested/performed.
