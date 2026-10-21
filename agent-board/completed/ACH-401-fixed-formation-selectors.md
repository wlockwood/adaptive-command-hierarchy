# ACH-401: Fixed formation selector controls

Status: DONE. Claude supplied the [implementation report](ACH-401-report.md), and Codex integrated and qualified the controls with the final 160-test workspace suite, 312 comparison episodes and 26 ordinary release cases. Exclusive ownership is released; do not resume coding. MiniBAR stayed read-only; no commit was made. Historical task instructions follow.

Purpose: training workflow S1 needs the five fixed applicable combat modes versus the current heuristic under identical execution. This is baseline evaluation, not optimization or the deferred parallel training path.

## Exclusive write ownership

- `crates/ach-core/src/brains/squad.rs`
- `crates/ach-core/src/runtime.rs`
- NEW `crates/ach-core/tests/selectors.rs`
- `agent-board/completed/ACH-401-report.md` and your own status in index

Codex owns runner CLI/comparison code, runner tests, docs and qualification. Do not edit other files; request coordinator integration if needed. Avoid broad cargo fmt while Codex edits.

## Exact shared interface

Define public `SelectorPolicy` in runtime.rs (already re-exported by lib.rs), deriving Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize with snake_case strings: `heuristic`, `charge`, `hold`, `orbit`, `encircle`, `kite`. Rust variants: Heuristic (default), Charge, Hold, Orbit, Encircle, Kite. Add `SelectorPolicy::is_heuristic(&self) -> bool` for serde omission. Add `BotConfig.selector: SelectorPolicy` default Heuristic and `#[serde(skip_serializing_if = "SelectorPolicy::is_heuristic")]`; absent/default must serialize exactly as legacy configs so existing inspect fingerprints remain valid.

Add public `SquadController.selector: SelectorPolicy`, default Heuristic. In runtime, copy configured selector into the squad controller before update. Other controller responsibilities stay unchanged.

The current heuristic remains the exact default. Fixed controls choose their named mode for applicable active combat decisions while keeping existing executor slots/dwell, mission authority, feedback and cadence. WITHDRAW, terminal fallback and expiry retain scripted lifecycle behavior. CHARGE can approach a known mission region without a contact. ORBIT/ENCIRCLE/KITE need a current contact: without one, use existing scripted approach/no-target behavior and record actual requested/accepted modes truthfully. Fixed HOLD can retain the mission anchor without a contact. A requested mode is not accepted if dwell blocks it. Do not mask every DEFEND to HOLD or every RAID to CHARGE regardless of the configured selector.

## Validation

TDD: reproduce missing selector handling first; test all five controls against real squad execution; prove absent/default serialization unchanged; invalid selector rejected; selection cadence/slots/dwell persist; unknown/remembered contacts stay redacted; WITHDRAW/expiry/terminal scripts override controls. Interleaved bots stay isolated. Run focused and existing core tests with `--target-dir target/selector-verification`. Report paths, API, commands/results and limits in ACH-401-report.md, then mark REVIEW on index. Codex integrates and qualifies the whole workspace.
