# ACH-1059: BAR source-backed ground faction pools

Implemented `tools/export-faction-pools.py` and the small identity fixture
`tools/fixtures/faction-pools-v1.json`. Canonical keys are `armada`, `cortex`,
`legion`. Each has string arrays `combat`/`scouts` and string IDs
`radar`/`asset`/`product`. Metadata records actual BAR descriptions and tech
levels; resource and simulation statistics remain in the source catalog.

Qualified artifact: `runs/ach-1059/export-qualified/catalog.json` (43 definitions).
The initial requested `runs/ach-1059/export/catalog.json` is byte-identical, but
its wrapper stopped at a conservative effective-vs-raw cross-check. Subsequent
attempts were written into NEW directories; no earlier exports were overwritten.
Only `export-qualified` contains the complete independent MCP records, freshness,
manifest, pool metadata, provenance and checked catalog. `probe` retains the
armzeus source rejection. `export-verified` retains the second diagnostic attempt.

The pool is 10 Armada combat + 1 scout, 11 Cortex combat + 1 scout, 13 Legion
combat + 1 scout, and 2 static mission assets per faction. It spans T1/T2,
infantry, raiders, tanks, skirmishers, artillery and heavy assault roles. Static
radars/factories stay outside combat sampling; each factory can build its named
product. The generator controls counts and resource-value parity; unequal counts
are expected. Value convention is actual metal + actual energy / 60.

Run a new export:

```
python -B tools/export-faction-pools.py --minibar-root D:/code/BAR/minibar --bar-root D:/code/BAR/Beyond-All-Reason --out runs/NEW-PATH/export
```

Validation:

- Six focused tests pass with `python -B tools/test_export_faction_pools.py`.
- Actual unit DB MCP `get_units` + `check_db_freshness` returned all 43 units,
  43 checked, zero differences, up_to_date=true. The MCP checkout commit is null
  in this restricted environment; the source export independently resolved BAR
  revision `138018b6b2005cac07b4389d750c9d1f0273c0a4` and source-file hashes.
- The source exporter accepted all 43 selected definitions, rejected none.
- Independent checks verify source identity/faction, ground/mobile/non-builder
  combat/scouts, factory product compatibility, health, metal/energy/buildtime,
  speed and every mount's range/reload/default-armour damage.
- Actual source movement classes are `bot2`, `bot3`, `hbot4`, `htank4`, `mtank3`,
  `sbot2`, `tank2`, `tank3`, `tbot3`; MiniBAR's adapter may also require `BOT`.

Explicit source-converter caveats, preserved without normalization:

- `corcan`/`corsumo` have inert zero-damage bogus mounts with source-converter
  range 0, while MCP applies the engine's absent-range default 10. The independent
  check permits that specific zero-damage bogus/default discrepancy. Native
  import bounds still need checking by the integrating agent.
- `legrail` has an AA-only mount with raw default damage 1 and VTOL target filter;
  MCP's *effective land* damage is 0. Catalog verification compares raw default
  damage and preserves the target filter, rather than inventing land damage.
- `armzeus` was explicitly excluded because the canonical source exporter
  rejects `spark_forkdamage`; no unsupported gadget was silently dropped.
- Combat pools exclude air/naval/builders/commanders/static/shield/carrier and
  stockpile units. Exporter rejects unsupported naval/carrier/area/cluster/spark
  mechanics. These source conversions are bounded tactical approximations,
  not proof of native BAR equivalence. No training or native binary runs here.

All prior catalogs, MiniBAR/BAR source, shared Git index and unrelated source
files were left untouched. Runs are ignored artifacts; fixture/exporter/tests
are reviewable source changes. Integration/native checks belong to the parent.

## Independent generator review (read-only)

Reviewed `tools/prepare-procedural-battles.py`, its tests, core initial grouping,
mission-target validation and revision2's actual 24-case generated bundle. Ran
four temporary 8-case bundles with real qualified catalog/pools, seeds 0, 1,
1061, 8675309 and max_units 512. All 32 cases respected both-side count bounds,
faction membership, recalculated source metal + energy/60 totals, spawn body
clearance and initial mobile-cell passability. No native/Cargo/training runs.
Detailed bounded findings are in `runs/ach-1059/review.json`.

Actionable medium finding sent to parent: `budget_roster` has no diversity rule,
while own-side sampling explicitly enforces more than one definition for counts
>=3. Actual revision2 train/0000 has 60 Legion scouts as the enemy force;
development/0003 has 8 armmanni. Temporary seed0 additionally produced 14 armflea.
If both sides are required to be mixed groups, enforce/test diversity during
enemy budget matching (including bounded fallback when diversity is infeasible).
Otherwise explicitly name homogeneous/scout-swarm encounters as a separate family.
This affects the stated mixed-group sampling requirement, not budget arithmetic.

Low-priority disclosure: both physical radar towers are always placed 320 elmos
from the protected factory, including the attacking side's radar. This is legal
initial physical sensing and meets named objective visibility checks, but it is
an authored forward radar already inside the opponent's deployment area. State
that assumption in the manifest to avoid presenting this as ordinary rear-area
radar placement or scouting learned by the actor.

Other checks: train/development seed domains are distinct and case-local; stock
fixture names belong to the correct factions; actual mobile budgets use source
costs and declare fixed assets separately; raid/defend target ownership matches
the runner's objective validation; regions include the asset; map masks cover all
spawned mobile movement classes plus BOT. Source masks intentionally do not claim
BAR movement-slope parity, already disclosed. Observed revision2 parity is
0.8529..1.1498 enemy/own value against the declared +/-15% tolerance. No additional
blocking correctness findings identified within this bounded review. Native
import, long-run navigation and mission success remain the parent's checks.

## Final corpus review closure

Rechecked `runs/ach-1057/final/generated` directly after the generator fixes:
24 cases, 48 mobile forces, 182 selected scouts, 72 static asset records. All
forces of at least three have two or more distinct *combat* definitions; scouts
never exceed floor(force size / 10); singleton/pair forces contain combat units
only. Every selected scout has exactly one matching reconnaissance assignment
from tick0 through max_ticks, and its side enables evasive scouting. Recorded
initial squad counts correctly exclude detached reconnaissance scouts. Observed
force sizes are 1..295 within configured 1..320 bounds.

The former enemy homogeneous-roster finding is closed for this final corpus.
Every fixed asset record's side/name/definition matches the actual spawn, and
metal, energy and weighted value match the actual copied catalog. Mobile costs
and target-relative budget tolerance also match independently recalculated values.
All manifest output SHA256 hashes verified. Final closure evidence is appended to
`runs/ach-1059/review.json`. Review remains Python/read-only: native import,
long-running trajectories and mission outcome claims rely on the parent's
separate validation, not this review.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / SOURCE AND NATIVE IMPORT VERIFIED. Owner: GPT-6.1 Sol Medium /root/faction_catalog + root.

[Faction pools and independent review](ACH-1059-faction-pools.md); 43 source/MCP-verified definitions, all nine faction matchups, final mixed/scout/value/asset rules verified.
