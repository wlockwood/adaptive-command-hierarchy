# ACH-1163 delivery report

Implemented and reviewed October30,2026. Root owns integration; Claude provided read-only source notes. This delivery closes the pure preparation task; actual opening-pilot binding/qualification remains on ACH-1167/1162.

Source: new `crates/ach-minibar/src/opening/preparation.rs`, export in mod.rs, shared energy helper consuming receipt-bound wind, production runner binding and test-only legacy host wrapper, new preparation host fixture and integration regressions, CLI preview/manifest input-copy checks. The transformation algorithms and continued-production cycle were reused, preserving the original whole-side stage/validation ordering and initial completion boundary. Runtime consumes one immutable prepared result. No sibling MiniBAR changes.

Validation:

- `cargo test -j2 --target-dir runs/ach-809/target -p ach-minibar --test opening_preparation --test opening_energy --test opening_energy_plan --test opening_config --test opening_preflight --test opening_expansion`: 26 passed (10 new +16 existing).
- `cargo test -j2 --target-dir runs/ach-809/target -p ach-minibar --lib preparation`: 2 passed; source-stability mismatch and actual host queue/count/wind equivalence, no World.
- Two separate paired-hidden-world host tests passed under root; no World, and native observation filtering remains outside that evidence.
- `cargo build -j2 --target-dir runs/ach-809/target -p ach-runner --bin ach-opening`: passed.
- Two separate-process `--preview` calls matched stdout bytes, no stderr; exhausted ACH-1136/1161 ledger bytes unchanged. `runs/ach-1163/cli-audit.json` records executable/program hashes and 17 required/41 host jobs per side.
- `cargo test -j2 --target-dir runs/ach-809/target -p ach-core --lib`: all198 passed; full raw log in runs/ach-1163/core-unit-tests.log. Guard's seven additional checks pass but a separate executor-boundary finding remains on1164; this delivery does not close it.
- Initial missing-API RED was observed; zero-income prerequisite regression was observed failing before correction and passing afterward. Independent reviewer accepted both copy-drift and dependency fixes on re-review.

Frozen read-only preview capability: `runs/ach-1163/frozen-preview/ach-opening.exe`, SHA256 `3da0b208b6a49de5372096a931161355ac661223adefee76a4f8c9459f9f8b4c`; identity.json records selected source hashes. This is not engine process attestation or native qualification. No new native calls or qualification budget spent; failed pressure fixtures and exhausted contracts unchanged. No training, commit or promotion. Catalog path stability checks have a documented non-atomic limitation; later adaptive offers are deliberately excluded from the initial-program receipt.

See [results and command](../../design-docs/ACH-Opening-Preparation-Results.md), [plan](../../design-docs/ACH-Opening-Preparation-Plan.md), [executor](ACH-1162-opening-pilot-executor.md) and [receipt binding](ACH-1167-opening-pilot-plan-binding.md).
