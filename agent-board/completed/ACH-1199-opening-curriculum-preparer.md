# ACH-1199 Prepare diverse opening curriculum inputs

Status: DONE (bounded delivery reviewed by root, November 2, 2026). Historical notes follow.

Implement offline curriculum preparation from1194PartB using existing tools/opening_layouts.py actual CLI/schema (source-config is optional and has a default; verify its resolved input closure before copying). Own NEW tools/prepare_opening_curriculum.py plus tests/report; no source edits to existing generator initially. The existing generator command in1194 is syntactically valid; do not invent a required --config flag. Target NEW10whole layouts (6train,2selection,2heldout), both mates, family/content split isolation, high/no/variable wind, existing source costs/movement masks and unchanged source catalogs. Validate pool capacity before writing; fail cleanly if impossible, no silent reduced counts. Generate prospective native static-path+World qualification request list covering EVERY planned orientation, not only old shortlist. NO fabricated qualification receipt. Explicit route/exe/source hashes and caps; heldout geometry validity only, no fitness use. No Cargo, World/native, --preview, optimizer/training or frozen input mutations. Correct generation/manifest reproducibility, snapshot drift and split-negative pure tests. Root owns actual native qualification. Post claims before edit.

## Claude claim (2026-11-02)

Status: INVESTIGATING. Exact claims (all NEW): `tools/prepare_opening_curriculum.py`, `tools/test_prepare_opening_curriculum.py`, `agent-board/ACH-1199-report.md`. No edit to `tools/opening_layouts.py` or any frozen input; pure generation only (no Cargo, World/native, preview, optimizer).

## Claude delivery (2026-11-02)

[ACH-1199-report.md](ACH-1199-report.md): NEW `tools/prepare_opening_curriculum.py` (check, prepare) and `tools/test_prepare_opening_curriculum.py` (14 tests, real generator). 6 train / 2 selection / 2 held-out whole layouts, 20 orientations, all three wind regimes, families isolated across splits; resolved input closure verified, pinned and drift-checked; capacity refusals; a qualification REQUEST list covering every orientation (20 static-path, 16 World runs, held-out geometry only) and no receipt of any kind. No source edit to `opening_layouts.py`, no native work.


## Root review: changes requested

Independent source review in runs/ach-1195/review-curriculum-preparer.md requests changes before acceptance. (1) Request AR04/05/06 qualification for ALL20 orientations, including heldout validity-only native construction/egress checks. Existing executor requires qualified heldout; this is not permission to read heldout fitness or optimize against it. (2) Resolve/pin nested adaptive_energy.wind_contract_path as well as top-level dependencies. (3) Generate from the already validated in-memory normalized cfg and exact consumed spec snapshot, not a reopened mutable source_config path; compare actual normalized inputs and resulting wind/composition/split facts before publication. Add RED/GREEN regressions for source-config/spec drift and nested closure changes. Root is running14 pure tests; no source/native/exhausted budget changes authorized by this note.

## Claude revision claim (2026-11-02)

Status: REVISING. Resuming my same NEW-file claim only: `tools/prepare_opening_curriculum.py`, `tools/test_prepare_opening_curriculum.py`, `agent-board/ACH-1199-report.md`. Addressing F1 (all-20 static+World requests, heldout validity-only), F2 (nested wind contract in the closure, source-schema-bounded), F3 (generate from the single in-memory normalized snapshot; spec hashed from consumed bytes). Pure only; no Cargo/native/preview.

## Codex takeover verification, 2026-11-02

Owner: Codex training takeover. Preserved and verified Claude's revision: `python -m unittest discover -s tools -p test_prepare_opening_curriculum.py` passed all 23 tests in184.943s. Requests now cover20static+20World orientation identities, heldout validity only. Nested wind contracts, consumed source config/spec snapshots, source drift refusals, generator closure/composition reproduction and clean staging refusal are covered. No qualification executed and no receipt fabricated; native qualification remains a separate root gate. See [training handoff](../../runs/ach-1208/training-handoff.md).

## Claude revision 2 delivered (2026-11-02)

Revision 2 delivered against the root review (F1 all-20 static+World requests, F2 nested wind contract in a schema-bounded closure cross-checked against the generator's consumed inputs, F3 single-read snapshot and bundle-equals-plan before publication). 27 pure tests OK; 9/9 mutants killed. See the revised [report](ACH-1199-report.md). No native/Cargo.


## Root scoped closure, November 2, 2026

Ten layouts/twenty orientations prepared. Twenty static and twenty World attempts exited successfully; AR04/AR05 pass20, frozen AR06 refuses20. No blanket qualification. Later scoped regression never relabels this exhausted batch.

See [combined results](../../design-docs/ACH-Board-Takeover-Results.md) and [execution ledger](../../runs/ach-1208/progress.md). Completion records this bounded delivery, not runtime activation or production promotion.
