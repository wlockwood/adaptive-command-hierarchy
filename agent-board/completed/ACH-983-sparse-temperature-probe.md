# ACH-983: one lower-temperature causal probe

**Complete: both trainer exits and the owned outer exit were 0. No changed actor passed all ten casualty budgets, and no faster-safe actor qualified. No extension or promotion.** Root and independent harness review authorized exactly this probe; no additional jobs ran.

Both arms completed 64 updates, totaling **1,638 native training episodes / 2,316,169 ticks**. Qualification retained all **80 logical cells** (70 new compact native exits 0,10 exact within-runner reuses). All requested goals and actors completed; zero rejects/disagreements. The ten initializer physical controls matched. Final 225-source-member, binary, input and frozen-script closure passed. Qualification began after both owned trainer exits, with no overlap.

| Arm | T | Chosen-action switch median | Qualified sampled failures /384 | Mechanism gate |
|---|---:|---:|---:|---|
| GAE | .0625 | 10 | 1 (0.2604%) | Fails switch<=6; passes failure<=1% |
| InitialReference | .0625 | 9 | 5 (1.3021%) | Fails both |

At .25 the corresponding medians were12/10 and failures7/6. Lower temperature reduced sampled deviations further, but did not meet both predictions in either arm. Chosen-action switches are not physical stops or accepted-plan transitions. Sampled qualified failures are distinct from greedy casualty safety.

| Arm / actor | Six-Raid first-success sum | Casualty failures (losses; existing cap) |
|---|---:|---|
| Both raw0 | 7077 | None; unchanged initializer |
| GAE raw32 | 6926 | Ringed31/43:4 (initializer2, C1 3); favorable7/19:2 (1) |
| GAE raw64 | 7500 | Favorable19:2 (1); moderate7:2 (1) |
| GAE selected40 | 7276 | Favorable7/19:2 (1); moderate7:3 (1),19:2 (1) |
| Reference raw32 | 9102 | Ringed31:4 (initializer2, C1 3) |
| Reference raw64 | 9299 | Ringed43:4 (initializer2, C1 3); moderate7/19:2 (1) |
| Reference selected40 | 8408 | Moderate7/19:2 (1) |

The GAE raw32 clock is faster but unsafe. Neither selected actor satisfies casualty gates. All other original ordinary cells retain their outcomes in `qualification/results.json`; no failure is removed or excused by aggregate losses.

## Learning and starvation monitors

| Measurement | GAE | InitialReference |
|---|---:|---:|
| Greedy deviations / unforced decisions | 1633/42335 (3.8573%) | 1428/50017 (2.8550%) |
| Unforced-decision weighted sampled entropy | .102830 | .077916 |
| Mean update approximate KL | .007531 | .006291 |
| Mean update clip fraction | 4.7160% | 3.8841% |
| Raw64 parameter L2 / maximum absolute change | 1.02662 / .303345 | 1.10358 / .325794 |
| Changed parameters, raw32/raw64/selected | 251/388 each | 251/388 each |
| Nonzero raw actor-advantage samples | 42334/42335 (99.9976%) | 49602/50017 (99.1703%) |

Both arms had nonzero learning signal and parameter movement, with zero empty-eligible or all-raw-zero updates. These measurements do not support simple learning starvation in this window. KL/clip rose relative to .25 (GAE .002331/2.8940%; Reference .001860/2.0067%); no causal optimizer change or learning-rate recommendation follows from this single short probe.

Reference had3/384 exact-zero delta episodes (0.7813%). Its415 raw-zero actor samples (0.8297% of50017) became127 positive and288 negative after standardization. GAE had one raw-zero sample, made negative. Zero-centering remains observable and rare; no E2b change was made. Every enabled row validated schema1, T=.0625, six episodes and diagnostic count reconciliation.

The completed 978 default controls and their all64 history/raw0/32/64 exact legacy proof were reused, not rerun. New .0625 runs otherwise kept the same coverage, seed67, learning rate3e-4, formation232 initializer, reward and default Off runtime. This remains exploratory familiar-family rehearsal, not held-out generalization. No hard/full/assessment/transfer runs or promotion occurred.

Final evidence: `runs/ach-983/post-run-audit.json` binds owned exits, histories/checkpoints/selected actors, all compact outcomes and final closure; `decision-summary.json` holds per-arm monitors and all80 case results are retained in `qualification/results.json`.

Post-run audit SHA256: `f59b92dd08364bb6a5f3a2d958ad636fc8ac20d424cd641fbe618c2f031c0a37`. Results SHA256: `8ab09aa813602d20eded81da29afd8adba2b8d80e0a9f7f112ba5e16f8359f94`.

## Descriptive drift after outcomes

Root requested first/last16-update summaries after observing the results. These are descriptive diagnostics, not additional selection gates; no executions were added. Each window includes96 sampled episodes.

| Arm / window | Switch median | Deviations/unforced | Weighted entropy | Mean update KL / clip |
|---|---:|---:|---:|---:|
| GAE updates1-16 | 8 | 277/12256 (2.260%) | .06593 | .011941 /3.657% |
| GAE updates49-64 | 11.5 | 590/10191 (5.789%) | .15100 | .005441 /5.864% |
| Reference updates1-16 | 6 | 235/13217 (1.778%) | .05294 | .004614 /2.861% |
| Reference updates49-64 | 14 | 496/9976 (4.972%) | .12322 | .005400 /4.647% |

The first rollout had a switch median of5 in both arms, while late switching/deviation/entropy increased. The windows do not establish the mechanism behind that drift. Raw diagnostics and explicit denominators remain in `posthoc-windows.json`.

[Tracked qualification receipt](../../design-docs/qualification/2026-10-21-sparse-temperature-probe.json) binds actual exits, sampled/greedy outcomes and descriptive monitors. Receipt SHA256: `167084cd89022650c85006139f09661bffbb872bae824143bc044f090cecc172`.

## Historical prepared declaration (before authorization)

**ACTIVE: root and independent harness reviews passed; two trainer jobs launched through the owned supervisor. Completion requires actual exit receipts and all80 cells.** This is a config-only bounded follow-up to completed ACH-978, preserving its negative results. Root's independent math review recommends T=0.0625 because T=.25 still had4–7 first-rollout greedy deviations per episode and median10/12 chosen-action switches. KL/clipping were lower at .25; exact-zero advantages were rare. No evidence supports a learning-rate or normalization change yet.

Exactly two fresh64-update jobs (GAE and initial_reference), same ACH-978 frozen scenarios/resources/formation232 initializer, seed67, train7/19, dev31/43, LR.0003, critic settings, masks, reward and native execution. Only temperature changes .25→.0625. Reuse the already qualified trainer/runner/source identities, bind completed978 default64-row/raw0/32/64 exact proof and ten-cell initializer physical parity. Do not rerun or edit978.

After both owned actual trainer exits0 and coherent artifacts, qualify raw0/32/64 and selected from both arms on all ten original ordinary cells (80logicalcells), every goal/actor, zero rejects/disagreements, both per-case casualty caps. Faster-safe means all safety gates AND six-Raid first-success sum<7077. Within-newrunner identity reuse only. Report failures honestly. Two workers, >=1GiB free floor, <=100MiB task output; no hard/full/assessment/transfer runs, native/source edits, auto-extension or promotion.

Predeclared mechanism gates remain median chosen-action switches<=6 and qualified sampled failure<=1% (384episodes/arm). Greedy qualification is separate. Also report greedy deviations/unforced decisions, entropy, exact reference zero deltas and actor parameter movement to detect learning starvation. Merely freezing the greedy initializer is not improvement. No long campaign follows a lower switch count alone. Root must review frozen inputs/scripts and explicitly authorize this bounded launch.

## Frozen readiness

Two jobs declare 128 total updates and **1,638 native training episodes** (GAE 816, Reference 822), followed only after both actual exits 0 by eight logical actors / **80 ordinary cells**. There are no new T1 jobs. The completed ACH-978 owned exits, exact default 64-row/raw0/32/64 proof and ten-cell initializer physical parity are hash-bound inputs. Only temperature changes from .25 to .0625; learning rate remains 3e-4. The same 225-member source, trainer and runner closure has been verified, with no new build.

Six new scripts under `runs/ach-983` are frozen. `prepare.py` proves configurations/resources, `bind_ready.py` binds the prior qualified runtime and capacity guards, `orchestrate.py` uses the unchanged owned supervisor, `qualify.py` retains all cell gates, `temperature_checks.py` validates each enabled row against its declared temperature, and `extra_monitors.py` reports deviations/unforced ratio, weighted entropy, parameter L2/Linf movement, KL/clipping and raw-zero/nonzero actor-sample starvation. Existing reference-zero/standardization counts remain unmodified. No thresholds were adjusted.

AST parsing, full closure, cohort counts and pure validator/monitor checks against completed .25 data passed. Those read-only checks do not constitute .0625 outcomes. Capacity accounting tolerates a file disappearing during atomic replacement; other OSError fails closed. Current task evidence uses about 0.55 MB; outputs forecast 15 MiB, bounded by 100 MiB/task and 1 GiB free-space floor. Both workers must finish before greedy qualification; runtime errors preserve receipts and block later stages, with no restart or extension.

Frozen identities:

- Manifest: `156b2e1dc5f95c61a1bcf6dcd4cb55b5a1b87776f32b73d42f1f80827d8d35d8`
- Readiness: `6009be0420cac2dca5f2f0550e6f7294f5290a7a4ddca7e8c21b51401adf3e2e`
- prepare.py: `414c0321099448173645b4c7ffd1e428e75b21d90ac53747c1e36144306affc3`
- bind_ready.py: `13a742ecee9462d0fa515e07272372a4c18dae7fdc8153b7163e9c00cc432de5`
- orchestrate.py: `fdd0c44572ff109bacac33d9e0bc94a37506ae3ba10e0de0aa710f689c37fc3f`
- qualify.py: `6865caf3e31056803504f8e8dfe8a4bc2c5b543875fc9670d1d2c083db4b20c4`
- temperature_checks.py: `9ac813ccb6b0644bfeaefd7ad76ba1d4c3d01a5fe43785b99f4ac788b0a35382`
- extra_monitors.py: `ba754d88c6fee43523eb94b7e7ef0db48947481eeb60d686241e6bdacae4b88c`

Trainer remains `e6619efa060636509c018f2fb7fb0a2f56864e828a3b93f50a9320afb3ecbe15`; runner remains `48bef74aefa27145e5f160ac8d59121f281cde3238a5275a3f7be3496e47a477`. Source archive remains `4fc928ae013a7955dd8623e2859e98db21d89235c6b95c528541a586a7a82ae8`. Detailed bindings and tests are in `runs/ach-983/readiness.json` and `preparation-validation.json`.

After root review and explicit launch authorization, the owned outer-supervisor job should invoke `python runs/ach-983/orchestrate.py --launch --root-ready-trainer-sha256 e6619efa060636509c018f2fb7fb0a2f56864e828a3b93f50a9320afb3ecbe15`. This document does not authorize launching. A lower sampled switch/failure result remains separate from greedy casualty safety and strict Raid-clock improvement; a frozen initializer is not a learned improvement.
