# ACH-1184 Dense native controller profile

Status: DONE. Root reviewed delivery on November 1, 2026; historical notes follow.

Use root's frozen `runs/ach-1179/frozen/ach-runner.exe` SHA256 `b9a7ee8163b615b7827071e4a6e540d52fd4d86478575c65c42d2c74e0c48821`, the unchanged starting actor 6de782..., and the exact slow fresh-0062 case from ACH-1174 recovery-v2. Own only NEW `runs/ach-1184/`, this page/report and status row. No Cargo, source, old evidence or case edits.

Preregister a new manifest with exactly two physical calls (profiling off then on), same scenario/simulator seed/learned actor/side and `--evidence metrics`. Freeze/hash resolved scenario/map/catalog/actor/executable inputs and use the correct CLI path rebasing before launch. `ACH_CONTROLLER_PROFILE=1` only in the profiled process; remove the variable explicitly for off. No replay captures, optimizer updates, replacements or refunds. At most one child at a time, 20-minute total wall deadline, 64 MiB output, 10 GiB free floor. Create output parent and validate exact arguments first. Retain owned terminal receipts.

Require equal final_state_hash, configuration_fingerprint and summary/action counts between the pair. The native profiler is already qualified for full per-tick semantic equivalence on two small synthetic cases; this adds a dense measurement, not universal equivalence. Report bounded stage calls/times, host residual, allocation/closest-approach/own-lookup counts, slowest steps and measured overhead. Nested inclusive times must not be summed as exclusive CPU, and absent fields stay unknown. Identify the strongest measured bottleneck; do not optimize speculative hotspots or claim tactical improvement. Compare frozen trainer reference outcomes only with explicit source-identity caveats: the runner includes the new guard authority correction, and a matching score alone does not prove identical process provenance.


## Frozen prospective pair

Manifest `runs/ach-1184/manifest.json`, SHA256 `07123123c1c0132f31fd6583794e1b9a232df87400a91f77161058f4205a4781`, 23 immutable hashes. Exact recovery-v2 fresh0062 bytes copied with portable scenario-relative input layout: seed 4743230285838713717, 159 Armada versus 228 Cortex mobiles, choke terrain. Runner `b9a7ee...` and unchanged actor `6de782...` verified. Both CLI command arrays and all scenario/map/catalog/model paths were checked before launch; output parents exist and targets are new. Off environment explicitly removes `ACH_CONTROLLER_PROFILE`; on sets only that variable to 1 from the same base snapshot. Sequential compact metrics, exactly two calls, 20-minute UTC/monotonic cutoff, 64 MiB output and 10 GiB free floor. Prior four-call equivalence result and root runner identity frozen as context; historical trainer reference retained with explicit differing-source caveat. No old input/source/campaign files edited.


## Delivered for review

Both new sequential calls completed exit 0. Exact final-state hash `2276657086927142132`, configuration fingerprint `1e2a531f05580549`, effective configuration, full summary, objective-success ticks, model/catalog/map fingerprints and 57,304 issued actions match over 13,500 ticks. All 23 immutable hashes and owned terminal receipts verified. Off: 199.187 wall / 197.500 CPU seconds. On: 199.610 wall / 197.765625 CPU seconds. Observed overhead +0.423 wall seconds (0.21%), +0.265625 CPU seconds (0.13%); one pair cannot isolate noise/order effects.

Strongest measured overall cost is world scope 147.040 seconds versus controller 41.103 and observation 10.201; world includes stepping plus team/loss/target-health accounting, whose internal costs remain unmeasured. Internal controller hotspot is combat positioning 36.015 seconds inclusive, with nested allocate-slots 19.475 and steer-travel 15.652; these must not be summed as exclusive CPU. Counters: 108,455,279 closest-approach calls, 8,304,046 own lookups, 243,964 slot requests, 15,383,692 plan-detail bytes. Route/terrain-navigation scopes did not run; times stay null. Slowest step 168.070 ms (side 0, tick 3525). No optimization or tactical benefit claim.

[Full profile report](ACH-1184-dense-native-profile-report.md), `runs/ach-1184/analysis.json` and compact metrics retain host residual, bounded stage calls/times, tick-class counts and slowest steps. Frozen older trainer reference tick/outcome match is recorded only with explicit differing-source/provenance caveats. Dense metrics equality is final/config/summary/counts only; stronger per-tick qualification remains the separate synthetic four-call gate. Exactly two calls, 398.8 seconds total and about 13.8 MB output; no retries/refunds/replacements. No native child remains active from this coordinator.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
