# ACH-1168 report: pressure-v2 construction-pressure fixtures

Status: delivered for review. No native episode, World, training, Cargo or commit. The only subprocess was the frozen `ach-opening.exe --preview` (SHA256 `3da0b208b6a49de5372096a931161355ac661223adefee76a4f8c9459f9f8b4c`), which neither simulates nor registers a call. Prior ACH-1133/1136 cases and their `not_created` status are untouched (their hashes are pinned in the manifest and tested).

Files (all NEW): `examples/bar-opening/pressure-v2/` with `pressure_v2.py` (generator, invariants, offline checker), `pressure-v2-map.json`, five case configs, `acceptance-criteria.md`, `qualification-proposal.json`, `preview-*.json` and `preview-receipts.json`; tests `tools/test_pressure_v2.py` (29 tests).

## What the design does about the ACH-1150 failure modes

| ACH-1150 finding | v2 response (checked on the effective preview, never the declared plan) |
| --- | --- |
| rolling_bootstrap strips every scripted mex after the first | no scripted forward mex. The forward extractor is the single adaptive expansion (`max_expansions = 1`); the map is a copy of the open map with exactly three nodes (home0, (1920,768), home1), so the ranker has one candidate (I2, I10) |
| planned LLT became early job 10; adaptive LLT also appeared | no LLT anywhere; `max_defenses = 0`, `max_power_topups = 0` (I3, I10) |
| `builder_work` appended 24 combat units | `adaptive economy` requires `builder_work`, so it cannot be turned off. `augment` appends `armwar` (270 metal) first and stops when it does not fit, so the metal limit is 1250: slack is 127 (side 0) and 216 (side 1), under 270. Preview shows host jobs == bootstrap jobs. A side with no Produce step appends nothing (calibration side 1) (I4) |
| first raider committed to home defense; second too late | a scout flea precedes two armpw on side 1 (as in 1133). This does not guarantee arrival; the calibration run measures the real window (see gaps) |
| energy opening rewritten | the energy decision and `plan_sha256` are registered receipts (I7, I8) |

Other facts established while designing (from source, not outcomes): an adaptive opening must start with a mex; the energy stage needs later-power slots, so both plans keep two generators after the lab; forward expansions require an escort of source value 70 (`require_forward_escort`), and one armpw is worth 69, hence the two scripted escorts. Escorts are therefore a deliberate part of the fixture.

## Case set (one intended intervention: `adaptive_economy.risk_priced_continuation`)

- Stage 1, seed 1168, horizon 6000, replay captured: `fe-calibration-risk-on` (side 1 builds economy only; shows the forward project can finish unmolested and measures its real window), `fe-pressure-risk-off`, `fe-pressure-risk-on` (identical except the flag).
- Stage 2, seed 1169, no capture, only if both Stage 1 pressure cases are `conditions_created`: the same pair again.
- Budget: max 5 native calls, 3 captures. Attribution rules, divergence-tick check and censored-WIP handling are in `acceptance-criteria.md`, written before any observation.

## Pure invariants (stage 0, must pass before any launch)

I1 input hashes; I2 one scripted extractor per side, at index 0, home node; I3 no defense job; I4 host jobs == bootstrap jobs and slack < 270 metal; I5 exact production census; I6 armck from the lab and escorts after it; I7 wind/energy receipt; I8 `plan_sha256`; I9 acyclic dependencies; I10 map nodes, forward node outside `home_radius`, discretionary additions. Negative controls build the 1133 failure shapes (appended army, early LLT, second mex) plus cycle, hash, energy and census drift; each fails the matching invariant. All five stored previews pass.

## Capability gaps and limits (stated, not worked around)

1. The forward extractor's identity is chosen at run time by the economic ranker; the preview cannot show it. Identity is therefore a native gate (N1: first adaptive armmex at exactly (1920,768) by the armck), and a different outcome is recorded as unsuitable.
2. Arrival of the harasser inside the 22.5 s armck build window (about 35 s travel for the builder, 34 s for armpw, analytic only) is not guaranteed; the calibration case measures the builder window but nothing tunes the harasser afterwards. If B/C miss it they stay recorded as `pressure_before_start` / `pressure_never_arrived`.
3. `plan_sha256` embeds the resolved config path, so the stored receipts are valid for this checkout path; re-preview from the frozen copy before registration.
4. The custom map is a fixture, not a normal map; it changes no unit stats, sensors or costs.
5. The guard/escort may leave its occupation scope (ACH-1164, pending); N4 records this instead of hiding it. Qualifying after the 1164 correction would make the escort observation more meaningful, but that ordering is root's decision.
6. Nothing here supports any pressure, success or learning claim.

## Verification

`cd tools && python -m unittest test_pressure_v2` (29 tests OK) and `python -I examples/bar-opening/pressure-v2/pressure_v2.py check` (107 checks, 0 failures).

## Proposed root commands (all prospective; nothing run)

1. Re-verify offline: the two commands above, then `python -I examples/bar-opening/pressure-v2/pressure_v2.py preview <frozen ach-opening.exe>` (pure) to refresh receipts for the frozen path.
2. Register a NEW bounded contract with `qualification-proposal.json` (5 calls, 3 captures), executable hash supplied by root.
3. Stage 1 in order, each as `ach-opening.exe --scenario examples/bar-opening/pressure-v2/<case>.json --out runs/ach-1168/<case> --qualification <registered manifest>`: `fe-calibration-risk-on`, `fe-pressure-risk-off`, `fe-pressure-risk-on`. Stop if the calibration case shows no forward job.
4. Classify with `acceptance-criteria.md` only; run Stage 2 only on the stated condition.


## November 3 staged real passive normalizer review

The missing real actor-public route/reach conversion is now implemented in a NEW staged bundle: [review and exact commands](../../runs/ach-board-20261103/pressure-normalizer/README.md), [eight-path apply-ready patch](../../runs/ach-board-20261103/pressure-normalizer/apply.patch), [receipt](../../runs/ach-board-20261103/pressure-normalizer/receipt.json). The applied isolated tools layout passes the original82 tests plus24 new station/real-capture/adversarial tests (106 total). A pure Rust helper linked to pinned immutable libraries calls actual native horizontal reach, checks full public masks/body/blocker geometry to an attack station outside the occupied target, and requires conservative future ballistic firing-path compatibility. Known fire-only wall/terrain enclosures refuse a positive witness. Current firing gates remain unknown; heading-independent conditional drive assumptions and reaction300 ticks are explicit.

The executable normalizer consumes actual own construction/project/token/LOS/native-feedback captures; exact cancel21accepted3256 and reset22/move23accepted3331 remain acceptance only. Missing selected threat-ID attribution stays unknown causal response. Full historical normalization is diagnostic/nonqualifying, never a change to old strictnot_created. All14 old gate input pins and7 preserved original snapshots still match. No live source activation, Cargo, World/native/training or budget reuse occurred. The NEW finite calibration/control/treatment proposal is ready for root source review; root must bind the post-V5 executable/controller and new registration before any call. Parent remains open for that qualification.
