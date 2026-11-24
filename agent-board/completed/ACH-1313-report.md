# ACH-1313 report: independent review of the ACH-1306 configuration and validation hunks

Status: REVIEW for Root (reviewer: Claude board_1313). 2026-11-17. No Cargo, no Native/World, no training, no
stage/commit/push, no shared Host file edited, ACH-1306 patch not applied to the live tree.

## Verdict

The ACH-1306 Set A hunks (`mod.rs` registration, `BuilderScheduling.investment_refill_allowance`,
`OpeningConfig::validate`) are correct against every requirement on the ACH-1313 page. I found NO defect in the
validation logic and made no correction to it. Work was not duplicated: the config/validation portion is
**accepted as written**.

I did find missing test controls (branches of the patched `validate` no ACH-1306 test reaches). They are delivered as
a small, test-only, additive patch `agent-board/ACH-1313-host.patch` that APPLIES ON TOP OF the ACH-1306 patch
(it appends to the ACH-1306-created test file, so it cannot be checked against the live tree alone). It is optional
hardening, not a correction of behavior.

## Requirement-by-requirement review

| Page requirement | Where | Finding |
| --- | --- | --- |
| Optional finite teacher-only allowance | `BuilderScheduling.investment_refill_allowance: Option<u64>`; validate refuses `Greedy`/`Sampled` on every side (`policy.behavior != Teacher`), refuses allowance with no policy on either side, refuses allowance without `event_driven_refill` | Correct. Per-side loop means a Teacher beside a learned side is still refused (extract test). |
| Missing-field / default-off serialization preserved | field is `Option<u64>` with `skip_serializing_if = "Option::is_none"` inside a container that is already `#[serde(default, deny_unknown_fields)]`; `is_default()` compares with `Default` (None) so the whole `builder_scheduling` key is still omitted by default; a non-default scheduling without the field serializes byte-identically to before | Correct by reading. NOT compiled or run (needs real serde). JSON `null` also parses to `None` and is not re-emitted. No struct-literal construction of `BuilderScheduling` exists elsewhere (grep over crates: only `Default`/serde), so the added field breaks no literal. |
| Learned-policy refusal kept | original message string unchanged; condition is `refill && (allowance.is_none() \|\| behavior != Teacher)` | Correct; with no allowance the exact old refusal fires for every behavior (extract differential test). |
| Periodic bound + allowance, checked, against the 256 ceiling via the existing module | when refill is on, `validate_decision_bound(max_ticks, interval, allowance)` replaces `max_ticks/interval+1 > 256`; the interval is the SAME side's `economy_for(side)` the Host uses; zero, overflow (`checked_add`), periodic-alone > 256, total > 256 are all errors; ceiling stays `MAX_INVESTMENT_DECISIONS = 256` equal to the runtime guard `investment_runner.rs:120` (`decisions.len() >= 256` -> error) | Correct. Ceiling not raised, no guard relaxed. Refill-off keeps the original expression and message untouched. |
| Validation-accepted implies Host constructor accepts | `OpeningHost::new` does `RefillBudget::new(..).map_err(err)?` (`err` takes `impl Display`, so `RefillBudgetError` type-checks) | Sweep shows every config accepted by validate also satisfies `RefillBudget::new`, so that `?` is unreachable on validated configs (defense in depth). |

## Open questions from the ACH-1306 note (config/validation ones)

1. **Allowance without `event_driven_refill`.** Keep as a hard error. With refill off the field would be an inert,
   manifest-visible number that suggests a bound that nothing enforces. Covered by an ACH-1306 test and a mutant.
2. **Teacher with a non-`None` `model`.** Allow (current behavior). In `opening_investment.rs`, `choose_action_f64`
   returns `teacher_action` for `Teacher`, never calls `next_unit`, and only `Sampled` consumes the RNG; the model only
   changes the recorded log-probability (`policy.validate()` still validates it). There is no sampling or trajectory
   contract problem. The conservative alternative is one extra `&& policy.model.is_none()`; I did not add it because
   it is not required by the page and would reject a harmless configuration.
3. **Side without an investment policy.** The intended scope is "the investing side is metered; every other host is
   `unmetered()` and behaves exactly as before". That is correct for the 256 limit (it is an investment-trace limit).
   Consequence to state in the capture-bound delta: an un-policied side that also runs `event_driven_refill` is NOT
   bounded by the allowance (legacy behavior). If the packet needs both sides bounded, give both a Teacher policy
   (two-Teacher config is accepted and both sides are metered; added test).
4. **Zero or >= 256.** Keep strict. Zero is refused ("omit it to keep refill refused"); `>= 256` can never fit since
   the periodic count is at least 1. Rejected both by `validate_decision_bound` and, defensively, by `RefillBudget::new`.
5. **`ach-train/src/opening_evidence.rs:208-214` rejects any `event_driven_refill`.** Keep the rejection. That validator
   builds a fixed-interval learned trace (`decision_interval_ticks`, `economy.interval_ticks`, `<= 256` at line 697 /
   `len() <= 256` at line 449) and states "event-driven learned decision clock is unsupported"; off-cadence refill
   decisions would break its single-interval assumption. Teacher+allowance is a Host capture configuration, not learned
   evidence, so a Teacher+allowance packet is not meant to pass through it. Two other consumers keep the same refusal and
   need no change: `tools/opening_pilot_executor.py:168` (refuses any `event_driven_refill` in the fixed-opponent scenario)
   and `tools/prepare-investment-opportunities.py:77` (forces it off). Relaxing any of them is a separate decision.

## Delivered files

- `agent-board/ACH-1313-host.patch` (sha256 `332d0802b49b5b5d11f0fd12950f7ba6d1d11e1b0c754a237597f8f110a4b0e1`, 70
  lines, one file, +63 test lines, LF): appends four tests to the ACH-1306-created
  `crates/ach-minibar/src/opening/investment_refill_budget_config_tests.rs`:
  - `refill_allowance_learned_policy_on_either_side_is_refused_beside_a_teacher`
  - `refill_allowance_two_teacher_sides_are_both_metered`
  - `refill_allowance_does_not_excuse_an_oversized_periodic_bound` (9000/30+1 = 301)
  - `refill_allowance_wire_must_be_a_nonnegative_integer_and_null_is_absent` (`-1`, `1.5`, `"8"`, `true` fail to parse;
    `null` is `None` and gives the old refusal; the field is never re-emitted)
  They reuse the helpers of the ACH-1306 file (`refill_allowance_wire`, `refill_allowance_verdict`,
  `investment_scope_host`). Named filter: `refill_allowance_` (already on Root's list).
- `agent-board/ACH-1313-report.md` (this file).
- Scratch only, `runs/ach-1313/` (ignored by git): `harness/` (`validate_logic.rs`, module copy, serde stand-in),
  `run_verify.sh`, `run_mutations.sh`, `delta/{added_tests.rs,mkpatch.py}`, `tree/{a,c}` (scratch trees), `build/`.

## Commands run and results

| Command (from repo root) | Result |
| --- | --- |
| `git apply --check --whitespace=nowarn agent-board/ACH-1306-host-integration.patch` | passes against the live tree (no output; "APPLY-OK") |
| `git apply --whitespace=nowarn --directory=runs/ach-1313/tree/a agent-board/ACH-1306-host-integration.patch` (scratch copies of the 6 existing files, never the live tree) | applied |
| `git apply --check --whitespace=nowarn --directory=runs/ach-1313/tree/a agent-board/ACH-1313-host.patch` (scratch tree with ACH-1306 applied) | passes |
| `git apply --check agent-board/ACH-1313-host.patch` against the LIVE tree | fails with "No such file or directory" for the ACH-1306-created test file. EXPECTED: the patch is a delta on ACH-1306 and must be applied after it. |
| sequence 1306 then 1313 applied in scratch tree `runs/ach-1313/tree/c`; `rustfmt --edition 2024 --check` on the resulting test file | 0 `error` lines (parses); only the same formatting diffs the ACH-1306 file already has (long `assert!` lines). Syntax check only. |
| `sh runs/ach-1313/run_verify.sh` (plain `rustc 1.100.0 --test`; real module copy, `sha256 c7d5c85c...2391` equal to live; serde stand-in) | **23 passed, 0 failed**: the module's 13 tests plus 10 validation-logic tests (below) |
| `sh runs/ach-1313/run_mutations.sh` | **7 of 7 mutants fail** (drop Teacher check, drop `allowance.is_none()`, drop needs-refill, drop needs-policy, ignore allowance, wrong interval, never-check refill-off): 1, 3, 1, 1, 2, 2, 2 failing tests respectively |

The 10 logic tests (`runs/ach-1313/harness/validate_logic.rs`) cover: absent allowance keeps the refusal for Teacher,
Greedy and Sampled; Teacher accepted on side 0, side 1 or both; learned on either side refused beside a Teacher;
allowance without refill or without any policy refused; zero, 156, 255, 256, 257, 2^32, `u64::MAX - 101`,
`u64::MAX - 100` (overflow reported, not wrapped), `u64::MAX` refused and 155 accepted at horizon 9000 / cadence 90;
periodic alone 301 refused with an allowance; `max_ticks = u64::MAX` with interval 1 reports overflow; zero interval and
zero horizon refused; an exhaustive sweep (4 horizons x 12 intervals x allowance 0..=300) equal to an independent `u128`
oracle and always satisfying the constructor; a differential over 9 horizons x 7 intervals x refill on/off x 4x4 policy
combinations with no allowance asserting the patched logic equals the live logic (result and message).

## What the extract is and is not

`validate_new`/`validate_old` are hand transcriptions of the investment/refill region of `OpeningConfig::validate`
(patched versus live `runner.rs` lines 364-383); everything else of `OpeningConfig` is absent. They call the REAL
unmodified module (`validate_decision_bound`, `RefillBudget::new`). A transcription error would not be caught by the
patch's own tests, so the real Host tests still need Root's compile.

## Not run / uncompiled / limits

- Cargo (build, check, clippy, any test): not run. Nothing from either patch has been compiled against the crate.
  The four added tests and the whole ACH-1306 Set A/B/C are uncompiled; rustfmt parse only.
- serde and serde_json behavior (omit-when-None, `null`/negative/fractional rejection, round-trip) is established by
  reading attributes only. The standalone run uses a no-op serde stand-in and proves nothing about serialization.
- Not reviewed here: Set B (runner/scheduler integration, counters in `OpeningSideResult`) and Host tests of
  `refill_budget_host_tests.rs`; those belong to ACH-1314. No Native or byte-level default-output parity run.
- Unaudited assumption: the added tests assume `investment_scope_wire()`'s `adaptive_economy.interval_ticks = 90` and
  `max_ticks = 9000` (file `examples/bar-opening/expansion/open-rolling.json`, sha256 `f48d7c7e84b51ed347107aac4d2378987ed96aa682d968ff3167dc1096b7fd00`), same as ACH-1306.
- Pre-existing, unchanged, not a regression: the refill-OFF expression `self.max_ticks / interval + 1 > 256` can overflow
  (debug build panic) for `max_ticks = u64::MAX`, interval 1, before the later `1..=9000` check. ACH-1306 deliberately
  leaves that path untouched; the refill-ON path is checked. Left as is (touching it would change default behavior).
- Cosmetic: on this machine `core.autocrlf=true`, and `git apply` of the ACH-1306 patch rewrote the LF-in-tree `mod.rs`
  and the new test files as CRLF in the scratch tree (the patch file itself has no CR). Harmless to Git normalization;
  mentioned so a byte-level diff of the applied result is not mistaken for a content change.
- Parent boundaries unchanged: this review establishes nothing about a paid opportunity; ACH-1271 still needs its new
  frozen/previewed packet and independent finite capture proof; ACH-1240/1241 stay blocked.

## Base hashes (sha256, inspected 2026-11-17)

| File | sha256 |
| --- | --- |
| crates/ach-minibar/src/opening/runner.rs | 4475103ac5f07db1f57bbe71a8404d337b909042008a4aaaef24f1123ef28454 |
| crates/ach-minibar/src/opening/builder_work.rs | d626b2ae547e848129738452dfb96190cd59d57b697068d43c7b7c13cd64401f |
| crates/ach-minibar/src/opening/mod.rs | 7c490c1964f0a40b108aaba434952432ae278a8a48fdd215cc3b14cc18134555 |
| crates/ach-minibar/src/opening/investment_runner.rs | 1f37859d869842caa3ffb5af83b9693d900899e526f060ddc097b289e27bc5de |
| crates/ach-minibar/src/opening/adaptive_runner.rs | 723d7757c4909b07e293a97ceee1bc02adf5f3c9ae5442f2d9b0fe3c73fe1715 |
| crates/ach-minibar/src/opening/completed_history_capture_tests.rs | f08ca17af7ac3ae5e7379a326ecb4ab962202cbb5bf72db5610665bddaa55dba |
| crates/ach-minibar/src/opening/investment_refill_budget.rs | c7d5c85c5637e13de068562317a32f75b31c87e4a29e8ae584dc808358172391 |
| crates/ach-minibar/src/opening/investment_scope_tests.rs | d77b1551c1298be7feef85a436e2bf3e7d762f2656d691503f6baeb86ccff0fb |
| crates/ach-minibar/src/opening/refill_wake_tests.rs | ee125d1d6684cfb618beb5d36c79945104e605ee8ca73c1f5dca4637770f70a4 |
| crates/ach-minibar/src/lib.rs | dda47aa11fb1f79c48ff26fe84be1e7abe1e82004ff3551c0c6cd12bac946acd |
| crates/ach-core/src/opening_investment.rs | 1b8c41328f3c96de031c22a61e8a15766a89eb32c6adde87960f1549cff3497b |
| crates/ach-train/src/opening_evidence.rs | 31edf8b80fab7fb34c090450c7462eef83cde33b78fe832567f93c9cefc39327 |
| agent-board/ACH-1306-host-integration.patch | e3d7da53e6403b9c134c9342a367f2c5f063702497f67e5120c217411cb81eea |
| agent-board/ACH-1313-host.patch (delivered) | 332d0802b49b5b5d11f0fd12950f7ba6d1d11e1b0c754a237597f8f110a4b0e1 |
| agent-board/ACH-1313-refill-validation-integration.md (read, not edited) | 1c825f9b92e72f38f05bc2ca1aa0e697f1fd3c07b2fa8a5c7cd6d5382cd23110 |
| agent-board/ACH-1306-budgeted-investment-refill.md (read) | ced6a0593cf937c3efe52a193fc10f81013093b317f6d2dcbb40ac6d490f3f30 |
| agent-board/ACH-1306-report.md (read) | ef1ac9e087d75f70b93ff9a53c24cedac75f2c58ee66b4abab46fd0ad509f8d6 |
| agent-board/AGENTS.md (read) | 255c537d5128781facbf49de05f51bb3f6cf43105ae9b810d08f677a684ca577 |
| agent-board/ready-work-2026-11-12.md (read) | d69bc50e5d8619c985340006cbc3aeca211dc1306ab9206652368c56cac2b785 |

The live host files equal the `runs/ach-1306/base/` and `live-sha256-at-final-patch.txt` snapshots (no drift since the
ACH-1306 patch was generated). Note the working tree already carries many unrelated uncommitted edits (`git diff` shows
`runner.rs` and `builder_work.rs` changed relative to HEAD); the patch was checked against the working tree, not HEAD.

## For Root

1. Apply ACH-1306, then `ACH-1313-host.patch` (optional), compile, and run the named filters only:
   `refill_allowance_` (now 6 + 4 tests), `refill_budget_`, `refill_wake_`, `investment_scope_`,
   `investment_refill_budget::`, `completed_history`. No whole-package run.
2. If the four added tests are not wanted, ACH-1306 Set A stands unchanged.
3. Decisions: items 1-5 above are my recommendations (all "keep as written"); they are Root's to accept.
