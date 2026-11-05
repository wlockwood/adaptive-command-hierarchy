# ACH-978: bounded sparse-exploration temperature probe

**Complete. All four trainer exits and the owned outer exit were 0. ACH-979 final no-blocker review is accepted. No extension or promotion.**

The four64-update jobs completed 3,276 native episodes / 4,828,979 ticks, then all160 declared greedy cells (130 new compact runs,30 exact within-runner reuses). All goals and actors completed, with zero rejects/disagreements. Both default controls matched all64 legacy history rows and raw0/32/64 weights exactly; allten initializer physical controls matched. The225-source-member/binary/input/frozen-script closure passed.

Cooling reduced sampled chosen-action changes and failures, but both arms missed both preregistered thresholds: median<=6 and qualified failure rate<=1%. Action changes do not measure physical stops or accepted-plan transitions.

| Arm | Temperature | Switch median | Qualified failures /384 |
|---|---:|---:|---:|
| GAE | 1 | 16.5 | 11 (2.86%) |
| GAE | .25 | 12 | 7 (1.82%) |
| InitialReference | 1 | 23 | 41 (10.68%) |
| InitialReference | .25 | 10 | 6 (1.56%) |

No changed cooled actor passed allten casualty budgets and improved the six-Raid first-success sum below7,077. Cooled Reference raw64 was safe but slower:8,998 (+27.14%). Every dev-selected actor violated a casualty budget.

| Job | Raw32 Raid sum / unsafe cases | Raw64 Raid sum / unsafe cases | Selected iteration: sum / unsafe cases |
|---|---|---|---|
| T1 GAE | 7260 / R31,R43,M7,M19 | 7787 / R31,R43,M7,M19 | 2:6964 / M7 |
| T1 Reference | 9659 / M7,M19 | 8109 / F19,M7,M19 | 62:7121 / F7,F19,M7,M19 |
| T.25 GAE | 7598 / R43,F19,M7,M19 | 8309 / M7,M19 | 52:7095 / M7,M19 |
| T.25 Reference | 8506 / R31,R43,M7,M19 | 8998 / none | 26:7334 / M7,M19 |

R=ringed dev31/43; F=favorable train7/19; M=moderate train7/19. Unsafe fails either initializer or production C1 per-case casualty cap. Raw0 is unchanged and safe at7,077. Sampled qualified failures and greedy casualty failures are distinct metrics; all cell outcomes/caps remain in qualification/results.json.

Mean update approximate KL / clip fraction changed from .002380 /3.253% to .002331 /2.894% for GAE, and .004210 /4.555% to .001860 /2.007% for Reference. Each cooled row included schema1/T.25/six episodes and reconciled switches, unforced/deviation and advantage/reference counts.

Zero-centering was observed but rare: cooled Reference had2/384 exact-zero reference-delta episodes (T1:0/384). Raw-zero advantage affected212/46,923 eligible actor samples (0.452%); all212 became positive after standardization, none negative. Cooled GAE had no raw-zero samples. This does not establish centering as the dominant bottleneck; no E2b change was made. Default T1 intentionally omitted the new monitor, so its standardized-zero counts are unavailable.

[Tracked qualification receipt](../../design-docs/qualification/2026-10-21-temperature-probe.json). Detailed frozen evidence: runs/ach-978/qualification/results.json, decision-summary.json, sampled-mechanism.json, default-parity-results.json and post-run-audit.json. The latter's earlier provisional status is historical; review-resolution.json binds final acceptance.

## Preserved preparation scope

Four fresh64-update jobs reused ACH-966 coverage, seed67, formation232 initializer, rewards, train7/19 and dev31/43 with shared-fire Off. Wave1: two omitted/defaultT1 arms; only both actual exits0 plus exact parity allowed Wave2's twoT.25 arms. Qualification began only after allfour actual exits0. Max2 workers per wave,100MiB task cap,1GiB free floor. The owned supervisor used Popen.wait(), not process disappearance.

Default comparison excludes only elapsed_seconds, episodes_per_second, eta_seconds and ticks_per_second, and explicitly normalized scenario paths. No learning numeric field is ignored; raw0/32/64 must be byteexact. Selected64 actors bind their own checkpoint best_actor, not the final2048 selected actor1742. Immutable input-manifest/readiness/frozen scripts retain the full preparation declaration and source/build identities; earlier prepared-awaiting-approval wording is superseded by actual completion.

This is exploratory development rehearsal with familiar translated-ringed coverage, not held-out generalization. No assessment/transfer inspection, hard cases, full captures, extension or promotion.
