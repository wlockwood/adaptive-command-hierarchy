# ACH-996 optimizer-seed73 replication: failed before artifact creation

The owned trainer exited **2** and its owned outer orchestrator exited **1**. Both executable image/hash checks matched the qualified frozen995 trainer and bound Python interpreter. The trainer reported `The system cannot find the path specified. (os error 3)`.

The generated996 orchestrator omitted creation of the `runs/ach-996/training` parent before passing `training/safe_tempo` as the new output. The trainer creates the final output directory with create_dir; the missing parent prevents that operation. The993 orchestrator created the parent explicitly. This preparation error is in generated launch tooling; source/runtime/physics and all frozen scenario/resource paths remain unchanged and present.

There are no training/reference/checkpoint/history artifacts and no qualification cells were launched. The exact native episode count is not durably observable: the trainer normally evaluates its12-case reference before creating output, so this failure may have consumed reference work. It must not be reported as zero native work or completed5520 training. There is no candidate, timing improvement or replication conclusion.

Receipts: `runs/ach-996/processes/safe_tempo/final-process.json` (actual trainer2), `runs/ach-996/orchestrator-process/final-process.json` (actual outer1), `runs/ach-996/runtime-failure.json`, and trainer/outer stderr logs. `runs/ach-996/failure-source-closure.json` verifies all228 qualified995 source members plus archive/runtime/input/control bindings still match after these actual exits. Native capacity is free.

No automatic restart, retry, extra evaluation, source change, cache use or promotion occurred. Successful finalize.py was not run because its required actual0 conditions were not met. Original failed receipts and frozen preparation bindings are preserved; any replacement attempt requires root's explicit decision and a new isolated receipt/output location.
