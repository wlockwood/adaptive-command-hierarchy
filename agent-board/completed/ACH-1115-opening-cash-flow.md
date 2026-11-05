# ACH-1115: pure opening cash-flow forecast

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Pure immutable cash-flow forecast is implemented and used by the runner. It validates each currency independently, allows streamed above-storage lifetime cost and does not credit forecasts as native cash. ACTIVE task header is stale; later reservation helpers remain inaccessible via rejected reserve_ready_steps.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: ACTIVE. Owner GPT helper. Stage B planning prerequisite, approved opening design.

Own only new `ach-core/src/opening_policy.rs`, `tests/opening_cash_flow.rs` and report. Root adds the module export and runs Cargo. No native episodes, ledger mutation, team source or other file edits.

Implement a pure CashFlow record with stocks, gross observed income, upkeep and committed construction rates. `can_start(additional_per_second,window_seconds)` validates finite/nonnegative inputs and checks metal/energy separately: stocks plus (income minus upkeep, committed and additional demand) times window must cover zero within numerical tolerance. This is a forecast, not a deposit or authorization. Project total cost need not fit in storage.

Tests first; root observes RED then releases implementation. Cases above-storage streamed cost, metal and energy bottlenecks, existing commitments, upkeep shortages, invalid inputs and unchanged input state. Root freezes baseline lookahead at eight seconds before Stage B outcomes. Essential zero-energy generation policy remains a separate explicit root decision.
