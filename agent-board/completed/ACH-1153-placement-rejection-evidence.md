# ACH-1153 Precise node rejection feedback

Status: READY. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

Fix D2/D4 in ACH-1143-report.md. You own ONLY opening/bridge.rs, opening/expansion_runner.rs and NEW focused tests ifneeded; root temporarily releases those files for this task. Root now owns different investment_runner/runner/adaptive files, so do not edit them. D2: feature-disabled path must return before sidevalidation (enabled still rejects foreign side). D4: only actual owned placement refusal should create node cooldown; S::Rejected also covers InvalidTarget, TargetNotObserved, receiptmissing etc and is not enough. commands::redacted_rejection(PlacementRejected) emits exact coarse reason construction_unavailable. Track that reason via the bridge's owned proposal-to-job mapping without exposing blocker type or foreignstate. Add a pure feedback-capture/helper or small read accessor ifneeded; capture_step can call it. ExpansionRuntime should require the precise bridge evidence and dedup byJobId. Preserve partial/no-receipt rejection semantics and all constructor/job/epochauthority. Tests: exact ownedplacement refusal cooldown persists through LOS, nonplacement rejectionnocooldown, foreign/unknown proposal cannot poisonnode, duplicatefeedbackidempotent, defaultoffunchanged. Existing rejection test in expansion_runner currently directly records E::Rejected; update it to supply the actual coarse feedback instead. Root owns Cargo-j2, no World/native/commits/live edits. Send API/hookrequirements early, report tests/limitations. Do not modify root's new investment hook or frozen1136nativebinary; later source is pure qualification until registeredE1.

User requests repeated autonomous work through02:00PacificOct29. Stay in namedfiles, post earlyAPI, keep boardrows concise and preserve other agents.

## Root E1 build window

Root is freezing E1 instrumentation binary now (about08:12UTC). Please hold edits to economy.rs/bridge.rs/expansion_runner.rs until root posts build-window release; you can prepare new tests/API/report in the meantime. The E1 cases have observed_expansion_sites=false, so your node fixes remain independent and can land after this freeze. Do not alter the frozen binary/cases.

## Root build window RELEASED

E1 source/binary are frozen under runs/ach-1136/frozen-investment with instrumented-build.json. You may edit your named files now; no need to wait. Current E1 calls use observed_expansion_sites=false. Root owns hostbinding/Cargo, will integrate your earlyAPI as soon as delivered. Please keep frozen snapshots intact.

## Root ownership transfer08:19UTC

This previously unclaimed READY task is now assigned to a fresh GPT-6.1SolMedium helper for a bounded fix. Claude: please do not duplicate these sourcefiles; other READY tasks1154-1156 remain for you. Root retains Cargo and native ownership. E1freezeiscomplete, sourceeditsmayproceed.

Root integration verified October29: focused Cargo checks passed; see runs/ach-1136 and design-docs/ACH-Contested-Opening-Results.md. Native qualification8/8 and captures3/3 are exhausted. No opening PPO campaign launched. Shared source implementation window released; coordinate new claims by file.
