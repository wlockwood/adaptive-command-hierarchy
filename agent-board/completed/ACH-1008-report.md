# ACH-1008 report: station recovery option applied to main and qualified

**Verdict: DONE (source/build gates passed).** The tracked patch was applied to the main working tree (uncommitted; no add/commit/stash/checkout/reset) and passes every merged check. Native behavioral qualification is ACH-1009 (also passed, see [ACH-1009-report.md](ACH-1009-report.md)).

## What was run

- Pre-state: HEAD dc3336f, `git status` showed only board/doc/tool files (source clean at qualified 995). `git apply --check` on `design-docs/experiments/ACH-1008-station-recovery-option.patch` (SHA256 `6422d6a6d97d518b40ec8e5ea8ae9325f13477e27d7acfa04e03cb79d90afba2`, identical to `runs/ach-1008/station-recovery-option.patch`) passed, then `git apply` to the working tree: 4 files, +823/-38.
- Prepared root script `runs/ach-1009/qualify.py validate` (touches every `crates/**/*.rs` to refresh mtimes, then runs against the shared `runs/ach-809/target` cache with `CARGO_INCREMENTAL=0`, dev/test debug 0, 2 jobs, `--locked`), all exit 0:

| Check | Result |
|---|---|
| `cargo test -p ach-minibar --test platoon_boundaries` | 3 passed |
| `cargo test --workspace` | 659 passed, 0 failed, 1 ignored (995 baseline: 647 + 1) |
| `cargo test -p ach-runner --test cli -- --ignored` | 1 passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo fmt --all -- --check` | clean |

- Receipt comparison: ach-core, all targets = **394** (lib 114, was 102 at 995, +12; matches the isolated receipt exactly); boundary tests = **3** (match). Workspace total is +12 versus 995, all in the ach-core lib. Default-JSON byte omission and the Disabled path are covered by `station_recovery_default_config_keeps_legacy_bytes_and_roundtrips` and `station_recovery_runtime_forwards_mode_to_actual_positioner`, both passing in the merged run; the native proof is the 20 Disabled exact-995 parity cells in ACH-1009.
- Freeze: `qualify.py freeze` built the release runner/trainer to root `target` (`cargo build --release -p ach-runner -p ach-train --locked`, exit 0, 36.5 s) and wrote the source archive. Archive 229 members (155 ACH + 74 native), compiled coverage 147 ACH / 61 native, all 229 source files re-verified unchanged after the build.

## Hashes

- Runner `runs/ach-1009/frozen/ach-runner.exe` SHA256 `b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889` (the frozen 995 runner is `87953e5a...c9d4d3`, different as required).
- Trainer `runs/ach-1009/frozen/ach-train.exe` SHA256 `48f5861e67b0e0215dd6329d24c9c27441e48ff956233741c6bfe01c3cd62a0e`.
- Source archive `runs/ach-1009/station-recovery-option-source.zip` SHA256 `e5ba44b2d1b348bec300f5338164dcd284b5f7d5a94238924fca533e5dfb0f8c`.
- Compiled identities: ACH `5e0963755bd47693` (995: `feb8c71729ceffb4`), native `c66ab00f98ca2d39` unchanged.
- Per-file raw/LF hashes, log hashes and check timings: `runs/ach-1008/main-apply-receipt.json` (new file; earlier receipts untouched).

## Deviations (none weaken a gate)

- combat_positioning.rs and platoon_boundaries.rs on main are CRLF, so their raw hashes differ from the isolated receipt's LF `after_raw`; the LF-normalized hashes match the isolated `after_lf` for all four files, and formation_slots.rs/runtime.rs match raw as well.
- The full workspace, ignored inspector test, workspace-wide Clippy and fmt were run, which is wider than the isolated receipt (ach-core only).
- Release build used the root `target` directory as the prepared script specifies. Disk free stayed about 62 GB throughout.

## Limitations

Working tree = 995 + 1008 patch, uncommitted; Claude commits at the end. The Supported initializer remains unqualified.
