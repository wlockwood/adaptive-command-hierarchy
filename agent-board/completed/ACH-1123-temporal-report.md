# ACH-1123: Physical-tick temporal opening evidence

Implemented only new `crates/ach-core/src/opening_temporal.rs` and `tests/opening_temporal.rs`. Root owns module export, Cargo/native verification and runner integration. This helper performed no Cargo/native/Git actions and changed no existing source files.

## Contract

`TemporalOpening::new(ticks_per_second)` rejects zero cadence. `observe(tick, cumulative_generated, cumulative_overflow, combat)` requires an explicit tick-zero baseline with zero generated/overflow resources, then every consecutive physical tick exactly once. Starting bank, refunds and transfers must never enter the cumulative native generation input. Missing, skipped, duplicate or retrograde observations are errors; no interpolation or invented zero interval fills them in.

Resources use right-end cumulative sums: after physical step t, accumulate `generated_t * dt`, `overflow_t * dt` and `max(generated_t - overflow_t, 0) * dt` separately for metal and energy. Earlier actual production therefore improves temporal evidence even when terminal generated totals match. Gross generation, usable generation and overflow remain distinct diagnostics rather than duplicate reward channels.

Combat uses the preceding observation over the next interval. An active completed mobile unit observed only at the horizon earns zero instantaneous DPS/HP time. Death or reduced remaining HP affects subsequent intervals; prior real availability remains recorded. The host must aggregate only active, completed, surviving mobile Combat units, excluding construction frames, commanders, builders and static defenses. Nominal DPS and remaining HP are explicit proxies, not exact BAR combat power.

`result()` returns serde schema version 1 with observation horizon, elapsed seconds, cumulative generated/overflow/usable resources, six independent resource-time AUC fields and nominal-DPS/remaining-HP seconds. An unobserved tracker carries `observed_through_tick: None` rather than pretending an episode ran.

Input values must be finite and nonnegative. Cumulative generation and overflow cannot regress. Arithmetic overflow also rejects evidence. Every check completes against a local candidate before changing either the metric record or previous combat availability; failed observations do not consume the expected tick.

## Optional explicit score

`TemporalOpeningResult::score(&TemporalScoreConfig)` exposes normalized and weighted components plus total for exactly four declared channels: usable metal-time, usable energy-time, nominal DPS-time and remaining HP-time. Every normalizer must be finite/positive and every weight finite/nonnegative. Configuration has no Default implementation: the host must explicitly declare/freeze every channel scale and weight before outcomes. Normalizers have the corresponding resource-seconds / DPS-seconds / HP-seconds units; normalized components are dimensionless.

No fixed metal-energy exchange, implicit weighting, gross-generation double bonus or legacy reward mutation is introduced. The hook is pure and optional. This source change does not establish trainer connection or validated learning effectiveness.

## Verification

Nine public-API tests were written first. Root observed the expected missing-module RED failure before authorizing implementation. Direct rustfmt passed on both owned Rust files. Focused GREEN Cargo execution is root-owned and pending at this receipt.

Tests cover equal terminal production arriving earlier; resource separation and pure overflow spam; earlier real unit release and no horizon release bonus; damage/death availability; initial-bank exclusion; missing/skipped/duplicate/retrograde ticks; nonfinite/negative evidence and cumulative regression with atomic state; explicit normalized/weighted score components; zero weights; invalid/missing score prerequisites; and arithmetic-overflow refusal. No simulation outcomes were used to choose weights or defaults.
