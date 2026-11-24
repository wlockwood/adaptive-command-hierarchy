# External ACH Data Store Implementation Plan

> **For agentic workers:** Use focused parallel-agent tasks for independent source ownership, with Root owning migration/cutover and verification. Use test-driven-development and verification-before-completion.

**Goal:** Move all ACH non-code data, including versioned models/examples/test datasets, to `E:\ach` while keeping the main source checkout on D:.

**Architecture:** Native E: storage for new work; intact existing bundles and compatibility links at their former checkout paths. A restartable inventory/copy/hash/cutover journal preserves original bytes, link targets and metadata. New E: launch profiles replace path-bound old profiles.

**Tech Stack:** Python standard library, Windows NTFS compression/junctions/symbolic links, Robocopy, local Cargo configuration.

**Spec:** `docs/ACH-DATA-STORAGE-AUDIT-2026-11-12.md`, amended by the user's explicit decisions: all non-code data including versioned models/example datasets move; code and Git remain in the checkout. User delegated the remaining migration choices; no further design-approval round is needed.

## Global constraints

- Preserve frozen file contents, spent budgets, ledgers and evidence. Do not rewrite historical manifests/checkpoints. Do not run native training as part of migration.
- Primary Rust/Python/Cargo code, `.git`, authored project docs and source-editing control state remain D:. Self-contained datasets/experiment bundles keep their accompanying READMEs/helper scripts together on E:.
- Source-controlled assets remain readable at existing paths; verify Git sees their original contents rather than staged/deleted replacements.
- Never follow existing reparse points into MiniBAR or another workspace during copying/deletion.
- Root must verify absolute paths and scope before every recursive source removal/move. Copy and verify before source retirement; preserve changed/locked data rather than forcing deletion.
- Retain destination training headroom. Existing estimated allocation exceeds E: capacity; enable transparent NTFS compression and test it before bulk transfer. No `robocopy /MOVE`, `/MIR`, or unverified deletion.
- Do not terminate other processes. Wait for relevant Cargo/controller locks before cutover.
- No unrelated checkout edits are staged or committed.

## Layout

- `E:\ach\runs`: complete existing and future research/training bundles.
- `E:\ach\profiles`: new native E: launch packages; old embedded profiles stay inside their original bundles.
- `E:\ach\models`: all existing versioned and generated models.
- `E:\ach\inputs\examples`, `inputs\fixtures`, `inputs\experiments`, `inputs\qualification`: source-controlled datasets and experimental inputs/evidence.
- `E:\ach\builds`: future frozen binaries/source/build receipts.
- `E:\ach\history`: formal campaign and board archive payloads.
- `E:\ach\cache\cargo\ach\target`: existing root target and future workspace Cargo outputs. Preserve inherited diagnostic files; this migration does not declare them disposable.
- `E:\ach\cache\python`, `cache\pytest`: interpreter/test caches.
- `E:\ach\migration`: inventories, SHA256 receipts, progress, path maps and rollback records.

## Review focus

1. Old absolute D: pins and canonical checkpoint identity: archive bytes unchanged; new profiles prepared on E:, old profiles refuse misleading launch readiness.
2. Reparse points and escaping paths: preserve link identity, never copy/delete linked external targets.
3. Source changes/locked writers during copy: detect, resynchronize and refuse unsafe retirement.
4. Interruption between rename/link/deletion: journaled phases and resumable bounded cleanup; no unverified source deletion.
5. Tracked assets and source-side drivers: Git content view and code-root discovery remain valid across compatibility links.

### Task 1: Migration engine and unit/physical tests (Root)

**Files:** `tools/ach_data_migration.py`, `tools/test_ach_data_migration.py`.

**Interface:** `inventory(source, database)`, `copy_tree(source,destination)`, `verify_tree(...)`, `cutover(...)`; restartable receipts under the selected migration root. Operations receive explicit checked absolute roots. Directory and file migrations preserve source spellings through compatibility links.

- [x] Write/run failing tests for traversal/reparse refusal, hashes, modified source, corrupted destination, interrupted cutover and Git-transparent directory junctions.
- [x] Implement streaming SQLite inventory, bounded I/O/copy retries, compression inheritance, copy/link handling and per-file SHA256 verification.
- [x] Verify physical Windows junction/symlink and compression behavior using new disposable fixtures before any real cutover.
- [x] Seal and review the actual mapping; run copy/verify before retirement. Log counts, bytes and errors durably.

### Task 2: Storage paths and training defaults (path agent)

**Files:** new `tools/ach_data_paths.py`, focused tests, bounded changes to resilient launcher/build helper and other active launch defaults.

**Interface:** `code_root() -> Path`, `data_root() -> Path`, `runs_root() -> Path`, `profiles_root() -> Path`, `builds_root() -> Path`, `cargo_target_root() -> Path`. Source-side local config and `E:\ach\storage.json` record the code/data boundary; explicit environment overrides remain possible.

- [x] Write/run failing path/default tests with temp configs, source/data directory aliases and frozen-helper placement.
- [x] Ensure future native outputs resolve to E:, old relocated profile identity is refused clearly, and rebuilding E: profiles never mutates old ones.
- [x] Keep frozen helpers self-contained; preserve original checkout fallback for other users/CI without local storage config.

### Task 3: Tracked dataset/board archive compatibility (asset agent)

**Files:** focused tests and minimal fixes in dataset/experiment drivers and `tools/board_archives.py` as required.

- [x] Prove Git preserves tracked asset contents through directory/file compatibility links in an isolated toy repository; report which link forms work.
- [x] Inspect all dataset roots for code-root assumptions and adapt the small driver scripts using the storage module; no native/Cargo runs.
- [x] Keep board Markdown in the checkout; put archive payloads and catalog in the configured E: history directory with compatibility read paths. Maintain strict regular-file/containment checks at the real storage path.

### Task 4: Execute relocation and integrate (Root)

- [x] Request sandbox escalation only for the already-authorized `E:\ach` write/move operations; report any automatic-review rejection verbatim in substance.
- [x] Preserve compression/sparse/reparse semantics; move models/examples/fixtures and other bounded assets first, then root target/runs after writer checks.
- [x] Check source and destination hashes/metadata before retiring each verified source. Keep original-path compatibility links and a complete relocation map.
- [x] Configure Cargo's target directory and active Python/training storage defaults for E: without changing unrelated user-global settings.
- [x] Build fresh self-contained E: training profile from relocated immutable inputs; check overnight and 72-hour capacities without starting training.
- [x] Run focused migration/path/archive/launcher tests; check Git asset content and links; run fresh read-only review and fix material findings.
- [x] Record final physical/logical bytes moved, free space, residual exceptions and exact operator commands.

## Execution ledger

2026-11-12: User explicitly included versioned models/example datasets and confirmed code/Git stay D:. Main code checkout is dirty/shared; preserve unrelated edits. Inventory found 153.908-GiB runs plus 90.903-GiB target, excluding twelve existing reparse edges. E: is NTFS, Developer Mode is enabled, and destination is initially empty.

2026-11-12, implementation: 18 bounded asset mappings completed with byte/stream receipts and source compatibility links. Fifteen physical migration tests, ten storage-path tests, four Git-asset tests, sixteen archive tests, 32 resilient tests and the 13/14 runtime/fixed suites pass. Review issues involving junction ancestors, ADS sharing, Git casing and directory retirement order are fixed. New E: v5 profile passes 10-hour and 72-hour read-only checks. Bulk target verification and run transfer remain in progress; no long training launched.

Completed on November 12 local time: all 20 mappings are sealed in
`E:/ach/migration/20261112-relocation-summary.json`. Moved 1,061,849 files and
262,934,534,463 logical bytes; all compatibility paths checked and no source
backups remain. Observed free space: 252.3 GiB on D:, 139.0 GiB on E:.
Main code, Git and editor settings remain on D:. Final 38 storage and 32
resilient tests pass; archive verification covers 733 members, with 78 pressure
and 51 guard-boundary tests passing. A separate three-day profile declares
10,000 updates per lane and a 40 GiB cap. Its 72-hour preflight and actual
six-lane preparation pass, without starting training. Independent design review
confirms 602 hours of projected work supply and 25.86 GiB conservative output
within its bounds.
