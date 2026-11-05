# ACH-968: mission-target priority native diagnostic

**Complete; all declared control-parity and single-case diagnostic gates pass. Ownership returned.** Three authorized captures ran sequentially with observed process exit zero. MissionTargetFirst completes the objective at **1414 with two recorded losses**, versus Off **1508/three** and CurrentCombatFocus **1638/four**. This is a promising bounded C1 ringed43 result, not general qualification, promotion or a training result. ACH-966 continues independently and unchanged.

| Mode | Goal / actor agreement | First objective success | Episode end | Side 0 losses | Rejects / disagreements |
|---|---|---:|---:|---:|---:|
| Off | Pass | 1508 | 1513 | 3 | 0 / 0 |
| CurrentCombatFocus | Pass | 1638 | 1639 | 4 | 0 / 0 |
| MissionTargetFirst | Pass | **1414** | **1417** | **2** | 0 / 0 |

MissionTargetFirst is 94 objective ticks earlier than Off and 224 earlier than CurrentCombatFocus, while respecting the original ≤1508 clock and ≤3 casualty gates. Off matches **every native hash, entire summary, objective clock, raw action bytes and primary decisions** against both ACH-963 Off and ACH-905. CurrentCombatFocus matches those same fields exactly against ACH-963 On. Mandatory parity is asserted before completion. No reference build/source identity equality is assumed.

| Lab health at exact replay tick | Off | CurrentCombatFocus | MissionTargetFirst |
|---|---:|---:|---:|
| 1305 | 1669.71 | 1654.44 | 1359.03 |
| 1320 | 1532.57 | 1516.00 | 1301.82 |
| 1335 | 1382.28 | 1429.32 | 1238.47 |
| 1500 | 126.06 | 453.79 | Destroyed at 1414; no 1500 frame |

The predeclared lower-health-after-1320 prediction passes: MissionTargetFirst has lower observed lab HP at 1335, and the lab is already destroyed before 1500. The episode ends at 1417, so the requested 1500 frame is correctly marked unavailable rather than fabricated. Together with unchanged controls, this supports the bounded mission-priority hypothesis at the policy-interaction level; it does not identify which projectile hit which target.

CurrentCombatFocus emitted 23 native preference actions (one lab set, 18 other-contact sets, four clears) and 110 selection events. MissionTargetFirst emitted 19 (ten lab sets, five other-contact sets, four clears) and 95 selection events. The event's global `focus` remains the CP focus and must not be read as every shooter's actual request target; native emitted preference targets are extracted separately. Mission versus Current first differs in native state hash at 1081, after the existing request cadence at 1080. Mission versus Off first differs at 1036. Native hashes include more than visible damage and are not a claimed first-shot clock.

Actual per-unit launches, measured from `shots_fired` increments over each complete capture:

| Unit / definition | Off | CurrentCombatFocus | MissionTargetFirst |
|---|---:|---:|---:|
| 4294967296 / armpw | 50 | 50 | 53 |
| 4294967297 / armflash | 63 | 76 | 42 |
| 4294967298 / armrock | 5 | 6 | 4 |
| 4294967299 / armwar | 17 | 29 | 14 |
| 4294967300 / armpw | 65 | 66 | 62 |
| 4294967301 / armart | 5 | 6 | 4 |
| 4294967307 / armflea | 3 | 3 | 3 |

All seven original friendlies launch in every capture, including the scout and front-limited artillery. Different episode lengths make total launch counts unsuitable as firing-efficiency or target-attribution evidence. Mission's recorded deaths are scout 7307 at 155 and Pawn 7300 at **1389**, earlier than that Pawn's Off/Current death at 1413. Pawn 7296 dies at 1344 in both controls but remains alive through Mission's 1417 end. Blitz 7297 dies at 1573 only in Current; neither earlier terminated capture proves its survival to that later tick. Loss comparisons retain the unchanged original end conditions and this terminal-horizon limitation.

Execution bound runner SHA-256 `47235dd24601b77128c51481fbadb4e9e59d29b9090a76957aba230d207b5e16` and source archive `e2753bc05f9a9abf9c5d3269d8ec13fbe987231ac496ca34e881818dd817c6c9`. All **223 members (149 ACH, 74 native)** were verified against both archive and actual isolated/native source files, then source/input/model/reference/runner closure was checked after execution and final analysis. Reviewed pilot and input-manifest hashes remained unchanged. Execution manifest SHA-256 is `09303570f181642d3190f5ec25198d8328577b12df255ddfa9a7d18340063117`. Full output is **144,222,816 bytes**, within the 150 MB declaration; completion free space is **1,392,041,984 bytes**, above the 1 GiB gate. One diagnostic native worker ran at a time; ACH-966 archive qualification was unstarted.

Root-viewable replay: [MissionTargetFirst C1 ringed43](../../runs/ach-968/full/C1-ringed43-mission_target_first/replay.html). Machine evidence: `runs/ach-968/results.json`, `diagnostic-evidence.json`, `final-audit.json`, all three full captures/invocations, frozen identity and input receipts. Supplemental analysis preserves every selection event, native preference target, launch/death evidence and lab-health availability. Only task-local evidence/scripts and this report were written. No source/model edit, cache809 use, broader case or automatic promotion/training followed from this result.

The following preparation declaration is retained as historical scope; it is not the current execution status.

Exactly **three sequential full captures**, using one diagnostic worker, are declared for original production C1 ringed-nest seed 43. Scenario/model/catalog/map bytes are copied from the immutable ACH-963 inputs. No opponent, force, stats, goals, deadlines, region, mask, travel, formation, cadence or model changes are made.

| Mode | Only parsed change from original Off | Mandatory retained comparison |
|---|---|---|
| Off | None; scenario byte exact | Every native hash, complete summary, first clock, raw action bytes and primary issued/proposed/suppressed decisions equal both ACH-963 Off and ACH-905 |
| CurrentCombatFocus | Add `bots[0].shared_fire_target = "current_combat_focus"` | Same comparisons equal ACH-963 On |
| MissionTargetFirst | Add `bots[0].shared_fire_target = "mission_target_first"` | New diagnostic; retain original goal/casualty/time criteria |

For each added mode, removing the one field recovers the complete original parsed scenario. Between the two enabled modes, changing only that same field's value recovers the other complete parsed scenario. Both full parsed proofs pass. All reference output hashes are bound before new outcomes. Off's prior objective clock/losses are 1508/3; CurrentCombatFocus's rejected result is 1638/4. Reproducing that rejected control is required, not a declaration of acceptable performance.

The root-declared ACH-967 source design keeps the current eligible CP engagement cohort, non-front-limited individual eligibility and cadence. For Raid exact-Destroy only, a current legal lab inside the mission region, observed error ≤64 and individually in range may take priority for that shooter; otherwise existing combat focus remains. This is a single explicit diagnostic mode. No range constants, scout force, masks, stats, physics or end condition are adjusted by this harness. Actual source membership and hashes remain unknown until the frozen receipt is supplied; no old/new build identity equality is assumed.

Predeclared ACH-964 prediction: lab health at **1335 and 1500** is lower than CurrentCombatFocus (or the target has already been destroyed), first objective success is **strictly earlier than 1638**, and losses are **≤3**. This distinguishes a mechanism improvement over the rejected focus control from meeting the stricter original Off clock of **≤1508**, which is separately recorded and remains visible. No speed claim can excuse an extra casualty. No broader case, training or promotion follows automatically.

Full replay extraction will record lab HP at **1305, 1320, 1335 and 1500**, along with exact frame availability. If a successful episode ends before a requested tick, its absent future frame will not be fabricated: the exact-frame HP remains unavailable and a separate field records whether the target was already destroyed. Actual `shots_fired` increments, first damage, deaths and launch participation for every original friendly—including the scout—are retained per unit. Native preference actions and **all `shared_fire_selection` events** are recorded separately. Accepted preference/request events do not prove shots, and replay does not expose the chosen native target for each shot. The shorter Off episode cannot establish survival beyond its terminal tick.

Preparation identities: input manifest SHA-256 `ea9305e28aef2d35606ff34e283c90b7dde8d71f4dd40ac6eb0d2ec4689b7413`; pilot SHA-256 `b9a932fa08ac499f1dd5bdebf09af1adb5683e38dd4bb827c85dbd1698bd9338`. `runs/ach-968/input-manifest.json` declares three jobs, parsed-difference proofs, original/frozen inputs/reference hashes and a **150,000,000-byte** output forecast before outcomes. `pilot.py` prepares without invoking any runner and compiles successfully. Source binding is dynamic like ACH-963: validate every actual source file and archive member against the supplied receipt, freeze runner/archive/receipt, declare execution manifest, then require the authorized runner hash before launching. Mandatory control parity is asserted before a completion receipt can be written.

A 1 GiB free-space guard applies before every capture. The worker limit is **one**, so the three jobs are sequential while ACH-966 training remains active. Before each job, the harness also refuses to launch if ACH-966's archive qualification manifest exists, preventing overlap with its separate qualification workers. Preparation saw ~1.48 GB free; space must be rechecked after runner/source binding. No execution-ready claim, source/model modification, old-evidence mutation or training change is made. Results remain pending root review and handshake.
