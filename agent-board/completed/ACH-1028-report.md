# ACH-1028: native sight-support diagnosis

Status: DONE. Exactly three new full native captures, all process exits 0: Ringed seed 43 with migrated S and sight support off/on, and low-sight oblique seed 307 with S and support on. The existing low-sight off recording was reused; no fourth call, build, Rust change, training or E3 access occurred. All failures and native artifacts remain intact.

**Ringed's extra loss starts with an unnecessary ghost probe.** At tick 765 an authorized guard already has an ordinary allocated goal well inside its sight margin. The feature replaces that goal, perturbs peer motion and later station assignment, but obtains factory LOS at exactly the same tick as the off control. Completion is 58 ticks slower and the Flash dies before the delayed finish. **Low-sight does improve factory damage, from 7.58% to 29.06%, but repeated current-combat assignments interrupt its witness approach.** Stable factory LOS arrives too late to finish the asset by the unchanged deadline.

## Captures and verification

The [predeclared capture plan](../../runs/ach-1028/capture-plan.json) freezes runner/model/configuration SHA256, exact source job IDs, seeds, desired flags and compact reference hashes before the first native call. Full manifests verified the desired flag, v2 schema and every model parameter's f32 bytes. Every full summary matches its frozen-witness3 compact reference after native-f32 normalization, and every final state hash matches exactly.

| New full capture | Sight flag | Final / objective-success tick | Own losses | Factory damage | Final state hash |
|---|---|---|---:|---:|---:|
| [Ringed off](../../runs/ach-1028/ringed-off/replay.html) | false | 1099 / 1096 | 1 | 100% | 15960146202070726550 |
| [Ringed on](../../runs/ach-1028/ringed-on/replay.html) | true | 1159 / 1154 | 2 | 100% | 4229568449608315296 |
| [Low-sight on](../../runs/ach-1028/low-sight-on/replay.html) | true | 1980 / absent | 3 | 29.061657% | 18045628967484477688 |

Frozen runner SHA256: `1471508514b0a6176681cf0b023aa2fc9cc8ad5fbffa71864c1b589a45c2fa77`; compiled ACH identity `46d1622406d5c42d`, MiniBAR `c66ab00f98ca2d39`. S model SHA256: `12d7b790279413bc4756541afd322d0d0c91a28d54cc710c1aaff665d90ce02b`; f32 parameter SHA256: `fc797a8d19c848585dc490ae12f4b1b10d2f941dc220d402c9c38c4b7b0a1cb5`. Full per-file receipts are in [capture results](../../runs/ach-1028/capture-results.json). Ringed inputs differ only in the requested flag and equivalent resource-path spelling; their catalog/map fingerprints match.

[Low-sight off](../../runs/ach-1024/baseline/replay.html) is the preserved earlier full recording, with the same S weights, scenario and MiniBAR identity but older compiled ACH identity `4614553565b96051`. It was not rerun. Comparisons to it retain that provenance distinction rather than claiming a new matched-build off capture.

## Ringed 43: no sight benefit, changed trajectories and a later casualty

Both runs remain physically identical through tick 768. The first `reacquire_target_sight` report is at 765; the first physical divergence is 769. The changed station is guard `4294967299`, from `(2480.005615, 851.148010)` to `(2081.544678, 771.964172)`. Those points are respectively 115.388 and 318.48 from the factory at `(2400,768)`.

Immediately before the intervention, the actual ordinary jobs were:

| Unit | Last ordinary station, report 750 | Distance to target | Known sight minus 16 | Last actual outgoing command | Current owner/epoch |
|---|---|---:|---:|---|---|
| Guard 7299 | `(2480.005615,851.148010)` | 115.388 | 364 | tick 720, Move to that station | 12 / 1 |
| Flash 7297 | `(2488.010986,720)` | 100.249 | 334 | tick 750, Move via `(2068.9365,925.6027)` | 11 / 1 |

Both station reports are unchanged continuously at 720, 735 and 750. Outgoing commands carry mission 1/revision 1 and expiry 2010; the same owner/epoch remains in the tick-765 ownership record. The guard and Flash are alive, active and moving. Their observed velocities over ticks 764–765 are `(44.7034,5.1709)` and `(85.4919,2.4591)` world units/s, computed from consecutive recorded positions. At the probe instant actor contacts contain remembered Pawn plus ghost factory, with no current armed contact; the report has no blocked units or objective conflict. This is not a revoked-order or impossible-annulus intervention.

The recordings do **not** serialize the pre-positioner raw proposal or private `Station.requested`. The ordinary station and outgoing waypoint above must not be mislabeled as raw proposals. Matching the preceding stored station's owner/epoch and requested destination to the current incoming proposal is a supported implementation check, but exact raw-request equality cannot be proved from this recording alone.

The probe runs at eight execution reports, ticks 765–870. Nevertheless, factory LOS returns at **879 in both arms**. The Flash is the sole geometric observer at that instant, 349.917 away with actual sight 350; the redirected guard is still outside its sight. Thus the observed probe gains zero witness time.

Peer avoidance remains active, but responds to the guard's changed route. At the first current-factory allocation, tick 885, the Flash and Pawn 7300 exchange allocated station coordinates between arms: `(2241.6106,735.4750)` and `(2279.0933,852.6599)`. Later paths, automatic engagements and damage consequently differ. The factory dies at 1096 off and 1154 on. The Flash is still alive at the off recording's final tick 1099, but dies at 1124 on, after losing 205.78 HP at tick 1122. The on arm therefore incurs an additional unit loss before its delayed completion.

Native enemy artillery launches occur at 1024 off versus 977/1107 on. Enemy guard launches increase from 3 to 9; enemy Flash launches from 46 to 56. These counters and the Flash's HP changes establish increased exposure and changed fire timing. They do not identify which projectile caused the fatal damage, so no killer is assigned. The two full controls isolate the flag's consequence; an additional counterfactual would be required to separate the later station swap from the extra 58 ticks of exposure.

## Low-sight 307: witness approach loses its constraint when combat focus returns

The scout dies at 182, Pawns at 631/723, enemy guard at 1211. All three friendly rockets survive 1980, with native launch totals **11/10/12**, unchanged from the reused off recording. The failure is not absence of launch activity or total-force destruction.

The actual station/command trace for rocket `4294967296` shows the interruption:

| Tick | Positioning phase / current focus | Allocated station's distance from factory | Actual command |
|---:|---|---:|---|
| 1215 | Formation / none | 0 | Move toward factory search position |
| 1260 | Reacquire sight / none | 363.98 | Move to `(913.6508,770.4072)` |
| 1290 | Surround / artillery | 493.64 | Move to ordinary artillery station |
| 1560 | Reacquire sight / none | 363.98 | Move toward witness station |
| 1605 | Surround / Flash | 396.84 | Move to ordinary Flash station |
| 1665 | Reacquire sight / none | 363.98 | Move toward witness station |
| 1680 | Surround / Flash | 390.36 | Move outside the rocket's 380 sight |
| 1710 | Reacquire sight / none | 363.98 | Move toward witness station |
| 1725 | Surround / Flash | 390.36 | Cancel orders at ordinary station |
| 1755 | Reacquire sight / none | 363.98 | Resume witness approach |
| 1770 | Surround / factory | 363.98 | Move to constrained factory station |
| 1830 | Surround / factory | 363.98 | Cancel orders after reaching it |

At the first probe, current contacts are remembered Flash/artillery plus ghost factory; the proposal is owner 11/epoch 1, mission 1/revision 1, valid through 2010, matching current ownership. There are no allocation blocks. Once artillery returns as a current contact, its ordinary combat station replaces the sight-constrained job. Subsequent Flash sightings repeat that replacement, including the logged tick-1725 cancellation outside sight. The small witness geometry is working when assigned; its lifetime is too short to retain the observation while current combat focus changes.

The target is ghost-only at 723–1617, then visible for one tick at 1618, at 1681–1696, and continuously from 1765. The enemy Flash dies at 1741. Relative to guard death, first probe is +49 ticks, first transient LOS +407, stable LOS +554, and next factory HP decrease +624. Stable LOS leaves only 215 ticks before the unchanged 1980 deadline.

Five later rocket launches are directly recorded: 1776, 1808, 1844, 1891 and 1942. At the frame before 1776, 1808 and 1942, the factory is the only current contact. No explicit attack/priority orders were issued: side 0 has only 215 native Move and 12 Cancel actions. Actual factory HP falls at 1835, 1871 and 1939, ending at **2057.21/2900**. The factory is currently visible at deadline, still alive; the actor's lack of destruction evidence is therefore consistent with failure. Launch counters do not serialize victims, so launches are not individually paired with those damage events.

The feature thus adds about 623 factory damage and brings stable LOS earlier, but does not establish timely completion. The remaining limitation is repeated replacement of the observation job while clearing current threats, followed by too little effective factory-fire time. This does not prove the roster unwinnable.

## Minimal supported next change

First prevent the Ringed regression: suppress a new ghost probe when an existing **actual, current-authority ordinary station** already lies inside the known sight margin and still matches the incoming job. Check mission, owner/epoch and the stored requested destination; do not infer a hypothetical ghost firing ring. The recorded guard and Flash jobs provide a concrete positive case for that check. Requalify unchanged old caps rather than accepting the extra loss.

Then, as a separate intervention, test whether an already assigned feasible witness constraint can survive a current-combat focus change without changing global focus or relaxing armed-threat exclusions. The low-sight trace identifies that handoff as the loss of the sight job; it does not establish a safe successful replacement. No code or gate change was made here. Only Ringed 43 was captured among old guard failures; the second old cap case is not diagnosed by these three calls.

## Visible verification and retained evidence

Chrome played all three new inspectors through their final ticks, with no browser errors. [Browser receipt](../../runs/ach-1028/browser-receipt.json), [filmstrip](../../runs/ach-1028/screenshots/filmstrip.png), [Ringed probe](../../runs/ach-1028/screenshots/ringed-on-t765.png), [Ringed casualty](../../runs/ach-1028/screenshots/ringed-on-t1124.png), and [late low-sight approach](../../runs/ach-1028/screenshots/low-sight-on-t1830.png) are retained. The filmstrip was visually inspected. Browser termination after playback was intentional.

[Causal comparison JSON](../../runs/ach-1028/causal-comparison.json) contains preceding observer jobs, exact ownership/issued proposals, station changes, damage history and the low-sight handoff trace. [Ringed off audit](../../runs/ach-1028/ringed-off-audit.json), [Ringed on audit](../../runs/ach-1028/ringed-on-audit.json) and [low-sight on audit](../../runs/ach-1028/low-sight-on-audit.json) retain per-unit launch/movement/death and legal contact intervals. The report infers no firing from turret headings. Owned evidence is about 128 MiB, below the 200 MiB target.
