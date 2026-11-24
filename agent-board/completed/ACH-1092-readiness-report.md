# Current terrain source and arm readiness, November 2, 2026

ACH-1092 and ACH-1054 stay open. Current source implements pinned route kinds and compact selections; it does not establish native route execution, useful distinct corridors, outcome headroom or learning benefit. No native/World/preview/Cargo/optimizer process was started by this worker. Earlier budgets and frozen1208 source/evidence were untouched.

| Boundary inspected in current source | Actual behavior and remaining gate |
| --- | --- |
| `terrain_navigation.rs`: `configure_route_capture`, `process_with_guards` | Explicit pins are separate from cached geometry, refreshed on the common Safer schedule. Mission/ownership/class changes end pins. This is already implemented; do not reimplement W1. Pins currently affect every controlled mover, so these are whole-arm interventions rather than one designated unit's credit. |
| `runtime.rs`: BotConfig and navigator call | Defaults omit route pin/capture. Coordinated runtime invokes the configured navigator; no trainer is implied. |
| `terrain_choice_capture.rs`: `SelectionRecord` | Exact31 inputs, masks, selected geometry hashes, refresh/pin and proposal/mission correlation exist. Hash distinction is candidate geometry, not native execution. |
| `ach-minibar/src/runner.rs`: `CompactRouteSelection`, `compact_route_selections` | `final_issued` joins final core authorization by proposal/unit/owner/epoch/mission/revision. It is not a native ACK, application, movement or arrival receipt. No such inference is made by the readiness audit. |
| `terrain_choice_facts.rs`: `measure_path` | Existing nominal-circle complete-polyline facts now include optional `physical_static_shapes`, from Claude's newly applied `measure_path_shapes`. Legacy omitted field deserializes unknown. Tube width remains the nominal-circle lower bound and is not physical group capacity. |
| `terrain_station_capture.rs`: `capture` | Opt-in Station now requires known catalog-shape clearance as well as prior nominal checks. Blocked rectangle or absent footprint cannot enable Station. Known-body clearance still discloses unavailable public map blockers. Default/Off behavior and parent mission authority are retained. |
| `terrain_station_capture.rs`: `refusal_allowed=false` | Refuse remains masked. A pure choice constant cannot cancel a persistent native Move. W2b requires explicit parent refusal authority plus real CancelOrders/clear-fire ACK correlation and a finite stopped lifecycle across runtime/command/feedback ownership. |

## Delivered source and pure checks

- NEW `tools/terrain_route_readiness.py`: prepares self-contained hashed derived inputs, checks hashes/config schedule/seed/horizon/bounded output, optionally compares current source hashes, and audits missing/duplicate/mixed-build/incomplete table rows, malformed features/masks/geometry identity and determinism twins. It never runs native code. Native receipt transport remains an explicit unconditional unavailable gate; caller-supplied execution booleans cannot create headroom qualification.
- NEW `tools/test_terrain_route_readiness.py`:6 pure tests passed with `python -B -I tools/test_terrain_route_readiness.py`. Includes altered/rehashed wrong refresh schedule, source drift, path traversal, preserved Off/horizon, duplicate/assessment/output refusal, missing/timed-out/mixed-build rows and false candidate distinction.
- NEW `crates/ach-core/tests/terrain_static_shape_capture.rs`:3 pure tests for real armlab rectangle-vs-circle admission, missing footprints and legacy unknown deserialization, and known-body clear with public-blocker reservation/Refuse masked. Root owns Cargo execution; this report does not claim those tests passed before root confirmation.
- Shared edits limited to `terrain_choice_facts.rs` optional diagnostic capture and `terrain_station_capture.rs` admission. Rustfmt on the new Rust test and scoped `git diff --check` passed.

## Concrete prospective inputs

[Proposed contract](../../runs/ach-1092-readiness-prospective-v1/contract.json):6 explicit non-assessment cases, four arms per case (Off, pinned Shortest, pinned Safer, existing gated Safer), plus exact input twins for both pinned arms. Maximum36 calls, zero retries, no automatic promotion. Both forced arms use `terrain_navigation=safer` and differ only in the explicit pin. Seeds, finite22800-tick horizons, missions, opponent and mechanics are preserved. The contract pins current source SHA256 and derived config/catalog/map bytes; build identity is intentionally null and status is `PROPOSED_NOT_AUTHORIZED`. Inputs exist; no call was allocated or executed.

Selected cases: optimization choke/bypass and hill decoy; validation choke/bypass and ridge; retention flat and actual quiet Hold/OccupyUntil choke. Topology ancestry/split labels are retained; assessment is refused. This is a small diagnostic proposal, not the old70/102/131 plan, the full218-case curriculum, a positive label set, or a one-mover training contract. Small original force sizes1-2 are preserved. A matching frozen executable, actual native acceptance/movement capture and root-issued NEW budget remain necessary before execution. The generator manifest's prior source identity remains provenance of those preserved inputs, not an assertion that generator bytes are current.

```
python -B -I tools/terrain_route_readiness.py check runs/ach-1092-readiness-prospective-v1 --source-root .
```

Preparation/check exit0 means source/input preflight only. Evidence audit returns exit3/unknown, preserves failed/no-choice rows, and reports no headroom until real native transport and reviewed gates exist. Historical v6/v7 proxy statistics are not substituted for current outcomes. No learner is justified yet.

## Next bounded work

Root source-checks the applied footprint adapter and diagnostic admission, including all-off parity. Then implement native acceptance/application/movement correlation in a separately owned source slice and freeze the final build/input table before considering any newly authorized bounded calls. W2b refusal/ACK and public blocker completeness remain explicit cross-boundary tasks; they cannot be completed honestly inside a new disconnected pure helper. Do not promote Station as physical full-world clearance or train width/staging/usefulness labels from these diagnostics.
