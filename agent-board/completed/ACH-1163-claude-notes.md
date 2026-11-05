# ACH-1163 Claude analysis notes (read-only; no source changed)

Analysis only, for the root implementer. Claude stood down on root's reservation. No source, Cargo, native or board-row change was made, and no cargo lock was taken.

## Map of the existing preparation path (`crates/ach-minibar/src/opening/runner.rs::run_opening_with_failure_diagnostics`, about lines 1603-1750)

1. `c.validate()`. Load the map JSON, then `CompiledMap::compile`. If `adaptive_energy` is set, `wind_expectation(contract, map.wind_min, map.wind_max)` gives `(build_allowed, expected_output)`. A map size mismatch is an error.
2. Load the catalog with `minibar::catalog::load_catalog(...).units.into_values()`. If wind building is not allowed, `armwin` is removed from every `build_options`. Then `WorldCatalog::new`. If `adaptive_energy` is none, `validate_opening_catalog(c, ...)` runs on the original config. Otherwise it runs later, on the energy-effective config.
3. `DefenseSiting::new(map, catalog)` is created and shared with the hosts. It contains a Mutex egress cache.
4. World construction follows. `wind_output` is `expected_wind.map_or(0.0, ..)`, so it is 0 when `adaptive_energy` is off. The commander is spawned with `spawn_active`: East for side 0 and West for side 1, at `starts[side].position` verbatim, with health `def.health`.
5. Transform A, only if `adaptive_economy` is set: `relocate_bootstrap_factory_with_egress(&mut plans[side], &snapshot, &siting, start)`. This moves the lab off public metal or egress conflicts. It needs the snapshot.
6. Transform B, only if `adaptive_energy` is set: `prepare_energy_plan(&effective, side, &snapshot, &map, &catalog)` returns `(plan, EnergyOpeningDecision)`. It replaces the first early and first later power slots with the `energy_mix` result and drops the other power slots into dependency aliases. The compact site planner supplies positions, the LLT site is replaced and `siting` is cleared. Afterwards `effective.validate()` and `validate_opening_catalog(&effective)` run.
7. Transform C, only if `adaptive_economy` is set: `rolling_bootstrap(plan)` on each side. It drops every `armmex` except the first and substitutes that step's predecessor aliases in its dependents. It also sets `builder_scheduling.incremental_extractors = None`, then re-validates.
8. Transform D, in `OpeningHost::new` (`runner.rs` about lines 541-640), only if `builder_work` is set. If the plan has a Produce step, up to 24 products are appended, cycling `armwar, armrock, armpw, armpw`. The template is the last Produce step, each appended step depends on the previous one, and the loop stops at the `investment_limit` or 64 steps. `initial_plan_len` is recorded before the append. This runs inside the host constructor, not in `run_opening`, so a preview of `effective.plans` alone misses it. This is why the frozen case's side-0 combat output was invisible in the config.

## Key finding: the transforms need only a pure tick-zero snapshot, not a World

The transforms read these snapshot fields:
- `snapshot.tick == 0`, `map_size` and `validate()`.
- `units`: the active commander (definition, position, health>0, role Builder, speed>0).
- `own_movement_classes[builder]`.
- `contacts` (empty at tick 0).
- `own_kinematics` heading, via `own_static_facing`, for owned static structures only. This is irrelevant for a lone commander.

`tests/opening_energy_plan.rs` already runs `prepare_energy_plan` on a hand-built `ActorSnapshot`. Its module doc says "never constructs a World".

A synthetic tick-zero snapshot per side can therefore be built from config, catalog and map alone. Use `ActorSnapshot::empty(side, Tick(0), map_size)`, then push one `OwnUnit`:
- `definition = starts[side].definition`
- `position = starts[side].position`
- `health = max_health = def.health`
- `active = true`
- `role = crate::role(def)` (observation.rs)
- `range = max weapon range`
- `speed = def.movement.max_speed`

Also set `own_movement_classes[id] = def.strategic.movement_class` and `own_kinematics` to the heading of East or West.

Possible fidelity gaps to check:
- Real `own_sight_ranges`, `profiles` and `known_movement_classes`. None of the four transforms reads them, per grep of `opening/{energy,economy,compact,factory_egress,placement}.rs`. Recheck `FactoryEgressPlanner::profiles` (factory_egress.rs 208, 552), which reads the catalog, not the snapshot.
- Unit ids. The real ids are generation-encoded; the plan output does not contain them.

Safeguard for execution: after the World exists, `run_opening` should compare a canonical projection of the real tick-zero snapshot (definition, position, health, active, role, class, unit count, no contacts, plus heading) against the synthetic one used by preparation, and refuse on mismatch. A tick-zero World test that compares the two is optional. I did not run one under the "no Worlds" rule.

## Suggested API shape (a proposal; root decides)

- Pure core `prepare(config, Arc<CompiledMap>, definitions, digests) -> PreparedOpening` with `effective` config, `host_plans[2]` (post-augmentation), `energy[2]`, `siting` and `receipt`. A file-loading wrapper does the I/O and hashes raw bytes.
- Factor the augmentation out of `OpeningHost::new` into a pure `augment_production(config, catalog, plans)`. Add `OpeningHost::new_with_plan(side, config, plan, initial_len, ...)`. Keep `new` as a thin wrapper so the unit tests in `adaptive_runner.rs` and `expansion_runner.rs` stay unchanged. `run_opening` then builds hosts from the prepared plans.
- Lineage without duplicating logic. Add `*_with_lineage` variants:
  - `rolling_bootstrap_with_lineage` returns the kept source indices plus, for each removed mex, `{source_index, alias_after}`. The alias is already computed as `aliases[i]` in the loop.
  - `prepare_energy_plan_impl` returns, for each output step, `Original(i)` or `PowerReplacement{original_slot, group}`.
  - Keep the current public functions as wrappers.
- Receipt: `schema_version`, sha256 of the original config's canonical JSON, catalog bytes, map bytes and wind-contract bytes, the effective plan hash, per-side jobs `{index, kind, definition, position, facing, deadline, producer, after, origin}`, removed steps with their aliases, wind block (map min/max, `contract_applied`, `build_allowed`, `expected_output`, `world_wind_output`, host values), energy decisions, augmentation count and `initial_plan_len`, and planned-LLT identities with transitive ancestors. The crate has no SHA dependency, so it needs a small in-crate SHA-256 with test vectors. The existing CLI fingerprint is FNV1a64, which is weaker.
- CLI: `ach-opening --preview SCENARIO [--out FILE]`. It must not touch `register_native_*`, must not create the output directory unless `--out` is given, and should refuse on input drift against an optional expected-receipt hash.

## Draft equivalence and invariant test cases (pure, no World)

1. Wind: `wind_min=wind_max=0` gives `build_allowed=false` and no `armwin` in the plan or catalog. A constant high wind (for example 20) gives winds in the early and later groups (at most 6), and `expected_output` is capped at 25. The test pattern is `tests/opening_energy_plan.rs::fixture(wind)`.
2. Extractor removal and alias: a three-mex plan under `adaptive_economy` keeps only the first mex. Every dependent of a removed mex depends on exactly that mex's alias set, deduped and sorted. For the frozen shape, the LLT (after power and the expansion) ends up depending on the constructor produce step plus the final power step. This is the ACH-1150 finding.
3. Production augmentation on/off: with `builder_work=false` the host plan equals the effective plan. With `builder_work=true` and a Produce step, the appended steps are the cycle `armwar, armrock, armpw, armpw`, the chain is linear, and the count is bounded by `investment_limit` and 64. With no Produce step, nothing is appended.
4. Unique planned LLT: exactly one `armllt` with the expected transitive ancestors, and its position equals the compact `defense_site`, not the original request.
5. Source drift: mutating a catalog byte, a map byte, the wind contract or any config field changes the receipt hash. An expected-hash mismatch refuses.
6. Graph soundness: every `after` index is less than the job index and in range (no cycle or missing producer), and `validate_opening_catalog` passes on the effective config.
7. Ordinary defaults: with `adaptive_energy`, `adaptive_economy` and `builder_work` all off, `effective.plans == original.plans` (serde JSON equality) and `host_plans == original.plans`.
8. Execution equivalence: `run_opening` and preview consume one preparation function. Test by calling `prepare` twice and requiring byte-identical receipts (determinism). Test that `OpeningHost::new` (wrapper) and `new_with_plan(prepared.host_plans[side])` yield identical `plans` and `initial_plan_len`.

Gotchas:
- Compact planning uses `HashMap` ordering in `load_catalog(...).units.into_values()`. Confirm catalog order stability before claiming byte-identical receipts across processes.
- `relocate_bootstrap_factory_with_egress` takes `&DefenseSiting` and shares its egress cache, so use one `siting` per preparation, as `run_opening` does today.
