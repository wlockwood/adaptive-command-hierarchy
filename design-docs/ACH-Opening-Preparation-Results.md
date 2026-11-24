# Effective opening preparation

`ach-opening --preview SCENARIO.json` prints the exact initial program without constructing a native World, running ticks, writing an output directory or reserving a qualification call. The production entry point consumes the same prepared map, catalog, cached wind and host queues. Its manifest records that receipt under `effective_plan` and checks retained input copies before starting execution.

The preview includes declared jobs, transformed bootstrap jobs, actual host jobs and the required initial-job count for each side. Four stage receipts record factory egress, adaptive energy, rolling bootstrap and continued production. Wind facts distinguish host assumptions from the native world's output, including the legacy nonadaptive case. SHA256 receipts cover resolved serialized configuration, map, catalog and optional wind contract; the versioned program digest also covers the queues and stage receipts. Job indexes in the queues are local plan indexes, not native entity identities.

For example, the current rolling-opening fixture produces 17 required jobs and 41 total host jobs per side. The additional 24 products are the existing builder-work continuation; preview now makes them visible. Disabling builder work preserves the declared queue when adaptations are also off. Lifetime authorization and the 64-job limit still bound continuation. Impossible source-menu/producer dependencies, cycles and requirements for income from a zero-income factory refuse before physical execution.

From the repository, using the existing shared build cache:

```powershell
cargo build -j2 --target-dir runs/ach-809/target -p ach-runner --bin ach-opening
& .\runs\ach-809\target\debug\ach-opening.exe --preview examples/bar-opening/expansion/open-rolling.json
```

This is source and static preparation validation, not new native qualification. Ten preparation regressions, two host/stability unit checks, sixteen existing opening checks, two paired-host isolation checks and a CLI build passed. Separate-process CLI previews were byte-identical, with the exhausted ACH-1136/1161 ledgers unchanged. Core regression validation also passed all198 unit tests. Independent review identified two issues that were corrected and re-reviewed: retained input copies could drift from prepared bytes, and productive dependencies could wait forever on a zero-income factory. Details: [task report](../agent-board/completed/2026-10.md#ach-1163), `runs/ach-1163/cli-audit.json` and `runs/ach-1163/core-unit-tests.log`.

The catalog loader accepts paths, so its before/after byte checks establish observed path stability rather than atomic proof of consumed bytes. Hashes do not authenticate the producing process. Later adaptive offers are outside this initial receipt. Whole-layout native path/construction qualification, prepared-plan binding in the process executor, real evidence conversion and an optimizer/resume pilot remain required before extended opening training. The paired-host tests do not exercise native World-to-observation filtering. No native calls, training launch or model promotion occurred in this step.
