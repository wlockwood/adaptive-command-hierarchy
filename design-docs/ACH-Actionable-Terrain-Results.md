# Actionable terrain implementation checkpoint

Work window: October 24–25, 2026. This continues the approved terrain/outpost plan. The next major goal is **trainable terrain decisions that change real movement and combat**, followed by the first constructor-built extractor outpost. The current overnight learners retain their frozen runtimes and October 25 07:00 Pacific cutoff. Check that both controllers have actually exited before starting another full-worker campaign.

## Implemented

- Optional persistent terrain routes now execute behind the hierarchy's mission, owner, epoch, deadline and movement limits. Public movement masks, actual movement class/body size and actor-known own structures constrain paths. A waypoint never replaces the final objective. Unknown facts remain explicit. Defaults are off.
- Shortest and disclosed-threat-priced alternatives have bounded searches, proof-checked cached paths, fair admission and deferred price refresh. Hundreds of units can continue valid paths while the search budget admits other units. Intermediate destinations receive spacing checks; a native review found and repaired late queue holds that invalidated earlier moving destinations. Recovery checks cover the whole segment and allow outward recovery from existing close positions.
- A separate shared route model has 31 inputs and two masked actions. Greedy inference and a tested caller-drawn sampler exist. **There is no route gradient trainer or trained route model yet.** Existing PPO still learns four platoon plans; it does not silently train routing, individual unit micro or construction.
- Claude's optional native elevation mechanics and primary-mount projection are integrated. Firing-station allocation checks candidate ground height and known target aim height after displacement. Uncertain contact positions are unknown. Height-aware stations retain their checked destinations while scalar route/transit guards cannot certify the asymmetric engagement band. Native per-mount firing remains authoritative.
- Optional idle hull alignment is wired per side. A source-backed native fixture proves an idle legrail can turn and shoot a rear ground target when enabled. Armart already has yaw-limit hull alignment and remains identical with this additional policy off/on. The new policy is beyond Recoil's restricted-turret behavior, not an engine-parity claim.
- Training has opt-in initial phase fusion, priority submission with canonical reduction, and one-second activity telemetry. Controller capability checks and frozen settings prevent accidental upgrades of existing campaigns. Replay range circles are labeled as nominal references.

## Measured training throughput

Both comparisons used frozen inputs, a fixed arm order and one PPO update. Concurrent campaigns and deliberately selected exposed cases limit generalization. The arithmetic check compares 14 actor, critic, optimizer, RNG, reference, selection and accounting fields exactly.

| Comparison | Separate/input order | Separate/priority | Fused/priority | State equality |
| --- | ---: | ---: | ---: | --- |
| 16 training + 4 development cases, 8 workers | 5.416 s | 5.239 s | 2.819 s | All 14 fields equal |
| Larger tails: 12 training + 4 development cases, 16 workers | 609.30 s | 609.92 s | 310.84 s | All 14 fields equal |
| Final v7 build: same small 120-episode comparison | 6.787 s | 6.164 s | 3.194 s | All 14 fields equal |

Priority ordering alone did not improve the larger comparison. Merging the three independent initial phases removed two costly barriers without changing episode counts or learned state. This is measured batch throughput, not a promised day-scale speedup. A final-build 120-episode parity requalification is recorded separately under `runs/ach-1080/performance-v7-results`.

## Routing qualification

The frozen v6 matrix contains 32 cases crossing four topology families with four size bands in each train/development partition: 2–126 mobile units per side. It uses equal mobile counts as a geometry diagnostic; **it is not resource-balanced teaching data**. All 32 construction checks passed. The matrix includes 96 complete-match calls, four preselected truncated captures and two historical controls: 134 calls total.

| v6 arm | Completed matches | Wall timeouts | Attacker successes |
| --- | ---: | ---: | ---: |
| Off | 29 | 3 | 13 |
| Shortest | 32 | 0 | 14 |
| Safer | 32 | 0 | 14 |

Do not compare these totals as an unbiased win-rate estimate: three Off outcomes are missing, force values vary, and casualty totals differ substantially. Among the 29 complete matched pairs, Shortest rescues two cases and regresses one; Safer rescues two and regresses two. Faster simulation can also result from losing units early. Neither routing preference qualifies for broad training or promotion.

The later v7 comparison repairs a demonstrated allocation defect: at tick 1860, case 08 issued two route destinations 57.21 units apart although combat positioning required 149, observed units were 326.07 apart, and its outgoing destinations were 288.18 apart. This proves commanded convergence, not a collision or casualty cause. In the separate 31-call comparison, all native calls complete with zero rejected actions. Across its 16 fixed route arms, three previously losing arms win and three previously winning arms lose. The 121-unit threatened-choke Safer case changes from failure with 120 losses to success with 74 losses; a large own-structure Shortest case regresses. The repair fixes a mechanism; it does not establish broad tactical superiority. Earlier failures stay on record.

An additional capture audit checks 7,968 reported moving segments against queued holds at exact sampled own-pose ticks, with no minimum-spacing violations in that scope. It skips 234 decision ticks whose poses were not sampled, and does not establish command acceptance or continuous spacing between all moving bodies. Assigned-destination spacing and recovery from queued holds are narrower guarantees than maintaining a platoon formation through every choke. Receipt: `runs/ach-1080/station-hold-audit.json`.

Two native model checks use hand-authored inference references, not trained weights. A zero model chooses Shortest and matches its exact final hash and summary in both singleton cases. A model biased toward the second candidate can differ from the deterministic Safer mode: that mode additionally requires measurable threat reduction and a bounded detour before choosing the alternative. On the exposed own-structure singleton, the biased reference succeeds at tick 2347 while deterministic Safer times out at 15900. This is a useful future learning opportunity, not evidence of learning or a qualified general policy.

Native manifests, inputs, receipts, comparisons and captures are under `runs/ach-1080/native-v1` through `native-v7`. A three-timeout matrix exits unsuccessfully as a qualification harness even though every completed native process returned zero. Timeouts are not relabeled completed defeats. The two v6 historical default controls match their previous exact final hashes and summaries.

## Elevation and weapon checks

An unchanged six-unit Armada export has no unresolved sources. Continuous-slope comparisons preserve real health, damage, resources, sensors and movement stats. In the corrected mechanism fixture, armart's first shot occurs at tick 538 with nominal reach, 520 downhill with height-aware reach, and 548 uphill with height-aware reach. Downhill destruction completes at tick 2635 nominal versus 2617 height-aware; uphill at 2761 versus 2773; flat at 2635 in both. Actual outcomes and captures are retained. Pawn cylinder targeting stays unchanged across these height comparisons. Beam-laser controls have their own range and obstruction behavior; uphill Warrior failures remain failures.

The first three fixture versions exposed authoring mistakes or confounds: missing trusted destruction evidence, stepped-cliff obstruction, and inherited maps missing the selected bot movement layers. All results are retained and unsuitable as teaching evidence. V4 explicitly supplies every selected movement class and uses a continuous height ramp; its open masks isolate range integration rather than validate real slope traversal.

The full 43-unit elevation export still needs [ACH-1090](../agent-board/completed/ACH-1090-elevation-export-nil.md): Lua `nil` must mean an absent field rather than `float(None)`. The six-unit mechanism export does not establish full-faction catalog qualification. The primary-mount approximation does not combine all mounts or certify a shot through terrain.

## Replays and verification

Selected full captures were opened in Chromium, played, stepped and inspected alongside native shots, HP and command logs. The review distinguishes actual movement/shot evidence from apparent density in a screenshot. For example, at tick 2400 the crowded-looking route capture has only one friendly pair below 96 units, as does its Off counterpart; the allocation defect was established from issued commands instead.

Useful local review captures:

- [34-unit choke approach, latest Shortest](../runs/ach-1080/native-v7/result-capture-08-train-threatened_choke-shortest/replay.html), with its [v6 Off baseline](../runs/ach-1080/native-v6/result-capture-08-train-threatened_choke-off/replay.html): deliberately truncated at 3600 ticks; inspect movement and spacing rather than grade the final mission.
- [26-unit own-structure encounter, latest Safer](../runs/ach-1080/native-v7/result-capture-25-development-own_structure-safer/replay.html): another truncated diagnostic, with losses retained.
- [Completed deterministic Shortest success](../runs/ach-1080/completed-captures-v1/result-own-structure-shortest/replay.html) and [completed deterministic Safer failure](../runs/ach-1080/completed-captures-v1/result-own-structure-safer/replay.html): the same singleton input and current build, shown through their full outcomes.
- [Model-selected alternate route to the named asset](../runs/ach-1080/native-v7/result-policy-01-learned-safer/replay.html): successful exposed singleton; the model is hand-biased, not trained.
- [Height-aware downhill armart](../runs/ach-1080/elevation-v4/result-armart-downhill-recoil/replay.html) and [uphill armart](../runs/ach-1080/elevation-v4/result-armart-uphill-recoil/replay.html): real shots and witnessed target destruction with source stats.

Fresh checks: 999 ACH workspace tests and 641 MiniBAR tests pass, strict workspace Clippy passes, 32 navigation and 13 route-policy checks pass, six routing-generator tests and 27 outpost-generator tests pass, and the viewer model checks pass. `cargo fmt --all -- --check` still reports four formatting differences in the frozen sibling MiniBAR `catalog.rs` and `engine.rs`; ACH formatting is clean. Source/read-only review found and helped fix the height-band, target identity, uncertain-contact and late-hold issues. It found no remaining concrete defect in the new masked sampler.

Receipts: `runs/ach-1080/workspace-v7-final.log`, `native-full-tests.log`, `clippy-v7-final.log`, `native-v7-results.json`, `route-scale-results.json`, and `performance-v7-results/comparison.json`. Three v7 historical controls, including the old mobility case, preserve exact default hashes and summaries.

After verification, root removed only the rebuildable shared Rust debug incremental cache while Cargo was idle. Disk free space increased from 18.25 to 28.54 GB (decimal); source, test binaries, checkpoints, inputs, failed results and review replays remain intact. The checked cleanup path and before/after values are in `runs/ach-1080/cache-cleanup-receipt.json`.

To reproduce a current Shortest replay into an unused directory:

```powershell
runs/ach-1080/native-v7/ach-runner.exe --scenario runs/ach-1080/native-v7/policy-01-shortest.json --out runs/my-route-replay --evidence full
```

Use `policy-01-safer.json` or `policy-01-learned-safer.json` in the same directory for the deterministic Safer or hand-authored model reference. An Off singleton is `runs/ach-1080/native-v1/01-train-own_structure-off.json`. These frozen local scenarios contain absolute paths to their preserved inputs. For fresh portable bundles and the `off` / `shortest` / `safer` options, use the [routing construction guide](../examples/bar-terrain-routing/README.md). Model inference is enabled by `terrain_navigation: learned` plus a separate typed `terrain_route_model`; it does not activate a trainer.

## Next implementation goal

[ACH-1092](../agent-board/ACH-1092-route-learning-readiness.md) proposes one designated mover and one effective route intervention per episode, a separate two-action actor and optimizer, exact sampled-decision transport, and a frozen Shortest continuation/reference. Cached frames must not duplicate learning credit. Deterministic first-choice comparisons must show useful headroom before gradients or a long route campaign.

For outposts, [ACH-1087](../agent-board/completed/ACH-1087-outpost-readiness.md) narrows the next vertical slice to one owned constructor building one extractor, attributable first income, then armed defense of that exact completed asset. Claude has [ACH-1091](../agent-board/completed/ACH-1091-outpost-outcome-contract.md) for the pure evidence/accounting contract. Native Build/cancel transport, builder leases, project events and phase handoff remain unimplemented. The prepared outpost curriculum is explicitly not runnable construction training.

Existing platoon training can use the improved throughput controls **in a new frozen campaign**; see the [training guide](../examples/bar-procedural-training/README.md). A launch-disabled 32-worker, 128-case campaign is prepared at `runs/ach-1080/fused-campaign-ready`, with an October 26 07:00 Pacific cutoff. It records an immutable snapshot of the default bootstrap actor as its starting policy; subsequent PPO updates can change the actor. It starts fresh critic/optimizer/RNG state and does not inherit either running learner. There are no batches and no controller lock. To launch it after confirming both current controllers have exited, while leaving the terminal open:

```powershell
python -B tools/run-procedural-training.py --resume runs/ach-1080/fused-campaign-ready
```

To continue an overnight learner's actor instead, review its final checkpoint and create a different fresh campaign with `--initial-policy`; do not edit the prepared campaign's frozen inputs. The controller stops below 10 GiB free space or at its artifact cap. A day of terrain-route or outpost training is not justified by this checkpoint. No new long campaign, production promotion or live learner modification was performed.
