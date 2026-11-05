# ACH-973: C1 favorable7 extra casualty

Complete; ownership returned. **MissionTargetFirst's extra casualty is real within the common capture window, not an unequal-endpoint artifact.** The sequence supports firing/priority changes preceding a damage-and-route cascade. It does not establish which projectile hit which target or justify a new mechanic.

The originally specified ACH-905 favorable7 full Off replay was absent. Existing ACH-872 favorable7 was rejected: its configuration lacks separated transit and its1351-tick final hash differs from the retained1345-tick Off metric. Root explicitly corrected authorization to **exactly two** fresh full captures, Off and MissionTargetFirst, on the frozen ACH-967 runner. No mismatched replay was substituted. Both jobs were declared before outcomes, ran sequentially and observed actual exit zero.

| C1 favorable7 | First objective success | Episode end | Own losses | Goal / actor | Rejects / disagreements |
|---|---:|---:|---:|---|---:|
| Off | 1342 | 1345 | 1 | Pass | 0 / 0 |
| MissionTargetFirst | 1329 | 1333 | **2, fails cap1** | Pass | 0 / 0 |

Each full capture exactly matches its ACH-971 compact summary, first-success clock, native final hash, resolved configuration except resource paths/unchanged default omissions, and map/catalog fingerprints. Off additionally matches the original ACH-905 metric. No f32 approximation was needed. The common observed horizon is **0..1333**.

The additional loss is Pawn **4294967297**: On first takes damage at1164 and dies at1254. Off first takes damage at1284 and remains alive through1345. At1253, On has **0.9997HP at (2578.84,869.93)** while Off has **370HP at (2416.14,823.61)**; at1254 On disappears while Off still has370HP. Thus this failure is already visible well before either original objective-success endpoint. The shared scout dies at141 in both arms.

| Earliest measured difference | Tick | Observed fact |
|---|---:|---|
| Native state hash | 931 | Follows first emitted preference at930; includes preference state, not necessarily damage |
| Friendly weapon aim | 1032 | Rocket7299 weapon heading0.63332 Off versus0.71416 On |
| Friendly launch counter | 1036 | Rocket7299 cumulative launches2 Off versus1 On |
| Enemy combat health | 1048 | Enemy Pawn7300 HP360.982 Off versus370 On |
| Lab health | 1050 | HP2468.983 Off versus2454.137 On |
| Native movement actions | 1110 | First side1 movement-action difference; friendly movement actions first differ1125 |
| Enemy position/body heading | 1111 | Pawn7300 positions/headings diverge |
| Friendly position/body heading | 1126 | First friendly position and body-heading differences |

The first tiny friendly HP difference also appears at1111 (Blitz7298:544.70636 versus544.70660), after the earlier enemy/lab damage differences. The measured order is preference/aim/launch, then damage, then movement divergence. This argues against an initial route difference as the trigger; changed combat results can subsequently alter enemy movement, friendly positioning and exposure. It remains an arm-level causal diagnosis, not shot-level attribution.

Native requested preferences differ from the global CP focus. At930 Rocket7299 requests the lab while global focus is the lab. At1035 Blitz7298 requests **lab7302 while global CP focus is enemy Pawn7300**; at1065 Pawn7296 likewise requests the lab despite that Pawn focus. At1080 Blitz7298 falls back to enemy Pawn7300. At1095 the eventual casualty Pawn7297 requests the lab while global focus remains enemy Pawn7300. All14 native preference actions and their latest selection-event context are preserved in `diagnosis.json`. A request/acceptance is not a launch, and the event's global focus is not every unit's requested target.

Enemy Pawn7300 dies at **1182 Off**, but survives through On's1333 end; at1254 it still has269.85HP On and is absent Off. Meanwhile lab health is lower On: at1100 **1898.34 versus2138.85**, at1200 **1085.62 versus1559.59**, and at1254 **460.29 versus994.15**. This is consistent with the proposed lab-versus-defender tradeoff, but the replay does not expose chosen shot targets.

Actual launches over the **same0..1333 window**:

| Unit / definition | Off | MissionTargetFirst |
|---|---:|---:|
| Own7296 / Pawn | 72 | 72 |
| Own7297 / Pawn, extra casualty | 84 | 56 |
| Own7298 / Blitz | 79 | 59 |
| Own7299 / Rocket | 4 | 4 |
| Own7303 / scout | 3 | 3 |
| Enemy7300 / Pawn | 37 | 65 |
| Enemy7301 / Blitz | 30 | 63 |

All original friendly shooters launch in both captures. The On enemy defenders' greater launch counts and surviving Pawn are consistent with increased hostile exposure; they do not assign the fatal projectile to a particular defender. Whole-episode counts and first-damage/death times are also preserved separately. No conclusion depends on Off survival beyond its own terminal tick.

Root-viewable replays: [MissionTargetFirst](../../runs/ach-973/full/C1-favorable7-on/replay.html), [matched Off](../../runs/ach-973/full/C1-favorable7-off/replay.html). Native damage/position/launch milestones and every relevant request/global-focus pair are in `runs/ach-973/diagnosis.json`. `parity-results.json` asserts both full/compact identities; `final-audit.json` records corrected scope, source/input/runner/reference closure and the common-horizon extra death.

Manifest SHA-256 `69874ba43d5036250cd5437979e9a87281945b1b756a1b6cbd84c45f618d9be0`; reviewed execution script `b09a58c8afc951360e93cd95d151c71f9ea6ff4ae2e52354b28792c0016a6757`. Runner remains `47235dd24601b77128c51481fbadb4e9e59d29b9090a76957aba230d207b5e16`, source archive `e2753bc05f9a9abf9c5d3269d8ec13fbe987231ac496ca34e881818dd817c6c9`; all223 bound source members plus model/input/reference/runner hashes closed after execution/analysis. Actual full output **63,958,437 bytes**, below the corrected110MB forecast; completion free space **1,256,099,840 bytes**, above1GiB. One diagnostic worker ran with no ACH-966 archive-qualification overlap. No809 cache, source, model, default, training input or prior evidence was changed; no cases beyond the corrected two were run. C1 MissionTargetFirst remains rejected by the unchanged casualty gate.
