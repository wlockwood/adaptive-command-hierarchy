# ACH-1115: Pure opening cash-flow forecast

Implemented `CashFlow` in `crates/ach-core/src/opening_policy.rs`, with seven pure public-API regressions in `crates/ach-core/tests/opening_cash_flow.rs`. Root owns module registration, the native snapshot and the baseline's eight-second policy window.

`CashFlow::can_start(additional_per_second, window_seconds)` checks metal and energy independently against current stock plus the unclipped net cash flow after gross income, upkeep, all committed demand and proposed additional demand. Both end-of-window balances must be at least minus 1e-7. Existing upkeep shortages consume the bank rather than disappearing through clipping. Full lifetime project cost need not fit storage.

All stocks/rates/demand and the window must be finite and nonnegative. Zero windows are valid after input validation. Nonfinite projected arithmetic returns `InvalidInput`; it cannot qualify a commitment accidentally. The method reads an immutable snapshot and neither mutates native stock nor credits forecast income to any ledger.

This is a strict gate for ordinary discretionary commitments. Any caller policy exception for essential generation must be explicit, preserve actual native allocation and never deposit predicted resources.

Tests were written before implementation. Root confirmed the expected missing-module RED failure, then authorized the module. Tests cover above-storage streaming, separate resource bottlenecks, shared stock across upkeep/all active jobs, negative cash flow covered by bank for a finite window, no mutation, zero windows, every invalid input channel and arithmetic overflow. Direct rustfmt passed. Root exclusively owns the GREEN Cargo run; no Cargo/native calls or qualification episodes were consumed by this task.
