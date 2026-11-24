# ACH-1297: Temporal Economy & Accounting Conservation Analysis

Scope: pure differential and metamorphic tests over [`crates/ach-core/src/opening_temporal.rs`](../../crates/ach-core/src/opening_temporal.rs) and [`crates/ach-core/src/outpost_outcome.rs`](../../crates/ach-core/src/outpost_outcome.rs) implemented in [`crates/ach-core/tests/opening_temporal_conservation.rs`](../../crates/ach-core/tests/opening_temporal_conservation.rs). All existing score weights, normalizers, and schemas remain untouched.

## Verified Conventions & Invariant Boundaries

1. **Right-end cumulative generation AUC (`cumulative_generated - cumulative_overflow`)**:
   - `TemporalOpening::observe` requires zero cumulative generation/overflow at `Tick(0)` and refuses a non-zero initial counter via `CoreError::MissingPrerequisite`. This checks the counter origin, not Native resource provenance: the host must exclude starting stock, refunds and transfers from later cumulative generation. These pure aggregate records cannot prove that producer boundary.
   - Earlier production yields strictly greater usable resource-seconds than delayed production reaching the same final total (`t=30` vs `t=120`).
   - Overflow is subtracted before integration (`(generated - overflow).max(0.0)`), so generating excess metal/energy that overflows storage adds zero usable score.
   - `TemporalScore` normalizes and sums the four distinct AUC channels linearly; doubling instantaneous rate doubles score linearly (`s2 = 2 * s1`) without squaring cumulative integral against rate.

2. **Left-end combat availability integration (`previous_combat * dt`)**:
   - Units observed at `t` contribute only over the *following* `(t, t+1]` interval. A terminal-tick factory dump at `horizon` contributes `0.0` DPS-seconds and `0.0` HP-seconds.
   - Host precondition: nanoframes prior to completion must remain `0.0` in `CombatAvailability`; the fixture supplies this zero and does not execute a Native host filter. The separate outpost evidence API rejects precompletion income and income without activation. Those checks validate project-income records, not the combat-roster producer boundary.

3. **History integrity under malformed / partial / duplicate feeds**:
   - Duplicate ticks return `Err(CoreError::StaleRevision)`, skipped ticks or non-monotone cumulative resource curves return `Err(CoreError::InvalidInput)`, NaN/negative fields return `Err(CoreError::InvalidInput)`, and unobserved results return `Err(CoreError::MissingPrerequisite)` on `.score(...)`. All failed `observe` calls preserve `self.result()` unchanged.

4. **Tick-partition identity & bounded discretization offset**:
   - Steady combat availability (`combat * T`) is strictly invariant across tick rates (`30 Hz` vs `60 Hz`).
   - Right-end step summation of a steady linear cumulative curve `c(t) = r * t` satisfies exact algebraic identity:
     $\sum_{k=1}^{N} r (k \Delta t) \Delta t = \frac{1}{2} r T^2 + \frac{1}{2} r T \Delta t$.
     Across `30 Hz` vs `60 Hz` refinements (`T = 4.0 s`), the partition difference matches $\frac{1}{2} r T (\frac{1}{30} - \frac{1}{60})$ to `< 1e-9` and converges downward toward continuous $\frac{1}{2} r T^2$. Note: when comparing runs collected under different `ticks_per_second`, normalize `T` and note the `0.5 * r * T * dt` right-end step bias rather than mixing unaligned tick-rate baselines.

5. **Unit replacement & defense attribution**:
   - Swapping a lost `30 DPS` combat unit across a 1-tick gap removes exactly `1.0 DPS*s` (1 `dt` interval).
   - `outpost_outcome::evaluate` preserves explicit metal vs energy separation, rejects unconfirmed cancel refunds (`UnconfirmedRefund`), refuses unattributed team totals (`TeamTotalIncome`), and separates `ProductiveSurviving` (with and without recorded support losses), `ProductiveLost`, `ProductiveSurvivalUnknown` and `CompletedUnproductive`. The expanded controls retain earned income before asset loss and exact support-loss fields, reject substituted survivors and foreign/team-total income, and reject precompletion/inactive income. No sacrifice authorization or utility field exists in this API; the tests cannot establish that a support loss was authorized or useful.


## Independent verification and limits (November 13)

Codex added pure test controls for negative/infinite values, hidden previous-combat state after rejected
observations, both resource-channel partition offsets and the independent four-channel total 0.4384.
The final test source SHA256 is 1076c5ed18240966c72912476779ddb04698ba830997df9effda085a340fd714.
Root compiled this exact source against the SHA-pinned immutable current Core library and retained
six passing tests in `.review/unblock-20261113-v1/temporal-conservation-source-review/green/`.
Codex independently checked source equality, receipts, logs and all 46 dependency hashes; no additional
compilation or binary execution was performed by this reviewer. No World, Native episode, Cargo,
production reward change, weight retuning or training occurred. These tests check declared pure records;
Native counter provenance, actual nanoframe filtering and sacrifice utility remain separate obligations.
