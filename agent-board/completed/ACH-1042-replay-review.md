# CURRENT: final revision 4 replay guide

**Current executor evidence is revision4. It is not broadly qualified:** current `outmatched-escape-a-enabled` fails its goal with zero losses; the revision2 outmatched success below is historical and must not be presented as the current result. The three current source-bound recordings below show two successful defenses and one successful overrun withdrawal, with specific firing/arrival limitations.

- [Current old Defend](../../runs/ach-1042/revision4/capture/defend-old-enabled/replay.html): success at1800, five survivors, zero losses, factory full health.
- [Current radar Defend313](../../runs/ach-1042/revision4/capture/defend-radar313-enabled/replay.html): success at1800, five survivors, zero losses, factory full health.
- [Current overrun fast escape A](../../runs/ach-1042/revision4/capture/overrun-fast-escape-a-enabled/replay.html): success at854, four survivors, zero losses; recording continues to1350.

[Current filmstrip](../../runs/ach-1042/revision4/browser-review/screenshots/filmstrip.png), [browser/errors/cleanup receipt](../../runs/ach-1042/revision4/browser-review/browser-receipt.json), [source-bound frame/role/launch/leash analysis](../../runs/ach-1042/revision4/browser-review/analysis.json).

Ordinary8x Chrome Play reached1800/1800/1350 with zero captured JavaScript/log errors. Screenshots cover450,900,final for every case plus overrun objective854. The900-frame defense screenshots and854 objective screenshot were actually inspected alongside native frames/decisions. Chrome launched hidden/headless through direct local CDP; its socket closed and owned process was terminated and awaited (SIGTERM, exit code null). Added review files total8,058,733 bytes, about7.68MiB, below20MiB. No native calls, builds, product edits or training were added by this review.

## Current measured behavior and human-review moments

| Recording | Native launches by role | Health/resource outcome |
|---|---|---|
| Old Defend | cover Warrior2; support Rocketeer1; support artillery0; patrol armpw0 and Flash0 | All five combat units full HP; factory2900/2900. No destroyed own units, hence0 metal and0 energy of own destroyed-unit value. |
| Radar Defend313 | cover Warrior2; support Rocketeer4; support artillery5; patrol armpw0 and Flash0 | All five combat units full HP; factory2900/2900; radar180/180. Own destroyed-unit metal/energy value0/0. |
| Overrun fast escape A | protected Warrior2; two armpw screens0 each; Flash escort0 | Warrior1590/1590, armpw370/370 each, Flash721.57/730; factory2900/2900. Own destroyed-unit metal/energy value0/0; Flash loses8.43HP. |

Destroyed-unit value is separate from repair cost, ammunition/economy expenditure and hypothetical asset valuation; none of those are inferred from HP.

**Old Defend:** review [450 /00:15](../../runs/ach-1042/revision4/browser-review/screenshots/defend-old-enabled-t450.png), [900 /00:30](../../runs/ach-1042/revision4/browser-review/screenshots/defend-old-enabled-t900.png), and [deadline1800 /01:00](../../runs/ach-1042/revision4/browser-review/screenshots/defend-old-enabled-t1800.png). The revised fallback avoids the earlier regression and preserves the factory and all defenders, but the current same-build off control also succeeds with zero losses and full factory health. Artillery and both fast patrols never launch. Actual fast-unit travel is1151.7 and882.2 units; motion alone is not useful armed patrol evidence. Human review: does this coverage serve the asset, and is the sparse engagement sufficient to assess a defense under pressure?

**Radar Defend:** review [450](../../runs/ach-1042/revision4/browser-review/screenshots/defend-radar313-enabled-t450.png), [900](../../runs/ach-1042/revision4/browser-review/screenshots/defend-radar313-enabled-t900.png), and [1800](../../runs/ach-1042/revision4/browser-review/screenshots/defend-radar313-enabled-t1800.png). Artillery now supplies five native launches (first301), Rocketeer four (first59), Warrior two (first59). Fast patrols still never launch, despite1527.2 armpw and612.4 Flash travel. The same-build off control also succeeds with zero losses/full protected health. Human review: are the support firing and coverage useful, and does the patrol placement need a different tactical interpretation? This is not proof of an outcome improvement.

Measured asset separation: the two fast units spawn475.18 and481.04 from the factory, already beyond the nominal360 leash. Their whole-record maxima equal those initial offsets; this review does not call the initial placement an adapter excursion. From tick450 onward the maximum separation among all five defenders is228.14 in old Defend and228.76 in radar Defend. Per-unit initial/maximum/final/after450 distances are retained in analysis.json. These are position measurements, not a proof that every movement chord, obstruction or native spacing condition is safe.

**Overrun fast escape:** review [450 /00:15](../../runs/ach-1042/revision4/browser-review/screenshots/overrun-fast-escape-a-enabled-t450.png), [objective854 /00:28.47](../../runs/ach-1042/revision4/browser-review/screenshots/overrun-fast-escape-a-enabled-t854.png), and [final1350 /00:45](../../runs/ach-1042/revision4/browser-review/screenshots/overrun-fast-escape-a-enabled-t1350.png). Roles select Warrior as protected, two armpw as screens and Flash as escort. At855 the report shows final settlement, with the own factory reserved at(304,768). Native objective first succeeds854; the actor/recording then continues through its normal lifecycle. Same-build off fails with zero losses, so this case supplies a bounded goal gain with equal survivor count. Only the Warrior fires, twice; fast members do not. Human review should assess the withdrawal decision and the role of the nearby fallback factory, rather than equating a visually orderly arrival with tactical competence. Post-success movement may leave the arrival circle because success is latched; the854 frame is the relevant first-success review moment.

## Current binding and limits

[Analysis script](../../runs/ach-1042/revision4/browser-review/analyze.py) verified each full summary and complete manifest configuration against its corresponding `revision4/matrix/<case>/metrics.json` at f32 precision; exact build identity, final native state hash and scenario SHA256 against the existing capture receipt also match. Manifest/compact/scenario hashes are in analysis.json. [Role extraction](../../runs/ach-1042/revision4/browser-review/roles.py) and [leash measurements](../../runs/ach-1042/revision4/browser-review/leash.py) use only these recordings and current compact controls. Existing root capture receipts record child exit0 for all three. Current objective arrays are `[1800,null]`, `[1800,null]`, `[854,null]`.

Current `revision4/matrix/outmatched-escape-a-enabled` was checked directly: `success:false`, `deadline_exceeded`, five survivors, zero losses. Its revision2 success is not evidence for this final executor. These three replay examples are bounded evidence, not broad qualification or a recommendation to promote either adapter.

Native launch counts prove launches, not hits or victim identity. Range/leash geometry is distinct from native aiming, mount arcs, reload, visibility, obstruction and other firing/movement gates. Referee images expose authoritative world state; actor decisions still use their legal observation boundary. Human tactical expertise remains necessary. No E3 access or new mission/reward/model changes occurred in this review.

---

# HISTORICAL: revision 2 and revision 1 reviews below (not current qualification)

# Historical ACH-1042 revision 2 replay review

Historical review: revision2 capture/compact binding and actual browser playback complete. **Not qualified for promotion:** old Withdraw now completes but loses a unit relative to its zero-loss off control; supported fallback B still fails arrival. V1 evidence is preserved separately below as regression history.

Historical revision2 recordings:

- [Old Withdraw V2](../../runs/ach-1042/revision2/capture/withdraw-old-enabled/replay.html): objective1137, recording ends1141, success with one loss; off control success852 with zero losses.
- [Supported fallback B V2](../../runs/ach-1042/revision2/capture/supported-fallback-b-enabled/replay.html): deadline failure1350, zero losses; off control also fails, one loss.
- [Outmatched escape A V2](../../runs/ach-1042/revision2/capture/outmatched-escape-a-enabled/replay.html): objective776, recording continues to1350, success with zero losses; off control success517 with two losses.

[Current browser receipt](../../runs/ach-1042/revision2/browser-review/browser-receipt.json), [filmstrip](../../runs/ach-1042/revision2/browser-review/screenshots/filmstrip.png), and [per-unit roles/frames/launches plus source-binding evidence](../../runs/ach-1042/revision2/browser-review/analysis.json). Chrome ordinary8x Play reached each recording's actual final frame1141/1350/1350 with zero captured JavaScript/log errors. Both browser passes launched hidden headless Chrome, closed CDP and terminated/awaited their owned Chrome process (SIGTERM, exit code null). This review added zero native calls or builds. Review artifacts remain below20MiB.

Outmatched's776 is the first objective tick, not the end of its recording. An [additional objective-frame browser receipt](../../runs/ach-1042/revision2/browser-review/objective-browser-receipt.json) records a second ordinary Play through the same1350 endpoint, then captures [tick776](../../runs/ach-1042/revision2/browser-review/screenshots/outmatched-escape-a-enabled-t776.png). No native simulation was launched for this additional screenshot.

## Historical V2 observations

| Case and unit (ID suffix) | Serialized role | Final state / health | Recorded native launches |
|---|---|---|---:|
| Old Withdraw armpw7296 | screen |alive370/370|0|
| Old Withdraw armflash7297 | screen, then escort at630 |alive730/730|0|
| Old Withdraw armwar7298 | escort |destroyed at617; last frame616 had10.07/1590HP|46 before loss|
| Old Withdraw armrock7299 | support |alive720/720|5|
| Old Withdraw armart7300 | protected |alive620/620|4|
| Supported B armwar7296 | escort |alive1520.68/1590|20|
| Supported B armrock7297 | support |alive720/720|2|
| Supported B armpw7298 | screen |alive370/370|0|
| Supported B armpw7299 | screen |alive370/370|0|
| Supported B armflash7300 | screen |alive730/730|0|
| Supported B armart7301 | protected |alive620/620|2|
| Outmatched A armpw7296 | protected |alive370/370|3|
| Outmatched A armpw7297 | support |alive370/370|0|
| Outmatched A armpw7298 | support |alive346.00/370|8|
| Outmatched A armflash7299 | escort |alive730/730|8|
| Outmatched A armflash7300 | support |alive730/730|0|

Full unit IDs and complete role transitions are in analysis.json; suffixes above shorten the shared429496 prefix. Static guns and factories are separate from the mobile role roster.

**Old Withdraw:** [tick450](../../runs/ach-1042/revision2/browser-review/screenshots/withdraw-old-enabled-t450.png), [tick900](../../runs/ach-1042/revision2/browser-review/screenshots/withdraw-old-enabled-t900.png), [final1141](../../runs/ach-1042/revision2/browser-review/screenshots/withdraw-old-enabled-t1141.png). The Warrior escort fires46 launches but dies before the group reaches rally. Flash inherits escort at630; the four survivors eventually complete. Final artillery is near(304.90,297.14), fully healthy. V2 repairs the V1 deadline failure but produces a casualty regression against the current same-build off control. Human review should assess whether the escort's exposure and much later completion are acceptable; completion alone does not establish improvement.

**Supported fallback B:** [tick450](../../runs/ach-1042/revision2/browser-review/screenshots/supported-fallback-b-enabled-t450.png), [tick900](../../runs/ach-1042/revision2/browser-review/screenshots/supported-fallback-b-enabled-t900.png), [final1350](../../runs/ach-1042/revision2/browser-review/screenshots/supported-fallback-b-enabled-t1350.png). The column gets nearer the fallback defenses but still fails. Protected artillery ends at(535.46,1237.47), outside arrival center(340,1266), radius128; all six mobile units survive. At1335 its report includes `protected_stalled` and `deadline_pressure`, `final_settlement:false`, no held members, and protected station request(472.13,1246.71). This documents an unresolved movement/arrival failure; it does not establish its source cause. Warrior remains much healthier than V1, but the goal remains unmet. Human review should inspect why the protected unit does not finish its remaining approach.

**Outmatched escape A:** [tick300](../../runs/ach-1042/revision2/browser-review/screenshots/outmatched-escape-a-enabled-t300.png), [tick600](../../runs/ach-1042/revision2/browser-review/screenshots/outmatched-escape-a-enabled-t600.png), [objective776](../../runs/ach-1042/revision2/browser-review/screenshots/outmatched-escape-a-enabled-t776.png). This roster has no artillery: capabilities select an armpw as protected, a Flash as escort, and the remaining three as support. At776 all five mobile units lie inside128 of rally(300,768); the furthest is the support Flash at127.39. All survive, compared with two losses off, but reach later (776 versus517). At final1350 that same Flash is191.16 from rally; success is already latched and the post-completion recording continues. This distinction matters: the final frame is not the first success frame. Human review should consider the survival/time tradeoff and whether the post-arrival movement is desirable. Neither launch counters nor role names prove effective coordination.

## Historical V2 provenance and limits

The new [analysis script](../../runs/ach-1042/revision2/browser-review/analyze.py) verifies full summaries and entire manifest configurations against `runs/ach-1042/revision2/matrix/<case>/metrics.json` at f32 precision, exact build identity and final-state hashes, plus scenario SHA256 against the existing capture receipt. All three passed. [Role extraction](../../runs/ach-1042/revision2/browser-review/roles.py) preserves serialized role changes and distinguishes destroyed units from their last live frame. Same-build off control results were read directly from revision2/matrix; no new off runs were launched.

Individual screenshots for each current case and the776 objective frame were actually inspected, alongside native per-frame health, position and launch counters. Geometry is separate from native firing eligibility; launch counters do not identify victims or prove hits. This bounded review does not replace root's source-regression investigation or human tactical expertise. No E3 access, training, product edits, commits or Cargo caches.

---

# V1 integration regression history (superseded by current V2 review above)

# ACH-1042 replay review

Status: browser playback and frame review complete for the three existing integration captures. No new native calls, builds, training, product edits or E3 access. These recordings expose useful behavior and failures; they do not qualify the adapters for promotion.

- [Radar Defend replay](../../runs/ach-1042/capture/defend-radar313-enabled/replay.html): ordinary Chrome Play reached tick1800.
- [Supported fallback B replay](../../runs/ach-1042/capture/supported-fallback-b-enabled/replay.html): Play reached tick1350.
- [Old Withdraw replay](../../runs/ach-1042/capture/withdraw-old-enabled/replay.html): Play reached tick1350.

[Browser receipt](../../runs/ach-1042/browser-review/browser-receipt.json) records zero captured JavaScript/log errors. Installed Chrome ran headless with windowsHide, direct local CDP and ordinary8x Play. Owned browser was terminated and awaited (SIGTERM, exit code null); socket closed. Screenshots include0,450,900,final for every mission and600 for both Withdraw cases. [Filmstrip](../../runs/ach-1042/browser-review/screenshots/filmstrip.png) and [analysis with source hashes and selected frame/decision data](../../runs/ach-1042/browser-review/analysis.json) are retained. Extra owned review data is8,546,769 bytes, about8.15MiB, below20MiB.

## Radar Defend: motion is visible, patrol gun use is absent

[Tick900 /00:30](../../runs/ach-1042/browser-review/screenshots/defend-radar313-enabled-t900.png) shows defenders spread around the factory with enemies to the left. Serialized active-defense jobs identify armpw and armflash as patrol. Their accumulated frame-to-frame travel is2623.0 and2749.7 world units, respectively, yet each has ZERO recorded launches throughout. This proves actual movement, not useful armed patrol participation.

The stationary/support side contributes: armwar2 launches (first59), armrock4 (first59), armart10 (first318). Final native frame at1800: all five combat defenders retain full health; protected armlab2900/2900 and radar180/180. Objective succeeds first at1800, zero defender losses, three enemy losses. The compact off control also succeeds with zero defender losses and full protected health; this recording therefore does not establish an outcome gain or that the additional travel is tactically worthwhile.

Human review: at450 and900, does patrol cover useful avenues, and why do the fast armed units never launch? Range geometry and visible movement alone cannot answer the full native firing gate.

## Old Withdraw: zero losses but objective regression

[Tick600 /00:20](../../runs/ach-1042/browser-review/screenshots/withdraw-old-enabled-t600.png), [tick900 /00:30](../../runs/ach-1042/browser-review/screenshots/withdraw-old-enabled-t900.png), and [final1350 /00:45](../../runs/ach-1042/browser-review/screenshots/withdraw-old-enabled-t1350.png) expose a group near the rally which still fails the actual Reach condition. All five survive; actor fails `deadline_exceeded`; objective clock stays null. Corresponding compact off control succeeds with zero losses.

Final distances from rally(300,300), radius128:

| Unit | Distance | Final HP | Launches |
|---|---:|---:|---:|
| armpw |128.343|370/370|0|
| armflash |80.661|730/730|0|
| armwar |133.657|1522.52/1590|21|
| armrock |80.281|720/720|2|
| armart |155.998|620/620|0|

The armpw, Warrior and protected artillery finish outside the arrival circle. Artillery protection improves relative to the earlier historical recording, but this enabled integration still loses the mission. Source-level cause remains root investigation; these frames alone do not prove which adapter/navigation/safety stage produced the final arrangement. Native launch counters prove launches, not hits or victims.

Human review: are the final stations compatible with completing withdrawal, and is the artillery's zero participation acceptable for its assigned role? Preserving everyone cannot be treated as goal completion.

## Supported fallback B: survives but remains far from arrival

[Tick600 /00:20](../../runs/ach-1042/browser-review/screenshots/supported-fallback-b-enabled-t600.png) shows the retreating column northeast of the fallback defenses, with an enemy force to its right. [Final1350](../../runs/ach-1042/browser-review/screenshots/supported-fallback-b-enabled-t1350.png) still fails the Reach objective at rally(340,1266), radius128. All six mobile combat units survive; protected artillery finishes at(899.59,1342.31),620/620HP, four launches. Warrior finishes at(880.14,1247.08),119.94/1590HP,47 launches; Rocketeer720/720HP, three launches. The two armpw and armflash have zero launches; one armpw has204.61/370HP. This shows damage and native fire, not a qualified supporting withdrawal. Static defenses' launches are separate from the six mobile members: armhlt2, one armllt1, other armllt0.

The compact off control also fails and loses one mobile combat unit. Enabled mode therefore retains an additional survivor in this case but does not complete the mission. The source recording does not establish that either initial withdrawal decision was operationally optimal.

## Source binding and limits

[analyze.py](../../runs/ach-1042/browser-review/analyze.py) checked each full `summary.json` against its matching `runs/ach-1042/matrix/<id>/metrics.json` at f32 precision, checked entire manifest configuration at f32 precision, exact build identity, final state hash and scenario SHA256 against root's existing capture receipt. All three passed. Capture/compact manifest hashes and scenario hashes are retained in analysis.json. Root's existing capture receipts record actual exit0 for all three native child processes; this review added zero native calls. Compact clocks are `[1800,null]` for Defend and `[null,null]` for both Withdraws; native final geometry and outcome reports agree with those conclusions.

The three individual displayed screenshots and the native frames/decision events were inspected. Referee screenshots show authoritative data; actor decisions still derive from their legal observation boundary. Full firing eligibility includes native mount/arc/heading, reload, visibility, obstruction and other gates. Job labels, pretty trajectories, launch counts and survival do not independently prove tactical competence. Root is investigating regressions before any promotion.



