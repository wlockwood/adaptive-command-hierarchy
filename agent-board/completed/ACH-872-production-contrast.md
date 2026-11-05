# ACH-872: current C1 and prior-user contrast

Status: DONE final bounded contrast, 2026-10-21. Owner: Codex campaign-results helper. No promotion or further experiments.

Formation 232 is a meaningful faster-winning alternative to the current C1 file on these ordinary cases: both win 10/10, while formation totals 13,314 versus 14,724 ticks and nine versus ten losses. That is 9.58% fewer ticks across matched successes, but it adds one casualty on moderate seed 7. Its advantage is not uniformly casualty-safe. Against the prior user's fa41 policy on the four positive training Raid cases, formation wins faster in all four with equal or fewer losses.

## Exact case outcomes

All entries show ticks / side-0 losses; every run in this table succeeds. Formation results reuse ACH-870 under the identical executable and inputs.

| Case | Seed | Current C1 | Prior-user fa41, positive cases only | Formation 232 nominal |
| --- | ---: | ---: | ---: | ---: |
| Development defend eastern factory | 31 | 1,800 / 0 | not rerun | 1,800 / 0 |
| Development defend eastern factory | 43 | 1,800 / 0 | not rerun | 1,800 / 0 |
| Development raid ringed nest | 31 | 1,501 / 3 | not rerun | 1,213 / 2 |
| Development raid ringed nest | 43 | 1,513 / 3 | not rerun | 1,213 / 2 |
| Development withdraw southwest column, formation128 | 31 | 1,350 / 0 | not rerun | 1,350 / 0 |
| Development withdraw southwest column, formation128 | 43 | 1,350 / 0 | not rerun | 1,350 / 0 |
| Training favorable open-road raid | 7 | 1,351 / 1 | 1,351 / 1 | 997 / 1 |
| Training favorable open-road raid | 19 | 991 / 1 | 1,417 / 1 | 997 / 1 |
| Training moderate crossfire raid | 7 | 1,531 / 1 | 1,519 / 2 | 1,279 / 2 |
| Training moderate crossfire raid | 19 | 1,537 / 1 | 1,567 / 2 | 1,315 / 1 |

Formation is 288/300 ticks faster and one casualty better per seed on the development raids versus C1. Favorable seed 7 is 354 ticks faster with equal losses; favorable seed 19 is six ticks slower with equal losses. Moderate seed 7 is 252 ticks faster but costs an extra casualty; moderate seed 19 is 222 ticks faster with equal losses. The remaining four duration-case outcomes are unchanged. These per-case facts price the aggregate gain explicitly.

The prior-user fa41 positive cases total 5,854 ticks and six losses versus formation's 4,588 ticks and five losses: 1,266 fewer ticks over four successful pairs. All four have equal losses except moderate seed 19, where formation saves one. This does not establish casualty-safe superiority over fa41 on all development cases; fa41's six development cases were not rerun by this task.

All fourteen new C1/fa41 runs have zero rejected actions and zero actor/referee completion disagreements. C1 completes 10/10 and fa41 completes its 4/4 positive cases. Raw mixed failure/success timing was not used to calculate the matched C1 or fa41 speed comparisons above.

## Frozen provenance and budget

Copied the same runner qualified under ACH-870: SHA-256 `a6b9e0371403ce5cd2824d7e0af9779510f72dff2443a703c8e826e5f2c99556`. Every comparison against formation verifies identical executable identity, embedded build identity, case configuration except model/resource paths, unchanged side 1, and equal map/catalog content fingerprints. These are exact same-build comparisons, unlike the broader historical control reuse in ACH-870.

Models copied into this task's evidence directory:

- Current C1: `models/platoon/coordinated-ppo-2026-10-20.json`, SHA-256 `c1f4d116a0cea56739afc9d24627b4fb72ef38cc1c82ae68b3be3c8001bff859`.
- Prior-user policy: `models/platoon/geometric-headroom-candidate-2026-10-20.json`, SHA-256 `fa41e63c6059ce75f621e6804f4e63afd346c91d0b61d7933babe0d005259b2a`.

All cases use nominal prediction, Assigned travel formation and default All mask, with model override on side 0 only. Frozen scenarios/map/catalog match ACH-870 exactly; no NoScreen or Line variant was introduced. Fourteen ordinary episodes ran with at most two native workers. Full replay/action/decision/manifest artifacts are retained.

Outputs occupied 596,506,162 bytes before the small matrix/comparison/report additions, below the 751,619,276-byte (0.7 GiB) cap. Free space remained 1,786,560,512 bytes after execution, above the 1 GiB headroom guard. No other evidence or files were deleted. No source/build/production configuration was changed, no assessment or transfer cases were inspected, and no model was promoted.

## Disposition

Formation 232's nominal competence is supported against the actual C1 file and the prior-user positive controls. Keep it an explicit candidate with the moderate-seed-7 casualty regression visible. A future decision about replacing a production model must specify whether that regression is acceptable and satisfy the remaining qualification scope; this task makes no replacement or broader safety claim.

Evidence: [fourteen outcomes](../../runs/ach-872/matrix.json), [exact formation comparisons and parity checks](../../runs/ach-872/formation-comparison.json), [freeze/model/resource/budget receipt](../../runs/ach-872/freeze-receipt.json), [pilot script](../../runs/ach-872/pilot.py).
