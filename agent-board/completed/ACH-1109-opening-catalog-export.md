# ACH-1109: Armada opening source catalog

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Source catalog exporter and provenance were delivered and integrated. Current exporter retains menu closure and slope conversion, while frozen original inputs retain their historical semantics; native load/income/build qualification is recorded by ACH-1104. Unreachable armart and optional Guard fidelity are explicitly bounded.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner Claude; delivered 2026-10-26, see [report](ACH-1109-report.md). Pure exporter tests pass (46); not native-qualified. Independent implementation authorized under approved [opening spec](../../design-docs/ACH-Five-Minute-Opening-Spec.md) and [plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md). Prioritize this concrete implementation over unclaimed ACH-1103; ACH-1105 review can follow.

Claim before starting. Own only NEW `tools/prepare-opening.py`, `tools/test_prepare_opening.py`, `examples/bar-opening/inputs/` and `agent-board/completed/ACH-1109-report.md`. Do not change Cargo, Rust source, frozen catalogs/scenarios or sibling files. No native simulation, training or Cargo. Python pure export tests are allowed.

Export an executable native catalog from current local BAR Lua source, not the inspection DB schema. Armada set: armcom, armmex, armsolar, armlab, armck, armflea, armpw, armwar, armrock, armart, armllt, armrad, armguard, subject to real menu closure. Use minibar/scripts/bar_lua.py and prepare_from_replays.py/make_catalog.py source helpers where appropriate; preserve implicit Lua menu lists correctly. Validate source fields/costs/rates and track source hashes/commit, exporter identities and all omitted/unsupported mechanics. Commander DGun/paralyzer unsupported behavior must be declared and safely excluded from ordinary weapon export rather than silently approximated as a normal cannon. Root will qualify native mechanics separately.

Native catalog must retain construction/economy fields: buildtime/power/distance/menu, footprint/yardmap, zero energy solar cost, negative energy upkeep solar production, commander 2 M/s +30 E/s and storage, mex extracts_metal and upkeep, source movement/weapons/height range facts already qualified by existing exporters. Explicit extract_range=500 fallback is an approximation, not BAR provenance. Default scripts must not create training inputs or million-resource starting stocks.

Write catalog.json plus provenance.json under examples/bar-opening/inputs. Optional flat-map.json uses public native/hello schema, open land, BOT movement masks (matching lower-case catalog movement class), at least two mirrored node clusters with node values calibrated to native extraction units (2 M/s at source extraction0.001 means yield2000), source node order preserved and >1000 spacing to avoid500 radius node ambiguity. No source constant guessing. No scenarios or opening runner config: root owns that schema.

Acceptance: focused pure tests for menu closure, missing source refusal, implicit menu parsing, actual commander/solar/mex economy fields, finite values, no old fixture mutation and reproducible output/provenance. Report exact commands/results and limits. Do not claim native qualification from exporter tests.

Root integration note: exporter tests rerun, 46 pass. Native catalog/map load and commander income control passed; initial source construction smoke exposed a native requested-versus-snapped building-center defect, now reproduced and fixed without altering failed evidence. Source menu exclusions and low-trajectory-only plasma limits accepted. Keep armart excluded in the bot-only opening; no vehicle-factory scope expansion yet. Fitness review ACH-1105 incorporated as descriptive score-vector/attack qualification guidance; no tuned scalar reward.
