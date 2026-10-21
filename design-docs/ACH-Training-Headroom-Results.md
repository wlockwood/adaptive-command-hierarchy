# Positive Raid training and PPO observability

The repaired v8 executor now has two separately authored, contested positive Raid training cases and opt-in per-episode/PPO diagnostics. The matched seed47 experiment substantially improved development-goal retention during training, but did not establish a stronger selected model. Existing selected weights remain unchanged and unpromoted.

## What changed

`examples/bar-formation-combat/ppo-headroom.json` adds favorable open road and moderate crossfire to the six-family formation-arrival control. The original friendly forces, factory destruction goal, deadlines, map, sensors and source-backed unit values are unchanged. Each new case removes the two explicitly listed defending Centurions. Original hard encounters remain intact and in training; development scenarios and seeds remain identical. [Fixture provenance](../examples/bar-formation-combat/training-headroom-provenance.json) and [30-control probe](../agent-board/completed/ACH-835-training-headroom.md) distinguish the new problems from the originals. Native integration tests confirm advancing Pincer wins four case/seed combinations with casualties while Regroup fails the same four.

The `diagnostics` flag reports actual sampled training outcomes by scenario/seed, losses, target damage, forced/unforced plan counts, entropy and switching, plus raw actor advantages, critic targets/MSE and post-update sampled KL/clipping. It consumes no RNG draws and changes no reward or optimizer equations. A two-update native test checks exact actor, critic, Adam states, RNG and selected-model parity with diagnostics enabled/disabled; both models actually change between updates. [Definitions](../agent-board/completed/ACH-836-ppo-observability.md) and [independent review](../agent-board/completed/ACH-836-review.md) record numerical and coverage limits.

## Matched 128-iteration results

Both runs use the same frozen diagnostic executable, seed47, initial selected policy, gamma=lambda=1, two workers, four epochs and batch size64. Only the extra two training cases differ. Development remains three families with seeds31/43.

| Measure | Six-family control | Eight-family headroom |
|---|---:|---:|
| Iterations with all six development goals | 24/128 | 125/128 |
| Last32 iterations with all six development goals | 7/32 | 32/32 |
| Final actor development goals | 6/6 | 6/6 |
| Selected best iteration | 7 | 0 (initial actor) |
| Best development score | 1019.2865 | 1018.7410 |
| Total native ticks, including baselines/development | 3,920,128 | 4,608,963 |
| Total episodes | 2,358 | 2,874 |

Headroom sampled training wins: favorable open road234/256, moderate crossfire204/256; final32 iterations62/64 and55/64 respectively. All sampled Defend and formation128 Withdraw episodes succeed with zero losses in both configurations. The diagnostics confirm that original training crossfire never succeeds in either run (0/256 each), while original open road has0/256 control and1/256 headroom. Easier cases improve access to successful Raid trajectories; the original hard cases are still exposed failures.

Retention is not tactical dominance. Headroom takes more losses on the original hard raids while attempting to attack: crossfire1164 vs259 cumulative losses; open road783 vs323 over256 sampled episodes each. Neither configuration improves the initial six-of-six development goal count. The headroom best remains the initial policy, while the control finds a slightly higher development score. These are one-seed, equal-iteration experiments with different batch episode/trace counts and therefore different optimizer work; they do not isolate positive examples from all effects of greater training exposure or establish broad generalization.

Five ordinary current-actor128 playbacks additionally confirm both development Raid seeds succeed under headroom, its two new training raids succeed, and control development Raid31 succeeds. Headroom losses are4/5 on development31/43 and3/4 on the two training cases. Zero orders are rejected. The final actor is consequently retained only as experimental evidence, not installed as a stronger bot.

## Continuing work

`runs/formation-headroom-ppo-2026-10-20` is a new frozen8192-iteration campaign with diagnostics and the two positive cases. Its source archive, executables, config, inputs and initial model are hashed in `launch.json`; it remains separate from the still-running4096-iteration six-family control. Future source repairs require another identity. Inspect per-family success, losses and development retention rather than comparing aggregate training scores across different case sets.

The remaining physical crossing audit is ACH-837/838: UnitId-only flank assignment can exchange already-separated units across the approach axis. That repair is not included in these frozen learning results. Assessment/transfer tuning and model promotion remain deferred.

Verification:437 workspace tests, strict workspace Clippy, formatting and release build pass. [Machine receipt](qualification/2026-10-20-training-headroom.json) preserves both immutable launch manifests, history hashes, per-family counts and all five ordinary summaries.
