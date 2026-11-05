# Terrain tactics and metal-extractor outposts

The next training environments must make terrain and economic objectives matter at the larger force sizes already introduced. The first implementation adds real elevation/passability/resource maps, legal static-map knowledge for the controller, route/position candidate services and visible terrain in replays. The following construction curriculum teaches whether, where and how much to build at a metal outpost. These are separate capabilities: defending a prebuilt extractor does not demonstrate building an outpost.

User direction, October 23: take useful high points, surround choke exits, avoid traversing dangerous chokes when alternatives exist, protect metal extractors, and prepare a substantial outpost-building training batch. Existing native defects and frozen failures remain on record. No existing learned model is promoted or silently changed.

## Current mechanics and ownership

MiniBAR already compiles heightfields, named movement masks and metal nodes, uses terrain in sensing/combat/movement, supports builder placement/construction, and integrates extractor income. ACH loads the map, but its actor snapshot currently lacks the public terrain representation and its replay has no terrain layer. ACH Quartermaster currently manages factory production; it does not yet issue native builder Build orders. Source verification must qualify specific height/fire/range effects before assigning a high-ground reward. Height is not an invented universal damage multiplier.

Static map elevation, passability and public resource locations may be shared by both actors. Dynamic enemy occupancy and hidden buildings must remain observation-legal. Unit movement classes come from actual own catalog definitions; do not infer them from names or merge masks. Deterministic geometry proposes legal routes/positions; a learned selector should eventually compare their tradeoffs. Existing 64-input models retain their exact shape and behavior in this first infrastructure step.

## Implementation tasks

1. **ACH-1049, fixtures:** create a new `examples/bar-terrain-battles` bundle, never mutate old flat inputs. Four families with mirrored variants: high-ground Raid 20v20, choke-exit Defend 20v20, bypass Withdraw 10v40 with armed refuge, and real metal-extractor outpost Defend 20v20. Use canonical row-major maps with ramps, blocked cliff cells, narrow passage plus usable alternate corridor, and real metal nodes. Existing unit records remain byte-equivalent; append source-exported extractor/constructor/solar records with provenance. Test all used movement classes, body clearance, connectivity, initial legal targets, exact army/support counts and assembly capacity. Freeze acceptance and hashes before outcomes.
2. **ACH-1050, replay:** add optional immutable public battlefield data to native reconstruction and inspector payloads; render elevation, named movement-class passability and metal nodes. Preserve old captures, fog boundaries, referee-only features, direction and damage/launch cues. Test asymmetric orientation, absent/invalid grids and actor/referee separation. Browser-play new captures.
3. **ACH-1051, tactical service:** engine-independent validated height/movement/resource types and pure queries. Propose body-clear routes without diagonal corner cutting, high-ground positions and choke/exits facts. Report unreachable/unknown cases and detour costs; do not force every force uphill or through a choke. Root registers the module, attaches shared immutable public terrain and actual own movement classes to actor snapshots, and verifies adapter legality/default parity. Candidate services do not by themselves constitute trained behavior.
4. **ACH-1052, outpost curriculum and construction bridge:** Claude owns a concrete source-backed capability/contract review and independently runnable staged-batch specification. Establish missing Build/placement/ledger/acknowledgment/cancellation/ownership and outcome contracts before native construction training. See the task file for exact batches and acceptance.
5. Root runs focused tests and a finite native qualification using the existing `runs/ach-809/target` cache. Compact evidence comes first; full capture storage is bounded. Preserve historical/scaled controls and E3. Real terrain regressions are retained, not fixed by weakening a goal or relabeling a quiet win. Long training starts only after the actor can choose an applicable action and the simulator can measure its consequences.

## Outpost training sequence

Use a shared budget and real BAR definitions. Vary site yield, travel, terrain, resource availability, raider composition and attack direction/timing. Avoid teaching one universal turret recipe.

| Batch | Decision / environment | Measurements and failure gates |
| --- | --- | --- |
| Site and approach | Compare nearby low-yield, distant rich, exposed and defensible sites; safe road versus threatened choke; legal scout information | Builder arrival/survival, route time/risk, actual harvest potential, inaccessible/occupied sites rejected |
| Establish income | Constructor builds extractor at a legal metal site; optionally prerequisite energy under constrained budget | Native placement/acks, completion and first income tick, generated metal, energy stalls, builder opportunity cost; no pre-spawned-mex credit |
| Build order and footprint | Compare mex-first, defense-first, radar-first and delayed/no-build under matched pressure; candidate facings and spacing | Total committed/spent metal and energy, income integral, supported firing lanes, escape access, friendly blockage and AoE exposure |
| Defend and reinforce | Raider/recon/artillery and flanking attacks at 10–40-unit scales, different approach lanes and timings | Extractor productive uptime, denied income, builder/support losses, defender losses, actual fire participation and response time |
| Adapt or abandon | Threat grows, flank becomes known, budget/energy stalls, site becomes untenable | Resource value preserved versus continuing investment, withdrawal to actual armed support, sunk cost kept charged; no free repair/cancel refunds |
| Transfer | New maps, yields, force mixtures, resource levels and attack timings reserved independently | Hold out whole terrain/site families; preserve flat and large-force controls; separate training from development/qualification |

Report generated metal and replacement losses separately from energy. A scalar training reward needs an explicit documented tradeoff, while the scorecard retains every component. Income at full storage still counts as generated and overflow is reported separately; resource storage is not the same as income. Do not reward repeated build/cancel loops, overdefending low-value sites, invisible attacker knowledge, or losing the constructor after reaching a waypoint. Time efficiency matters alongside profitable survival, not as a reason to rush into an indefensible site.

## Completion boundary

This step delivers terrain-enabled diagnostic infrastructure and environments plus an actionable construction-training plan. It does not claim full BAR map/ballistic parity, autonomous outpost building, trained terrain preference, or a qualified day-scale construction campaign. Future policy inputs and construction actions must be versioned and compared against frozen controls before that claim.
