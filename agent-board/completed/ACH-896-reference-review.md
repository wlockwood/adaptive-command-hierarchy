# ACH-896: source review of initial-reference PPO advantages

Status: read-only review against the ACH-891 bounded design. No source, build, native, training, Git, or index changes were made. I read the ACH-893 implementation report and independently inspected the current source and focused tests. I did not rerun its tests or Clippy.

## Finding

The implementation matches the reviewed design with no material correctness blocker found. Reference rows are computed from the explicit initial actor and the same prepared scenario, seed, side, and reward function used for sampled PPO scores. The score subtraction remains f64 until division by 1000 and the final actor-advantage f32 conversion. The reference table binds ordered case index, scenario content hash, seed, score, ticks, initial-policy hash, input fingerprint, build identity, side, and reward profile; resume validates the table and reuses it. The initial-policy file is already in the bundled-input manifest. The integration test also verifies that a relative prepared bundle can be moved before launch and used for launch/resume.

`episode_ppo_samples` still builds GAE returns for every controlled decision. Reference mode overwrites only eligible sampled multi-action actor advantages; it leaves forced-step sequence and critic targets intact. The existing eligible-sample normalization, sampled actions/log probabilities, PPO clipping, optimizer settings, and development-score-only best-model selection remain in place. Uniform reference deltas can still normalize to zero; the report and diagnostics disclose this. With entropy zero, an exactly zero actor gradient skips actor Adam, preserving weights, moments, and its step count, while critic updates continue. Default GAE omits the new config/checkpoint fields and performs no reference episodes. Tests cover explicit-versus-omitted GAE equality and identical sampler state/model/critic/optimizers on matched forced traces.

Reference evaluation adds the expected one native greedy episode per ordered training case/seed. Its episode and tick totals enter checkpoint cumulative counts, report metadata, and training-history fields. For the small tests this is independently checked: two references add two episodes; a two-case/two-seed run adds four. Startup reference work is reported by episode/tick count but its elapsed time is outside per-iteration throughput/ETA, which is a progress-reporting limitation only; the actual work is visible and accounted.

The initial reference evaluation uses `run_metrics`, which is greedy by default. `prepare_cases` rejects scenario inputs that set training-only sampling, teacher-rollout, or trace flags, so those cannot silently make reference rows sampled. This closes the principal sampler concern for this path.

## Source identity

SHA-256 values for the reviewed source snapshot:

| File | SHA-256 |
|---|---|
| `crates/ach-train/src/gradient_training.rs` | `E1FF4BFBEF31C100EB3226EFB6E180AAEFC1161AFBB8CC1D2CB75895140BACF0` |
| `crates/ach-train/tests/reference_advantage.rs` | `343DAD646FBB5053D6B2730B0C883EA07F6D78A8EB1CB57E0B7D67B243861077` |
| `crates/ach-train/src/lib.rs` (`prepare_cases`, `ScenarioCase::reward`) | `0C66BE5BE5D9D48E3C3FFF6387C01A44B95DF0AEC1BC48EB36BF6DB17C89E32C` |
| `crates/ach-minibar/src/runner.rs` (`run_metrics`) | `102ACC14158B9A32B57038113E4CC33314120F92818DAF42250ADA4B75778BDB` |
| `crates/ach-core/src/runtime.rs` | `14BE331C96D9B62F27819196631BC05880E2A1838FE7A0123EA3E0D023B400B3` |
| `crates/ach-core/src/platoon_policy.rs` | `6AAD43937F126F2E81A12B64F7844F1D523F6F4E804E8C05E09D1B2AE013C702` |

The implementation's expected limitations remain: action-independent-baseline cancellation applies to the unclipped on-policy score-function gradient, not exact multi-epoch clipped-PPO equivalence; episode-constant advantages provide no action-level temporal attribution; and batch standardization can erase a common improvement. ACH-893 reports 56 focused tests and strict Clippy passing; that verification is recorded from its report, not rerun for this read-only review.
