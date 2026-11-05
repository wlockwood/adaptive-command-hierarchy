# ACH-991: merged native ES warm-start qualification

The existing native ES trainer can now start from an explicit `initial_policy`. This initializes both ES theta and the initial incumbent from the validated model. Omission preserves the previous behavior. Relative paths, exact platoon input/action order, architecture, finite parameters, content-bound provenance and exact resume are covered. PPO's separate initializer is unchanged.

Claude supplied the [design-only handoff](ACH-985-report.md); the cheap coding helper delivered the [three-file implementation and mutation tests](ACH-985-implementation-report.md). An independent reviewer read the actual source and found no blocker; root read the full diff, integrated it, and qualified the complete checkout. [Source review](ACH-989-es-warm-start-source-review.md).

Merged verification:636 Rust tests pass with1 ignored; the separately invoked inspector test passes. Strict workspace/all-target Clippy, formatting and release builds exit0. The frozen release source contains152 ACH plus74 native files, all checked unchanged after the build. The native eight-layer dependency identity remains `c66ab00f98ca2d39`.

Real two-generation population4 native controls each execute132 episodes: pre-change default, integrated default, and explicit formation232 warm start. All three owned trainer processes exit0. Default policy bytes and complete ES/RNG/config/outcome/checkpoint/report fields match; only the actual changed build identity and dependent fingerprint differ. All history learning fields match, excluding only throughput/ETA. The warm-start model is content-bound and makes finite updates distinct from the default start; this establishes no improvement in policy quality.

The documented [public ES recipe](../../examples/bar-efficiency/es-warm-start.json) was actually prepared using the shared bundle tool and run for one generation:126 episodes,169,294 native ticks, zero candidate rejects/invalid candidates, owned process exit0. `--config` selects native ES; `--gradient-config` selects PPO. The shared preparer still calls its output `ppo.json`; that filename does not choose the optimizer. [Runnable instructions](../../examples/bar-efficiency/README.md#warm-start-native-evolution).

Frozen source archive SHA256: `82368539c3b36298b46ece9a2f9e547e10db3fb435b2991f385f6b3860c7d03a`.
Trainer SHA256: `973e002ac7e0fbf5743dafebfdc040a1b80eeef5a60daf2ce26ed9e319a5ab08`.
Runner SHA256: `1b8251d025fb6107397b18a948815ded927378edd6bfb72d6e8bd3832004c21c`.

Evidence: `runs/ach-985` implementation logs/patch, `runs/ach-988/native-validation.json` real default/warm parity, `runs/ach-991` merged validation/source/example receipts, and the [tracked qualification](../../design-docs/qualification/2026-10-21-es-warm-start-source.json). No existing frozen experiment, reward, executor, generic default or production model was changed or promoted.
