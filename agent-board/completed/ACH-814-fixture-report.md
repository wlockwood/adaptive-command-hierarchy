# ACH-814 fixture handoff

Status: authored, statically inspected, and run through the ordinary native scenario runner. Only `examples/rally-probes/` and this report were edited for the fixture task. Root owns native default parity and final qualification. No commits were made.

## Portable scenarios

All scenarios use the unchanged BAR-backed catalog and flat map at relative paths `../bar-platoon-curriculum/inputs/catalog.json` and `map.json`. The six-unit withdrawing force is Centurion `armwar`, Pawn `armpw` twice, Blitz `armflash`, Rocketeer `armrock`, and Shellshocker `armart`, with source statistics unchanged. Both bots explicitly pin `combat_execution: coordinated`; the withdrawing bot also pins `platoon_policy: coordinated` and `arrival_radius: 64`. The withdrawal travel-authority region remains centered at (1536,768) with radius 2100. Deadlines, expiry ticks, and max ticks are unchanged from the authored scenarios. The existing 75% combat-survival training qualification is unchanged.

- `examples/rally-probes/westbound-rear-pressure.json`: the withdrawing force starts across x=1455–1665, z=600–915 and rallies west/south at (330,390). Six opposing BAR units start east across x=1890–2070, z=390–1035. Seed 107; deadline 1350, expiry/horizon 1380.
- `examples/rally-probes/southbound-oblique-pursuit.json`: the withdrawing force starts across x=1320–1710, z=930–1245 and rallies south at (1260,250). Six opposing BAR units start southeast across x=1815–2070, z=660–1080. Seed 113; deadline 1320, expiry/horizon 1350.
- `examples/rally-probes/clear-six-unit-control.json`: the force starts across x=615–855, z=420–870 and rallies at (390,650). A remote side-one Tick starts at its own withdrawal rally (2700,1300) to satisfy the runner's two-side requirement; it remains out of contact. Seed 127; deadline 900, expiry/horizon 930. This is an unopposed physics control, not a competitive victory claim.

## Native runs and replay evidence

Runs used `target/release/ach-runner.exe --scenario <fixture> --out <new run folder>` and left the replays at:

- `runs/ach-814/helper-westbound-rear-pressure/`
- `runs/ach-814/helper-southbound-oblique-pursuit/`
- `runs/ach-814/helper-clear-six-unit-control/`

The runner reported zero rejected commands in each final run.

**Westbound rear pressure:** side 0 Withdraw succeeded with 5/6 survivors (one loss, 83.3%); side 1 Raid also reported success with three losses. Replay side 0 records line-of-sight contacts at tick 0 and 889 contact samples total through tick 293. The Shellshocker was lost and the Rocketeer fell from 720 to 607 health. Side 1 accepted Raid at tick 0 and issued movement intents; surviving Centurion, Shellshocker, and Rocketeer moved from (1995,600), (1995,915), and (1890,1035) to (1569,767), (1568,809), and (1538,848). The replay shows active initial combat pressure and the Raid force moving west toward the central engagement area. It does not show sustained tracking of the withdrawing force toward its far-west rally.

**Southbound oblique pressure:** side 0 Withdraw failed at its 1320-tick deadline with 4/6 survivors (two losses, 66.7%, below the retained 75% gate); side 1 Raid reported success with three losses. Side 0 observed opposing line-of-sight contacts from tick 0 through tick 558 (1907 contact samples). Its Centurion and one Pawn were lost, Shellshocker health fell from 620 to 179, and Blitz health fell from 730 to 714. Side 1 accepted Raid and issued movement intents at tick 0; surviving Centurion, Rocketeer, and Shellshocker moved from (1815,870), (1965,990), and (1905,1080) to (1537,768), (1569,768), and (1523,839). This confirms real oblique engagement pressure and enemy movement toward the central engagement area, not sustained pursuit along the full southbound withdrawal route. The withdrawal failure is preserved as diagnostic evidence; no tuning was done.

**Clear control:** side 0 Withdraw succeeded with all six units and zero losses after 301 ticks. Side 1's remote Tick also completed its own withdrawal with no losses. Replay contains zero line-of-sight contact samples for either side. The six blue units moved from the authored start cluster to positions around the (390,650) rally; the remote Tick remained at (2700,1300). This is a geometry/movement control only.

Opponent Raid success and withdrawal Reach-plus-survival success are separate mission outcomes, not one zero-sum match-winner flag. These radius-64 probes do not improve or erase the previously recorded radius-24 failures, and they provide no learned-headroom, promotion, or transfer claim. The two pressure cases have actual observed combat, but the replay evidence supports describing them as pressure near the engagement area rather than claiming sustained pursuit after the withdrawal begins.
