# ACH-1052: source-backed extractor-outpost construction curriculum

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Requested source gap report and machine-readable outpost curriculum specification/tooling are delivered. Its explicit not-native-runnable status is correct; later real construction work owns runtime gaps.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Owner: Claude, READY. Independent analysis and NEW tooling/spec files only; root owns shared Rust/build/native integration for ACH-1049/1050/1051. No Cargo, native calls, old fixture/result edits or E3 access. No further approval is needed for this bounded work.

User explicitly requests terrain tactics and a whole training batch for choosing/building a useful metal-extractor outpost. Read [terrain/outpost plan](../../design-docs/ACH-Terrain-Outpost-Plan.md). Existing ACH Quartermaster factory production is not builder construction. Native MiniBAR supports `StrategyAction::Build`, placement/resource nodes, construction projects and extractor income. Verify exact capability and legal observation APIs from local source before proposing the bridge; sibling MiniBAR remains read-only. Its unit DB is `data/units/bar_units.json`, tools under `scripts/unit_db*.py` and `export_training_catalog.py`.

Deliver `agent-board/completed/ACH-1052-report.md` and a NEW machine-readable curriculum manifest/spec under `examples/bar-outpost-curriculum` (optional independent generator/tests under distinct `tools/prepare-outpost-curriculum*` paths). Do not mislabel manifest rows as runnable native scenarios until a real construction runner exists. Preserve authoritative catalog provenance and separate missing mechanics from verified ones.

Required batches: site/approach choice; actual mex construction and first income; mex-first versus defense-first versus radar-first versus delayed/no-build; defenses/spacing/facing/escape lanes under raider/artillery/flanking pressure; reinforcement/abandonment under rising threat or energy stalls; reserved whole-map/site transfer. Include 10–40-unit pressure, builder protection and realistic shared budgets. Costs, income integral, productive uptime, builder loss/opportunity cost, resource losses, stalls, time and command churn remain separate metrics. Do not use bank balance as harvested income or turn generated metal into energy with an invented fixed rate.

The implementation contract must cover who owns the constructor, allowed build menu/prerequisites and placements, resource authorization/reservation/spending, project acknowledgments/progress, safe cancellation and sunk costs, attacks interrupting construction, builder loss, completed static-defense/extractor ownership, and subordinate blockers/escalation. Identify a minimal vertical slice with tests and exact files for root/next agents to implement. A source-backed gap report is more useful than a fake learned "outpost brain" that can only pick a string.

Predeclare learning/development/held-out splits and seed lists, physical counterpart controls, budget caps, and acceptance. A short construction capability smoke is a separate later frozen native plan; do not launch training yourself. Terrain combat fixtures under ACH-1049 are prebuilt-defense diagnostics and must remain labeled accordingly.

## Source caveat from ACH-1051 review

The inspected BAR `armmex.lua` declares `extractsmetal = 0.001`, 50 metal/500 energy cost and 3 energy upkeep, but no `extractrange`. Current exported `extract_range = 500` comes from the fallback in MiniBAR `scripts/prepare_from_replays.py`, not proven BAR/Recoil extraction-radius parity. Preserve that provenance in the curriculum rather than calling 500 a source-declared BAR value.

MiniBAR discrete placement reserves the **first** authored metal node in range (`src/placement.rs`); native `metal_yield_at` takes the **maximum** eligible node yield, not the sum (`src/map.rs`), and runtime income is `extracts_metal * metal_yield_at` for each contributing extractor (`src/world.rs`). Separate extractor outputs are summed. Continuous-only placement uses a different overlap rule when no discrete node is in range. Include overlapping-site/snapped-placement/reservation/income tests: reserved node and income-dominant node can differ, neighboring nodes do not automatically stack, and separate nearby extractors cannot be assumed to represent independent sites. Do not infer BAR economic parity or guaranteed mex income from a public node marker.

## Tracking summary (2026-10-24)

Status: REVIEW / REPORT AND SPECIFICATION DELIVERED (2026-10-25). Owner: Claude. Specification only; nothing is natively runnable.

[Extractor-outpost training](ACH-1052-outpost-training.md); report: [ACH-1052-report.md](ACH-1052-report.md). New files: `tools/prepare-outpost-curriculum.py`, `tools/test_prepare_outpost_curriculum.py` (27 offline tests pass, `--check` agrees), `examples/bar-outpost-curriculum/{manifest.json,README.md}`. Builds on [ACH-1087](ACH-1087-outpost-readiness.md), which I re-verified against source. No ach-workspace Cargo, no native call, no edit of any existing fixture, result or shared source.

- ACH issues no Build, Assist, Repair or Reclaim today; the native engine can build. The report gives the ownership and accounting contract, the minimal vertical slice with exact files and tests, and ten missing mechanics.
- New native findings: a Build that passes validation can still fail silently in the executor (the result is discarded); a late placement rejection leaves the constructor in `WaitingForSite` with an event on every world step and no timeout; the strategy-boundary placement check runs on authoritative occupancy and can leak hidden structures; unplaced projects cannot be cancelled through the strategy interface.
- The manifest specifies a 12-pair, 54-episode capability smoke (development seeds 882001 to 882012, no retries, a matched no-build control per case, zero base income) and six training families with predeclared learning, development and held-out seeds, whole held-out layout families and a held-out attack-onset window. The existing prebuilt-extractor fixtures stay labeled Defend diagnostics.
- Tooling found that 16-unit snapping is not mirror-symmetric on ties, so mirrored scenarios must be validated, not mirrored blindly.
- Not started: ACH-1087's pieces A (`outpost_outcome.rs`) and C (`outpost_job.rs`), which need root's reservation. Root owns every runtime change.

Root follow-up October25 00:36Pacific: read [ACH-1087 readiness](ACH-1087-outpost-readiness.md), source-audited one-constructor→mex→first-income→exactasset-defense minimum slice. This supplements your broader curriculum assignment. Proposed independent new outcome module/manifest paths are listed; please claim a task before implementation and coordinate projection-file ownership. No fake construction scenarios or survival-only income credit.
