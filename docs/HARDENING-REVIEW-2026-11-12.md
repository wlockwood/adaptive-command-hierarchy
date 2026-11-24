# Hardening review, November 12

Root and an independent GPT-6 Luna reviewer checked the recent pause/resume,
stopped-run continuation, monthly board archives, resilient-training recovery,
and Argon optimizer/runtime/scheduler changes. Root implemented the repairs;
Luna reproduced the important failures and re-reviewed the resulting code.

## Findings and repairs

1. **Worker orphan after failed pause registration.** A worker could start before
   its suspension wrapper failed to initialize. The caller never received its
   process handle and cancellation could not find it. `start_process()` now
   terminates and waits for that exact new worker before propagating failure.
   A disposable Python worker regression failed before the repair and passes now.

2. **Compaction could lose a concurrent edit or its replacement archive.** A
   pathname hash followed by unlink allowed edits between verification and
   deletion. Current archives could also change after verification, destroying
   the replacement copy while the loose original was removed. Compaction now
   locks current archives before verification and holds those locks through
   removal. It hashes each source and marks deletion through the same Windows
   handle, excluding writers, renames and reparse-point substitutions. Regressions
   reproduced both original races and now pass. Existing writers stop cleanup
   safely. Other platforms retain originals and refuse compaction until equivalent
   exclusion is implemented; pack, verification and restore remain available.

3. **Transient catalog publication failure prevented later maintenance.** A
   Windows reader lock left a fixed `.tmp` file that blocked every subsequent
   publication. Catalog writes now use the existing bounded atomic-publication
   helper: retry the same completed payload for Windows errors 5/32/33, preserve
   the published catalog, and clean up only the invocation's unique temporary.
   Regressions cover transient recovery and retry after an unrelated failure.

`BoardArchives` library callers must hold `transaction()` just as the CLI does.
That lock serializes catalog changes; the file handles protect payload contents.
Concurrent external-storage changes were preserved and their roundtrips tested.

## Verification

The focused Python command passed **89 tests**, including eight new regressions:

```powershell
Set-Location tools
python -B -m unittest test_overnight_training_control test_overnight_fixed_training test_training_runtime test_resilient_training test_resilient_training_guardian test_resilient_training_process test_resilient_training_state test_resilient_training_scheduler test_board_archives -q
```

`python -B tools/board_archives.py verify` independently verified **733 files**
across the October and November archives. Scoped whitespace checks passed.
Luna's final focused re-review passed all 30 archive/control tests.

The Argon Rust changes received source review, including Adam atomic updates and
rounding, trusted gradient call sites, observation lookup, inflight index
maintenance and runtime stage ordering. No additional reproducible defect was
found in that scope. No Rust source changed and no Rust build was repeated for
this review; its earlier verification remains separately recorded in the
[Argon remediation plan](superpowers/plans/2026-11-12-optional-argon-remediation.md).

No training/native episodes were launched. Existing frozen scripts, contracts,
checkpoints and charged allowances were preserved. Canonical controller fixes
apply to newly prepared packages; existing frozen packages retain their bytes.
The archive commands use the updated canonical implementation immediately.
