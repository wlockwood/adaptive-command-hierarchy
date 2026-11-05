# ACH-1147 Whole-layout opening inputs

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Finite immutable source-backed layout/split generator delivered and integrated with actual sweep input. Whole families/geometries and reversal twins share split; slope-derived movement masks are elevation-invariant; provenance/parity and explicit pending native acceptance are present. Native qualification was expressly outside this generator task.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: READY. Owner: Claude / delegated helper.

Implement NEW tools/opening_layouts.py and NEW test_opening_layouts.py. Generate a finite source-backed opening layout/split manifest based on current prepare-opening-expansion patterns, preserving ordinary Armada commander starts, resources, source closed catalog, buildability, wind handling and factory egress. New immutable output only. Whole-layout (geometry/resource/topology) split into train/selection/held_out; reversal twins belong to same split, seeds never count as a new layout. Avoid high-plateau impassability mistakes: movement masks follow slope/source classes, not elevation. Prefer a small set of simple explicit geometric layouts and source wind regimes with clear generation bounds over elaborate speculative procedural maps. Emit map/config/content hashes, layout-family IDs, reciprocal orientation IDs, input provenance, movement/site/metal-yield parity checks and split leakage rejection. Pure checks only, no native outcome tuning. Do not edit existing examples/generators/current profile. API generate_layouts(source_config,out,seed,counts)->manifest + CLI. Outputs are unqualified proposals until root physical checks. Author pre-run acceptance requirements and optional representative shortlist for later finite qualification.


## Coordination

Parent ACH-1136, continuing the already approved Five-Minute-Opening specification and user instruction to delegate aggressively until at least02:00PDT October29. Read design-docs/ACH-Opening-Learning-Boundary.md and ACH-1141-report.md as a proposal; root rules below are authoritative. IDs1143/1144 are already assigned to review/health audit; do not reuse the report's suggested IDs. Source-only/pure tests; NO native Worlds/episodes/optimizer campaign, no pilot training, no git commits. Current overnight training and frozen prepared profile remain untouched. Root owns all module exports, Cargo/shared cache (-j2 existing ach-809 target), host/CLI binding, native finite contract. Python tests can run independently; Rust tests root will run or coordinate an explicit window. Do not edit root/shared/other agent files. Post exact API EARLY so downstream helpers/root can consume it, then independent meaningful tests and handoff. New files must stay small and focused. No weakening legal observations, masks, builder leases, admission/egress, risk fences or resource accounting.

## API / manifest format v1 (posted early by Claude; consume this, details may only grow additively)

Files: `tools/opening_layouts.py`, `tools/test_opening_layouts.py` (both NEW). Pure Python 3, no Cargo/native.

```
generate_layouts(source_config, out, seed, counts) -> manifest(dict)
  source_config: dict | path-to-JSON | None (None = DEFAULT_SOURCE_CONFIG: repo adaptive-inputs/scenarios/expansion arms, wind contract, movement fixture)
  out:    directory that must not exist or be empty (immutable; refuses overwrite; files created exclusively, manifest.json written last)
  seed:   int in [0, 2**31). Only drives split allocation order, wind-regime rotation and derived episode seeds. Never a layout dimension.
  counts: {"train": int>=1, "selection": int>=1, "held_out": int>=1, "seeds_per_layout": int 1..8 (default 2)}   # counts are WHOLE LAYOUTS, twins/seeds not included
verify_manifest(path) -> list[str] problems (empty = consistent: file hashes, manifest hash, leakage, parity, reciprocity)
check_split_leakage(manifest_or_layouts) -> list[str]
CLI: python tools/opening_layouts.py generate --out DIR --seed N --train 3 --selection 1 --held-out 2 [--seeds-per-layout 2] [--source-config FILE]
     python tools/opening_layouts.py verify DIR/manifest.json
```
Output tree: `OUT/manifest.json`, `OUT/maps/<layout_id>.json`, `OUT/configs/<layout_id>.<A|B>.<arm>.json` (arm in baseline|rolling|protected, the exact expansion-arm overlays; `capture_replay=false`; `seed` = source seed, consumers override it with a manifest `episode_seeds` value).

`manifest.json` top level: `schema:"ach-opening-layouts-v1"`, `status:"unqualified-proposal"`, `generator{...sha256}`, `seed`, `counts`, `inputs[{role,path,sha256,bytes}]`, `source_config_sha256`, `bounds{}`, `splits{train:[layout_id],selection:[..],held_out:[..]}`, `layouts[]`, `leakage{disjoint_keys,family_policy,violations:[]}`, `rejected_candidates[{geometry_id,reasons}]`, `acceptance[{id,requirement,checker,status}]`, `shortlist{purpose,items[{layout_id,orientation_id,arm,config,seed}]}`, `files[{path,sha256,bytes}]`, `manifest_content_hash`.

Each `layouts[]` entry: `layout_id` (`<family>.<variant>@<wind>`), `family_id`, `geometry_id`, `split`, `wind{regime,min,max,allowed,expected}`, `hashes{map_content,geometry,terrain,resource,topology}`, `map{path,sha256,bytes}`, `nodes{total,added,total_yield}`, `episode_seeds[int]`, `parity{checks[{id,pass,detail}],all_pass}`, `metrics`, and `orientations[2]`: `{orientation_id (<layout_id>#A|#B), reciprocal_orientation_id, role, sides_swapped(bool), side_metrics[2], configs{arm:{path,sha256,identity_hash}}}`. Orientation B = same map with `starts` and `plans` both reversed (reversal twin, same split by construction). Episode key = (layout_id, orientation_id, seed); only layout_id is a split unit.

### Revision 1 (answers root's ACH-1148 alignment request; supersedes the `layouts[]` shape above)
- `manifest["layouts"]` is now a FLAT list of ORIENTATION records, two per whole layout, shaped for `opening_sweep_plan._normalize_layouts`: `id` (= orientation id `<layout_id>#A|#B`), `split` (`train|selection|held_out`), `family_id`, `content_hash` (map content hash, shared by the two twins), `reversal_of` (= `reciprocal_orientation_id`, the other twin's id, same split and family by construction). Also `layout_id`, `orientation_id`, `role`, `sides_swapped`, `hashes`, `configs{arm:{path,sha256,identity_hash}}`, `side_metrics`, `episode_seeds`.
- Per whole-layout data (wind, nodes, parity checks, metrics, map file) moves to `manifest["whole_layouts"]` (one record per layout, listing its two orientation ids). `counts` always refer to `whole_layouts`.
- Family policy is `disjoint`: a `family_id` never appears in two splits (the sweep tool rejects that anyway), content hashes never cross splits.
- Pinning: consumers should pin the sha256 of the FINAL bytes of `manifest.json` (the CLI `generate` prints it and writes `OUT/manifest.sha256`). The embedded `manifest_body_sha256` is a separate integrity field (canonical JSON with that key removed) used by `verify`.

Root verification October29:27puretests passed; generated actual4wholelayouts8orientations and verified manifest, then generated/verified a44call scripted-sweep proposal against that exact manifest. All native acceptance remains pending. Code/generator delivery is REVIEW; no native qualification or training claim. Source/build window released under ACH-1136 handoff.
