# Passive pressure geometry and normalization

Build the canonical pure helper with the repository's normal Cargo dependency
graph, then supply its executable explicitly to the public schema-v2 normalizer:

```powershell
cargo build -p ach-minibar --release --bin ach-pressure-geometry
python -I tools/pressure_normalizer/normalize_pressure.py `
  --helper target/release/ach-pressure-geometry.exe `
  --run NEW-CAPTURE-DIRECTORY --side 0 --job 10 `
  --contract ROOT-FROZEN-V2-CONTRACT.json --out NEW-DIAGNOSTIC-DIRECTORY
```

Cargo's existing auto-bin discovery finds
`crates/ach-minibar/src/bin/ach-pressure-geometry.rs`. The helper only reads the
supplied public map/catalog/model and JSON-lines requests; it creates no World
and issues no actions. `--helper` is required. There is no automatic build,
tools-local executable, session-library lookup or ignored-run dependency in the
shipped path. Linux/macOS callers supply the corresponding executable path.

The normalizer pins the explicitly selected helper bytes before invoking it and
refuses a byte change during the query. A root-frozen build receipt must bind
those executable bytes to the canonical Rust source/dependencies before native
qualification. Running the normalizer needs only its Python readers/model,
explicit helper executable and supplied captures; Rust source is not a runtime
dependency. Hashes alone are not process provenance or launch authorization.

After the helper returns, the normalizer rechecks the model, map, catalog,
result and replay bytes before writing evidence or a summary. A changed input
refuses the diagnostic rather than publishing records with mismatched pins.

Run pure tests with `PYTHONPATH=tools`. Real-capture integration tests additionally
require `ACH_PRESSURE_CAPTURE` (result/replay/input directory) and
`ACH_PRESSURE_GEOMETRY_HELPER` (explicit built helper). Without those fixtures
they report a skip rather than depending on an ignored historical run. Required
CLI selection, path-with-spaces, helper drift and response-count tests run without
native fixtures. Never describe skipped real-capture checks as executed.

The pinned model, conditional drive/range/future-public-fire-path semantics and
shared response receipt validator are unchanged by this packaging change.
Current fire gates and missing exact causal threat attribution remain unknown.
The public reader remains `tools/pressure_availability.py` schema v2; root's
separate finite registration/controller gates still own native qualification.
