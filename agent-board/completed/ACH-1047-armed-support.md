# ACH-1047: Actual armed support at withdrawal destinations

Status: OFFLINE VALIDATOR IMPLEMENTED / NO NATIVE QUALIFICATION. Owned files: `tools/armed_support.py`, `tools/test_armed_support.py`, and small audit artifacts under `runs/ach-1047`. No shared Rust, Cargo, native execution, old-fixture or index changes.

The validator requires actual positive damaging weapon capability and range from the pinned catalog. A friendly radar marker, factory, builder, role or unit name does not establish armed support. An armed fixed structure is valid; an armed factory/builder is not rejected merely because of its role. Explicitly unarmed definitions, zero damage/range, paralyzers, interceptor-only or air/submarine-only mounts do not certify ordinary ground-pursuit support. Missing required weapon facts stay unknown; stockpile/manual-fire readiness is also unknown without an explicit readiness/order contract.

## Generator API

```python
from armed_support import validate_armed_support

report = validate_armed_support(
    catalog,                       # full export or unit_catalog definition mapping
    support_spawns,                # explicit records: id/name, definition, side, position
    withdrawing_ids,              # actual controlled roster, same ID namespace
    rally, arrival_radius,
    side=0,
    approach=incoming_centroid,    # derives near rally-boundary entry; or entry={x,z}
    assembly_stations=stations,    # optional [{id, position:{x,z}, radius}]
)
```

Each support must be friendly and outside the withdrawing roster. IDs must be unique; supplied active/health/health-fraction facts must describe a living active unit. Missing catalog/position/side/capability facts cannot produce a positive certificate. Absent active/health values mean declared scenario-spawn defaults, not a current live observation. Caller must supply the real controlled roster; an arbitrary omission cannot create independent support authority. Inputs are not mutated and no external I/O occurs in the helper.

`assembly_covered` always describes the **entire original arrival disk**. By default, positive certification requires one actual damaging weapon's range disk to contain that whole disk. Partial unions are conservatively unknown unless an uncovered witness disproves coverage; sampled points never establish full union coverage. Optional `entry`/`approach` coverage is separate in `entry_covered`.

For large assembly areas, optional `assembly_stations` certifies the **declared physical station disks**, without requiring coverage of unused space. Every station needs a unique ID, known positive body radius and center inside the unchanged arrival circle. Each positive station certificate requires its physical disk to fit one actual damaging weapon range. Empty, duplicate, outside-circle or unknown-radius station sets are rejected. `assembly_scope="explicit_station_disks"`, `stations_covered` and per-station `station_coverage`/`support_ids` distinguish this claim; `assembly_covered` still reports the full disk separately. With this option, overall `status` evaluates station coverage plus any requested entry. Without it, `status` evaluates full-disk coverage plus entry. `covered`, `uncovered` and `unknown` remain distinct.

No certificate proves a native launch, hit, route, reload, target eligibility, visibility, mount orientation, obstruction clearance, resource readiness or continued survival. `confirmed_fire` is always false. `resource_value` totals eligible declared-support replacement costs in separate metal/energy fields; missing cost facts remain `null`, with no conversion or inferred zero. Actual firing and support effectiveness remain root's native verification work.

Current adapter limitation: all own mobile Combat units join the controlled platoon. New scaled curriculum therefore uses separately declared **static armed Structure support**, not purported independent mobile reinforcements. This is an explicit fixture limitation. Centered support is allowed if constructive station-capacity and reservation checks account for it; the validator does not impose a blanket ban on structures inside the arrival disk.

## Read-only ACH-1043 audit

`python -B runs/ach-1047/audit_1043.py` inspected exactly ten training/development Withdraw inputs in `examples/bar-withdrawal-controls`, using its pinned catalog and adapter-equivalent own mobile Combat roster exclusion. It derives entry from the declared withdrawing centroid. Results and before/after SHA256 receipts are in `runs/ach-1047/audit-1043.json`; all 12 inspected source files remained byte-identical. No evaluation/E3 input or historical result was modified.

| Existing family, both a/b variants | External armed rally support | Nominal full disk / entry |
| --- | --- | --- |
| supported-fallback | Actual damaging fixed weapons | Covered / covered |
| damaged-valuable-regroup | Actual damaging fixed weapons | Covered / covered |
| outmatched-escape | **No such armed external support** | Uncovered / uncovered |
| overrun-fast-escape | **No such armed external support** | Uncovered / uncovered |
| parity-hold-control | **No such armed external support** | Uncovered / uncovered |

Thus six of ten existing Withdraw destinations do not satisfy the requested armed-support requirement. An unarmed radar counterfight marker does not repair those destinations, nor do the withdrawing units count as their own support. The parity family remains a comparison control; unsupported Withdraw arms must not be presented as positive teaching evidence for retreat toward friendly fire support. This audit does not reinterpret or overwrite frozen native outcomes.

## Verification

`python -B -m unittest discover -s tools -p test_armed_support.py` passes **18 tests**. Tests cover real weapon versus radar/role labels; friendly/active/health/roster exclusion; range and exact boundaries; missing facts and resources; EMP/interceptor/manual/stockpile restrictions; conservative union handling; explicit station scope, uncovered body disks and invalid station sets; catalog/spawn schemas; duplicate identity; input immutability. Tests first failed before implementation/API extension. The audit exercises actual pinned catalog weapons. No Cargo, native call, training or new cache was used.

ACH-1046 has the import API and optional station certificate for its new scaled fixtures. It must disclose entry coverage, station coverage and full-circle coverage separately, keep actual catalog ranges, and retain constructive capacity/reservation evidence. Neither a positive geometric certificate nor issuing a native action is confirmed useful fire participation.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / OFFLINE VERIFIED. Owner: GPT-6.1 Sol Medium /root/orderly_withdrawal + root.

[Armed withdrawal support](ACH-1047-armed-support.md); 18 tests, actual damaging weapons and entry/station geometry, six unsupported historical cases audited without mutation. Operations destination selection remains separate.
