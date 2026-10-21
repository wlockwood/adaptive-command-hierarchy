# ACH-921 TurnChecked follow-up first case

Status: **authorized first pair completed; follow-up fails the fixed objective-time gate. No broader matrix executed.**

| C1 ringed43 separated | Nominal control | Follow-up TurnChecked |
| --- | ---: | ---: |
| Retained goal success | yes | yes |
| First objective success | 1508 | **1754 (+246)** |
| Episode end | 1513 | 1759 (+246) |
| Friendly losses including scout | 3 | 3 |
| Pre930 global pair minimum | 42.990 | 54.203 |
| Blitz7297/Shell7301 minimum | 42.990 | **82.499** |
| Named pair frames <=75 | 99 | 0 |
| Rejects / completion disagreements | 0 /0 | 0 /0 |

Nominal matches ACH-905 summary, every native state hash, and objective clock exactly. The candidate clears the named early pair but does not provide global75 spacing: its minimum is Pawn7296/Shell7301 at tick689. Candidate <=75 exposures are Pawn7296/Centurion7299 (36 frames508..543), Pawn7296/Shell7301 (60 frames658..717), Centurion7299/Shell7301 (37 frames680..716), Pawn7296/Rocketeer7298 (113 frames in interrupted windows700..866), and Rocketeer7298/Pawn7300 (46 frames719..764). All pair minima/exposure ticks are retained; no named-pair-only qualification is claimed.

The requested regression trace is confirmed: at375 the candidate Shell7301 Move matches ACH-915 TurnChecked exactly, destination `(1414.792,1048.4435)`. At390 it changes to `(1436.8569,1042.6173)` versus ACH-915 `(1532.2867,1189.5448)`; first native difference from ACH-915 is391. Both candidates differ from Nominal beginning376. First current candidate/control positioning phase/focus difference is930: control surround/factory7306, candidate formation/no focus. These ordering facts establish the follow-up activation; they do not alone prove the later delay's complete cause.

All original six main units fire. Native launch counts, Nominal -> candidate: Pawn7296 50 ->56, Blitz7297 63 ->39, Rocketeer7298 5 ->4, Centurion7299 17 ->16, Pawn7300 65 ->31, Shell7301 5 ->4. Native actions are261 ->278 Moves,9 ->15 Cancels, zero explicit Attacks. Actual pre930 movement persists, with Shell7301 path1333.64 ->1199.80 units and Blitz7297 1369.54 ->1268.53; all six main units exceed1000 units. Both lose scout155; candidate loses Blitz1661 and Pawn7300 1723, while control loses Pawn7296 1344 and Pawn7300 1413. Equal total losses thus do not imply identical survivors.

Runner SHA256 `61f5ecdbe395724dd5427c9323e888b6ff40d6850bd532e8efa5f57617473188` was explicitly authorized, frozen, executed twice with return code0, and verified unchanged together with all frozen inputs. Parent supplied145-source post-build revalidation for the source archive below. Both full captures and native actions/decisions remain under `runs/ach-921/full`; `analysis.json` contains control/gates/ACH-915 comparison, `motion-detail.json` movement/launch-context/deaths, and `execution-receipt.json` closure. Free space after analysis was1.63GiB. No source/build/product edits or promotion occurred.

## Preparation record

The harness copies ACH-915's exact first-case design: production C1, ringed-nest seed43, side0 separated transit, nominal versus turn_checked prediction; Stable stations, Assigned formation, All plan mask, opposition, stats and retained goals unchanged. Both paired scenario files, catalog, map and C1 model independently match ACH-915 byte for byte. Resources are frozen under `runs/ach-921/frozen`; `preparation-receipt.json` and `readiness.json` record identities and parity. No product, prior evidence, source or observer file was edited.

Root-supplied candidate source archive SHA256: `3b178d420fee00266db1b6e3867d2f3df756687d7aea1b6315159e4258449088` (145 source/fixture files). The stated change removes the misleading nominal-clearance activation precondition while retaining other guards; source correctness review is outside this harness preparation.

Fixed gates remain exact ACH-905 Nominal summary/all native hashes/objective-clock parity, improved common pre930 global spacing, retained objective success, no added casualty and no slower first objective success. Global and named Blitz7297/Shell7301 gaps/exposure, native movement, firing and actual commands remain visible; better spacing cannot pay for an extra casualty.

`pilot.py` requires explicit `--execute --runner PATH --runner-sha256 HEX`, freezes and verifies that binary, permits at most two workers, enforces1GiB free space, and preserves existing outputs. `analyze.py` adds the first native divergence against ACH-915 TurnChecked plus all side0 native actions at375/390 for ACH-915 and both new modes. This can establish whether375 is unchanged and390 changes without assuming either result in advance. Python syntax/preparation and all input-parity assertions passed.

Only the two first-case full captures are prepared. No broader matrix or follow-up execution is authorized here; no native result is claimed.
