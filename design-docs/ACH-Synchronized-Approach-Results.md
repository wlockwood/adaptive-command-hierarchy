# Experimental synchronized approach: ACH-809/811

Mixed-speed platoons can now pace an aggressive raid approach using their own speed, range and current shared observations. Fast members wait at legal current positions while slower support advances; already firing or exposed units proceed. This is opt-in `combat_execution: "synchronized"`, alongside unchanged Historical and default Coordinated execution. The running PPO campaign stays on its frozen Coordinated executable and inputs.

Claude's [scratch probe](../agent-board/completed/ACH-809-report.md) measured reduced arrival spread and improved concurrent firing opportunities across training/development and authored perturbed cases. It did not establish a general raid-goal gain. Pacing delays the first shot and cannot make an outgunned force win. The best-looking authored medium-force success gain disappears under start-position perturbation. Those limits govern the integration; no default or model promotion is claimed.

Root integrated the recommended fixed constants and removed every global experiment override. Only live nonlegacy Direct/Pincer named-target raids with Reposition permission activate it. Mission revision, withdrawal, terminal state, bounds, detached members, stalled support and a finite 45-second hold cap release waits. A released member is not held again when it or a temporarily missing peer rejoins. Command authority and the original formation destinations are preserved. [Implementation report](../agent-board/completed/ACH-811-report.md), [review resolutions](../agent-board/completed/ACH-812-resolution.md).

## Final ordinary development comparisons

Five portable [authored approach probes](../examples/approach-probes/README.md), two training raids and one development raid, two seeds each. No assessment/transfer input was used for selection or tuning. Final executable comparisons plus the frozen pre-change Coordinated controls comprise 48 ordinary runs; intermediate exploratory reruns are not additional independent evidence.

| Measurement | Coordinated | Synchronized |
| --- | ---: | ---: |
| Factory goals | 10/16 | 10/16 |
| Blue losses | 56 | 46 |
| Rejected engine actions | 0 | 0 |

`focus-medium`, seed 7 becomes a win with two rather than four losses. `focus-art`, seed 7 becomes a failure with the same three losses. The two original hard training raids still fail. Seed repetition and the shared authored geometry limit independent evidence. These results support a useful mechanism experiment, not superior offensive competence.

Four independent diagnostic traces replay all recorded actions and verify every native state hash. For `focus-medium`, seed 7, peak main-force geometric range overlap rises 2 -> 4 and distinct combat shooters in 60 ticks rise 2 -> 3, while the first main-force combat shot moves from tick 523 to 1067. For development `raid-ringed-nest`, seed 31, the shooter peak rises 5 -> 6 while first fire moves 453 -> 729. Native geometric range omits other firing gates; launch counters do not attribute impact damage, and a removed unit's final launch can be absent. All six main units eventually fire in both ringed-nest controls.

## Compatibility and verification

All 16 final ordinary Coordinated cases match frozen controls byte for byte in actions, decisions, referee state hashes/outcomes and summaries. The three earlier full Historical/shared-engagement/asset-defense raid qualifications likewise retain all 2,160 hashes and identical artifact content. Merely selecting Synchronized has no execution effect for Legacy, Screen, Regroup, defense or withdrawal; native tests cover those cases, including fixed Direct/Pincer defense.

New manifests explicitly pin each side's mode and use executor identity `deterministic-five-modes-synchronized-approach-v5` for the experiment. Version-2 fingerprints include that identity. Earlier recordings remain inspectable. A CLI override changes only the selected side and is refused in inspect/comparison commands, where a matched executor pair must be declared through inputs.

Verification: 369 Rust workspace tests, strict all-target Clippy, formatting, release build and 16 viewer tests pass. Focused module and runtime tests verify exemptions, authority replacement, disabled-path clearing, unknown/imprecise contacts, cohort release, stalls and finite hold duration. [Qualification receipt](qualification/2026-10-20-synchronized-approach.json).

```powershell
cargo run --release -p ach-runner -- --scenario examples/approach-probes/focus-medium.json --seed 7 --out runs/approach-control
cargo run --release -p ach-runner -- --scenario examples/approach-probes/focus-medium.json --seed 7 --combat-execution synchronized --out runs/approach-synchronized
```

Open the generated `replay.html` files. Root's qualified versions are `runs/ach-811/final/focus-medium-7-current/replay.html` and `runs/ach-811/final/focus-medium-7-synchronized/replay.html`. No new browser rendering is claimed for this feature; the viewer model checks and ordinary replay export pass.

Next: [ACH-813](../agent-board/completed/ACH-813-support-fire-lanes.md) diagnoses late support fire and tests lateral firing positions only if friendly obstruction is demonstrated. Engagement viability against a stronger force remains a separate prerequisite for promotion. The current learned weights remain unpromoted, and Synchronized has not been qualified with learned-policy interaction or full BAR.
