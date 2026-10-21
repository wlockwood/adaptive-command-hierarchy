# ACH-857: native Raid completion-time reward qualification

Status: complete; ownership returned to root. No implementation edits or commit.

Owned files: `crates/ach-train/tests/native_success_time.rs` and this report only.

The new integration tests adapt the small synthetic witnessed-named-raid control from `ach-minibar/tests/witnessed_destruction.rs`. Side one attacks an explicitly disclosed side-zero factory while hostile combat units remain elsewhere. The three native result paths (full, metrics, policy) are then independently passed through the actual `SuccessTimeV1` `score_components` helper.

Verified behavior:

- With legal Witnessed destruction evidence, the named Raid satisfies both referee and actor. Its side-one first-success tick equals the timestamp of the legal factory-destruction feedback and occurs before the opposition/episode finishes at tick 120. The positive reward bonus equals `time_budget(initial_combat) * (1 - first_success_tick / requested_deadline)`, using that side-specific native clock rather than episode length.
- With evidence Off, the referee still records the same native kill/success tick, but actor completion disagrees. The helper returns `ActorRefereeDisagreement`, zero time bonus, and no awarded time fraction. The primary retained-goal reward remains 1000, confirming that the stricter agreement check applies to the time bonus.
- Full, metrics, and policy paths agree on native summaries, success clocks, final state hashes, and every reward component. The sum of primary, survival, asset, raid progress, time bonus, and negative action penalty equals total.
- A separate native Hold succeeds only at its requested duration tick 12, then scores `MissionIneligible` and zero time bonus.

Validation used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`:

- `cargo test -p ach-train --test native_success_time`: 2 passed, zero failed (final run after adding explicit compact/policy reward equality).
- `cargo clippy -p ach-train --test native_success_time -- -D warnings`: passed without warnings.
- `rustfmt --check --edition 2024 crates/ach-train/tests/native_success_time.rs` and scoped `git diff --check`: passed.

These are independent end-to-end qualification tests for existing implementation; no production RED phase is claimed. No reward/native/actor/model changes, whole-workspace or release builds, assessment tuning, staging, or commits were performed. The fixtures are illustrative native MiniBAR controls, not BAR/Recoil validation.
