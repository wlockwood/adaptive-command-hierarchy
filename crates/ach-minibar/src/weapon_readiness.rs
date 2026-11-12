//! Current OWN ordinary-ground-weapon readiness for the armed-refuge selector (ACH-1218).
//!
//! The selector (`ach_core::armed_refuge`) accepts only fresh typed `ReadinessFact`s from an adapter and refuses to
//! infer readiness from DPS, role or health. This module is that adapter. It reads the engine's recorded own-side
//! weapon state (`World::own_weapon_facts`, which returns nothing for an entity the caller side does not own) and
//! applies the engine's own firing gates, each justified from `minibar/src/engine.rs`:
//! * the unit is alive and not stunned (`engine.rs` skips dead or stunned units in the weapon update);
//! * the entity is active, enabled, powered and not assigned a builder task (`world.rs` clears orders of an entity
//!   that cannot act);
//! * the mount has finished reloading (`time + 1e-6 >= reload_until`) and is not mid-burst (`shots_left == 0`);
//! * the owning side's stored resources cover the per-shot `energy_cost` and `metal_cost` (the firing path refuses
//!   otherwise).
//!
//! A fact is emitted only when EVERY gate is known; a gate whose fact is unavailable emits nothing, so the selector
//! reports `ReadinessUnknown` rather than a guess. `ready: false` is an explicit known-not-ready answer.
//!
//! What a fact is and is not: it is true at `observed_at` only. It guarantees neither future readiness, nor a
//! visible target, bearing, line of fire, nor that the resource pool still covers the cost one step later. Manual-fire,
//! stockpile, shield and interceptor mounts are never ordinary ground weapons and never produce a fact. No enemy
//! state is read and no combat priority, rally or order is changed.
use ach_core::armed_refuge::{ArmedDefinitionTable, ReadinessFact};
use ach_core::{ActorSnapshot, Tick, UnitId, UnitRole};
use minibar::{EntityId, World};

/// Longest validity an adapter may assert for a fact. The selector additionally requires the fact to outlive the
/// request's evidence window, so a longer window needs a fresh fact, not a longer assertion.
pub const MAX_VALIDITY_TICKS: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// The table's pinned catalog is not the catalog this world was built from.
    CatalogMismatch,
    /// The snapshot is not the world's current tick.
    StaleSnapshot,
    /// The snapshot's side is not the caller side.
    WrongSide,
    /// The engine returned no own-side facts: combat disabled, entity absent, or not owned by the caller side.
    EngineFactsUnavailable,
    /// The engine's definition name is not the snapshot's definition for this id.
    DefinitionMismatch,
    /// A table mount does not exist at that index, differs in range, or is not an ordinary ground weapon.
    MountMismatch,
    /// The table has no eligible weapon for this definition (unarmed, unknown or absent).
    NotArmedInTable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotReady {
    NotAlive,
    Stunned,
    NotActive,
    Disabled,
    Unpowered,
    Building,
    Reloading,
    MidBurst,
    NoEnergy,
    NoMetal,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadinessReport {
    pub facts: Vec<ReadinessFact>,
    /// Why a whole report or one mount produced no fact. Unit-level reasons carry the unit; a world-level reason
    /// (catalog, side, tick) carries `None`.
    pub skipped: Vec<(Option<UnitId>, Option<usize>, SkipReason)>,
    /// Known-not-ready mounts, with the first gate that failed.
    pub not_ready: Vec<(UnitId, usize, NotReady)>,
}

pub struct ReadinessInputs<'a> {
    pub snapshot: &'a ActorSnapshot,
    pub table: &'a ArmedDefinitionTable,
    /// SHA-256 of the catalog bytes the caller actually built the world from. Checked against the table's pin.
    pub consumed_catalog_sha256: &'a str,
    /// How long the assertion is offered as valid, 1..=`MAX_VALIDITY_TICKS`.
    pub validity_ticks: u64,
}

/// Readiness of every static own structure the table arms, at the snapshot's tick. Own-side facts only.
pub fn own_weapon_readiness(
    world: &World,
    side: u8,
    inputs: &ReadinessInputs<'_>,
) -> ReadinessReport {
    let mut report = ReadinessReport::default();
    let snapshot = inputs.snapshot;
    if inputs.table.catalog_sha256 != inputs.consumed_catalog_sha256 {
        report
            .skipped
            .push((None, None, SkipReason::CatalogMismatch));
        return report;
    }
    if snapshot.side != side {
        report.skipped.push((None, None, SkipReason::WrongSide));
        return report;
    }
    if snapshot.tick.0 != world.tick {
        report.skipped.push((None, None, SkipReason::StaleSnapshot));
        return report;
    }
    if inputs.validity_ticks == 0 || inputs.validity_ticks > MAX_VALIDITY_TICKS {
        return report;
    }
    let Some(expires) = snapshot.tick.0.checked_add(inputs.validity_ticks).map(Tick) else {
        return report;
    };
    for unit in &snapshot.units {
        if unit.role != UnitRole::Structure || unit.health <= 0.0 {
            continue;
        }
        let Some(weapons) = inputs.table.definitions.get(&unit.definition) else {
            report
                .skipped
                .push((Some(unit.id), None, SkipReason::NotArmedInTable));
            continue;
        };
        if weapons.is_empty() {
            report
                .skipped
                .push((Some(unit.id), None, SkipReason::NotArmedInTable));
            continue;
        }
        let Some(facts) = world.own_weapon_facts(side, EntityId::from_raw(unit.id.0)) else {
            report
                .skipped
                .push((Some(unit.id), None, SkipReason::EngineFactsUnavailable));
            continue;
        };
        if facts.definition != unit.definition {
            report
                .skipped
                .push((Some(unit.id), None, SkipReason::DefinitionMismatch));
            continue;
        }
        for weapon in weapons {
            let Some(mount) = facts.mounts.get(weapon.index) else {
                report
                    .skipped
                    .push((Some(unit.id), Some(weapon.index), SkipReason::MountMismatch));
                continue;
            };
            let ordinary =
                !mount.manual_fire && !mount.stockpile && !mount.shield && !mount.interceptor;
            if !ordinary || (mount.range - weapon.range).abs() > 1e-3 {
                report
                    .skipped
                    .push((Some(unit.id), Some(weapon.index), SkipReason::MountMismatch));
                continue;
            }
            let gate = not_ready(&facts, mount, snapshot.resources);
            if let Some(reason) = gate {
                report.not_ready.push((unit.id, weapon.index, reason));
            }
            report.facts.push(ReadinessFact {
                unit: unit.id,
                definition: unit.definition.clone(),
                weapon: weapon.index,
                observed_at: snapshot.tick,
                expires,
                ready: gate.is_none(),
            });
        }
    }
    report
}

/// The engine's firing gates for one mount, first failure wins. `None` means every gate known to this module holds.
/// Pure over recorded engine facts, so each gate is tested directly.
pub fn not_ready(
    facts: &minibar::OwnWeaponFacts,
    mount: &minibar::MountFacts,
    resources: ach_core::ResourceAmount,
) -> Option<NotReady> {
    if !facts.alive {
        Some(NotReady::NotAlive)
    } else if facts.stunned {
        Some(NotReady::Stunned)
    } else if !facts.active {
        Some(NotReady::NotActive)
    } else if !facts.enabled {
        Some(NotReady::Disabled)
    } else if !facts.powered {
        Some(NotReady::Unpowered)
    } else if facts.building {
        Some(NotReady::Building)
    } else if mount.reload_remaining > 0.0 {
        Some(NotReady::Reloading)
    } else if mount.shots_left > 0 {
        Some(NotReady::MidBurst)
    } else if f64::from(mount.energy_cost.max(0.0)) > resources.energy + 1e-9 {
        Some(NotReady::NoEnergy)
    } else if f64::from(mount.metal_cost.max(0.0)) > resources.metal + 1e-9 {
        Some(NotReady::NoMetal)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::armed_refuge::DefinitionWeapon;
    use minibar::{EntityLifecycle, Vec2, WeaponDef};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    const SHA: &str = "abababababababababababababababababababababababababababababababab";

    fn turret_def(energy_cost: f32) -> minibar::UnitDef {
        let mut d = crate::fixtures::synthetic_unit("turret", 300.0);
        d.strategic.is_mobile = false;
        d.strategic.is_building = true;
        d.strategic.movement_class = None;
        d.strategic.footprint = [2, 2];
        d.movement.max_speed = 0.0;
        d.weapons = vec![
            WeaponDef {
                name: "ordinary".into(),
                range: 300.0,
                damage: 40.0,
                reload: 1.0,
                hitscan: true,
                turret: true,
                energy_cost,
                ..Default::default()
            },
            WeaponDef {
                name: "manual".into(),
                range: 400.0,
                damage: 40.0,
                reload: 1.0,
                hitscan: true,
                turret: true,
                manual_fire: true,
                ..Default::default()
            },
            WeaponDef {
                name: "stockpiled".into(),
                range: 500.0,
                damage: 40.0,
                reload: 1.0,
                hitscan: true,
                turret: true,
                stockpile: true,
                stockpile_time: 1.0,
                stockpile_limit: 1,
                ..Default::default()
            },
        ];
        d
    }

    fn world(energy_cost: f32, combat: bool) -> World {
        let catalog = Arc::new(
            minibar::WorldCatalog::new(vec![
                crate::fixtures::synthetic_unit("fixture-ranger", 100.0),
                turret_def(energy_cost),
            ])
            .unwrap(),
        );
        let config = minibar::WorldConfig {
            observation_policy: minibar::ObservationPolicy::Filtered {
                line_of_sight_range: 700.0,
                radar_range: 0.0,
                radar_position_resolution: 0.0,
                remember_last_seen: true,
            },
            ..Default::default()
        };
        let mut w = World::new(crate::fixtures::flat_map(1024.0, 512.0), catalog, config).unwrap();
        if combat {
            w.enable_combat(7, "BOT", 16.0).unwrap();
        }
        w
    }

    /// Spawn and take one native step: the combat runtime registers a new entity at the next step, and until then
    /// the engine has no weapon state for it (which the accessor reports as unknown).
    fn spawn(world: &mut World, side: u8, name: &str, x: f32) -> EntityId {
        let definition = world.catalog.id(name).unwrap();
        let id = world
            .spawn_active(
                side,
                definition,
                Vec2::new(x, 200.0),
                minibar::placement::BuildFacing::East,
            )
            .unwrap();
        world.step();
        id
    }

    fn table(weapons: Vec<DefinitionWeapon>) -> ArmedDefinitionTable {
        ArmedDefinitionTable {
            catalog_sha256: SHA.into(),
            definitions: BTreeMap::from([("turret".to_string(), weapons)]),
        }
    }
    fn ordinary() -> Vec<DefinitionWeapon> {
        vec![DefinitionWeapon {
            index: 0,
            range: 300.0,
        }]
    }

    fn run(world: &World, table: &ArmedDefinitionTable) -> (ActorSnapshot, ReadinessReport) {
        let snapshot = crate::observation::actor_snapshot(world, 0).unwrap();
        let report = own_weapon_readiness(
            world,
            0,
            &ReadinessInputs {
                snapshot: &snapshot,
                table,
                consumed_catalog_sha256: SHA,
                validity_ticks: 5,
            },
        );
        (snapshot, report)
    }

    fn facts() -> minibar::OwnWeaponFacts {
        minibar::OwnWeaponFacts {
            tick: 10,
            owner: 0,
            definition: "turret".into(),
            active: true,
            enabled: true,
            powered: true,
            building: false,
            alive: true,
            stunned: false,
            combat_time: 1.0,
            mounts: vec![],
        }
    }
    fn mount() -> minibar::MountFacts {
        minibar::MountFacts {
            index: 0,
            name: "ordinary".into(),
            range: 300.0,
            manual_fire: false,
            stockpile: false,
            shield: false,
            interceptor: false,
            energy_cost: 5.0,
            metal_cost: 2.0,
            reload_remaining: 0.0,
            shots_left: 0,
            stockpiled_rounds: 0,
        }
    }

    #[test]
    fn every_firing_gate_is_checked_in_order_and_a_fully_ready_mount_has_none() {
        let rich = ach_core::ResourceAmount::new(100.0, 100.0);
        assert_eq!(not_ready(&facts(), &mount(), rich), None);
        type GateEdit = Box<dyn Fn(&mut minibar::OwnWeaponFacts, &mut minibar::MountFacts)>;
        let cases: Vec<(NotReady, GateEdit)> = vec![
            (NotReady::NotAlive, Box::new(|f, _| f.alive = false)),
            (NotReady::Stunned, Box::new(|f, _| f.stunned = true)),
            (NotReady::NotActive, Box::new(|f, _| f.active = false)),
            (NotReady::Disabled, Box::new(|f, _| f.enabled = false)),
            (NotReady::Unpowered, Box::new(|f, _| f.powered = false)),
            (NotReady::Building, Box::new(|f, _| f.building = true)),
            (
                NotReady::Reloading,
                Box::new(|_, m| m.reload_remaining = 0.25),
            ),
            (NotReady::MidBurst, Box::new(|_, m| m.shots_left = 2)),
        ];
        for (expected, edit) in cases {
            let (mut f, mut m) = (facts(), mount());
            edit(&mut f, &mut m);
            assert_eq!(not_ready(&f, &m, rich), Some(expected), "{expected:?}");
        }
        // Resources: exactly enough passes; one short of either pool fails with its own reason.
        let exact = ach_core::ResourceAmount::new(2.0, 5.0);
        assert_eq!(not_ready(&facts(), &mount(), exact), None);
        assert_eq!(
            not_ready(&facts(), &mount(), ach_core::ResourceAmount::new(2.0, 4.9)),
            Some(NotReady::NoEnergy)
        );
        assert_eq!(
            not_ready(&facts(), &mount(), ach_core::ResourceAmount::new(1.9, 5.0)),
            Some(NotReady::NoMetal)
        );
        // The first failing gate wins (a dead unit is not also reported as reloading).
        let (mut f, mut m) = (facts(), mount());
        f.alive = false;
        m.reload_remaining = 1.0;
        assert_eq!(not_ready(&f, &m, rich), Some(NotReady::NotAlive));
    }

    #[test]
    fn a_ready_own_ordinary_mount_yields_one_fact_valid_only_at_its_tick() {
        let mut w = world(0.0, true);
        let id = spawn(&mut w, 0, "turret", 200.0);
        let (snapshot, report) = run(&w, &table(ordinary()));
        assert_eq!(report.facts.len(), 1, "{report:?}");
        let fact = &report.facts[0];
        assert_eq!(fact.unit, UnitId(id.to_raw()));
        assert_eq!(fact.definition, "turret");
        assert_eq!(fact.weapon, 0);
        assert!(fact.ready);
        assert_eq!(fact.observed_at, snapshot.tick);
        assert_eq!(fact.expires, Tick(snapshot.tick.0 + 5));
        assert!(report.not_ready.is_empty() && report.skipped.is_empty());
    }

    #[test]
    fn an_entity_the_caller_does_not_own_or_that_is_gone_or_has_no_combat_state_certifies_nothing()
    {
        let mut w = world(0.0, true);
        let own = spawn(&mut w, 0, "turret", 200.0);
        let enemy = spawn(&mut w, 1, "turret", 800.0);
        // The engine accessor itself refuses to describe the other side's entity.
        assert!(w.own_weapon_facts(0, enemy).is_none());
        assert!(w.own_weapon_facts(1, enemy).is_some());
        assert!(w.own_weapon_facts(0, own).is_some());
        // A snapshot that CLAIMS the enemy entity as own (wrong owner): skipped, never a fact.
        let (mut snapshot, _) = run(&w, &table(ordinary()));
        let mut claimed = snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(own.to_raw()))
            .unwrap()
            .clone();
        claimed.id = UnitId(enemy.to_raw());
        snapshot.units.push(claimed);
        let report = own_weapon_readiness(
            &w,
            0,
            &ReadinessInputs {
                snapshot: &snapshot,
                table: &table(ordinary()),
                consumed_catalog_sha256: SHA,
                validity_ticks: 5,
            },
        );
        assert_eq!(report.facts.len(), 1);
        assert!(report.facts.iter().all(|f| f.unit == UnitId(own.to_raw())));
        assert!(report.skipped.contains(&(
            Some(UnitId(enemy.to_raw())),
            None,
            SkipReason::EngineFactsUnavailable
        )));
        // A destroyed entity the snapshot still lists is unavailable, not ready and not "dead".
        assert!(w.destroy_entity(own));
        let report = own_weapon_readiness(
            &w,
            0,
            &ReadinessInputs {
                snapshot: &snapshot,
                table: &table(ordinary()),
                consumed_catalog_sha256: SHA,
                validity_ticks: 5,
            },
        );
        assert!(report.facts.is_empty());
        // No combat runtime at all: unknown.
        let mut bare = world(0.0, false);
        spawn(&mut bare, 0, "turret", 200.0);
        let (_, report) = run(&bare, &table(ordinary()));
        assert!(report.facts.is_empty());
        assert_eq!(report.skipped[0].2, SkipReason::EngineFactsUnavailable);
    }

    #[test]
    fn inactive_disabled_and_unpowered_entities_are_known_not_ready() {
        for (edit, expected) in [
            (0, NotReady::NotActive),
            (1, NotReady::Disabled),
            (2, NotReady::Unpowered),
        ] {
            let mut w = world(0.0, true);
            let id = spawn(&mut w, 0, "turret", 200.0);
            let entity = w.entities.get_mut(id).unwrap();
            match edit {
                0 => entity.lifecycle = EntityLifecycle::UnderConstruction,
                1 => entity.enabled = false,
                _ => entity.powered = false,
            }
            let (_, report) = run(&w, &table(ordinary()));
            assert_eq!(report.facts.len(), 1, "{expected:?}: {report:?}");
            assert!(!report.facts[0].ready, "{expected:?}");
            assert_eq!(report.not_ready[0].2, expected);
        }
    }

    #[test]
    fn a_cooling_mount_is_not_ready_and_becomes_ready_again_after_its_reload() {
        let mut w = world(0.0, true);
        let id = spawn(&mut w, 0, "turret", 200.0);
        let target = spawn(&mut w, 1, "fixture-ranger", 300.0);
        let mut cooled = false;
        for _ in 0..90 {
            w.step();
            if w.own_weapon_facts(0, id).unwrap().mounts[0].reload_remaining > 0.0 {
                cooled = true;
                break;
            }
        }
        assert!(cooled, "the turret never fired at a target 100 units away");
        let (_, report) = run(&w, &table(ordinary()));
        assert_eq!(report.facts.len(), 1, "{report:?}");
        assert!(!report.facts[0].ready);
        assert_eq!(report.not_ready[0].2, NotReady::Reloading);
        // Remove the target; the reload completes and the same mount reads ready.
        assert!(w.destroy_entity(target));
        for _ in 0..90 {
            w.step();
        }
        let (_, report) = run(&w, &table(ordinary()));
        assert!(report.facts[0].ready, "{report:?}");
        assert!(report.not_ready.is_empty());
    }

    #[test]
    fn missing_energy_makes_a_known_not_ready_fact_and_enough_makes_it_ready() {
        let mut w = world(1.0e9, true);
        spawn(&mut w, 0, "turret", 200.0);
        let (mut snapshot, report) = run(&w, &table(ordinary()));
        assert!(!report.facts[0].ready);
        assert_eq!(report.not_ready[0].2, NotReady::NoEnergy);
        snapshot.resources = ach_core::ResourceAmount::new(0.0, 2.0e9);
        let report = own_weapon_readiness(
            &w,
            0,
            &ReadinessInputs {
                snapshot: &snapshot,
                table: &table(ordinary()),
                consumed_catalog_sha256: SHA,
                validity_ticks: 5,
            },
        );
        assert!(report.facts[0].ready, "{report:?}");
    }

    #[test]
    fn manual_stockpile_unknown_and_range_mismatched_mounts_never_produce_a_fact() {
        let mut w = world(0.0, true);
        spawn(&mut w, 0, "turret", 200.0);
        let weapons = vec![
            DefinitionWeapon {
                index: 0,
                range: 300.0,
            },
            DefinitionWeapon {
                index: 1,
                range: 400.0,
            }, // manual-fire mount
            DefinitionWeapon {
                index: 2,
                range: 500.0,
            }, // stockpile mount
            DefinitionWeapon {
                index: 7,
                range: 300.0,
            }, // no such mount
        ];
        let (_, report) = run(&w, &table(weapons));
        assert_eq!(report.facts.len(), 1);
        assert_eq!(report.facts[0].weapon, 0);
        for index in [1, 2, 7] {
            assert!(
                report
                    .skipped
                    .iter()
                    .any(|s| s.1 == Some(index) && s.2 == SkipReason::MountMismatch),
                "mount {index}: {:?}",
                report.skipped
            );
        }
        // A table range that is not the engine's range for that index is a mismatch, not a guess.
        let (_, wrong_range) = run(
            &w,
            &table(vec![DefinitionWeapon {
                index: 0,
                range: 301.0,
            }]),
        );
        assert!(wrong_range.facts.is_empty());
        assert_eq!(wrong_range.skipped[0].2, SkipReason::MountMismatch);
    }

    #[test]
    fn stale_snapshots_other_sides_catalog_and_definition_mismatches_and_bad_validity_certify_nothing()
     {
        let mut w = world(0.0, true);
        spawn(&mut w, 0, "turret", 200.0);
        let (snapshot, _) = run(&w, &table(ordinary()));
        let inputs = |snapshot: &ActorSnapshot,
                      table: &ArmedDefinitionTable,
                      sha: &'static str,
                      validity| {
            own_weapon_readiness(
                &w,
                0,
                &ReadinessInputs {
                    snapshot,
                    table,
                    consumed_catalog_sha256: sha,
                    validity_ticks: validity,
                },
            )
        };
        assert_eq!(inputs(&snapshot, &table(ordinary()), SHA, 5).facts.len(), 1);
        // Catalog pin: the table is for another catalog.
        let other = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
        let report = inputs(&snapshot, &table(ordinary()), other, 5);
        assert!(report.facts.is_empty());
        assert_eq!(report.skipped[0].2, SkipReason::CatalogMismatch);
        // Definition: the snapshot calls this id something the engine does not.
        let mut renamed = snapshot.clone();
        renamed
            .units
            .iter_mut()
            .for_each(|u| u.definition = "other-turret".into());
        let renamed_table = ArmedDefinitionTable {
            catalog_sha256: SHA.into(),
            definitions: BTreeMap::from([("other-turret".to_string(), ordinary())]),
        };
        let report = inputs(&renamed, &renamed_table, SHA, 5);
        assert!(report.facts.is_empty());
        assert_eq!(report.skipped[0].2, SkipReason::DefinitionMismatch);
        // Unarmed or absent in the table.
        let unarmed = table(vec![]);
        assert_eq!(
            inputs(&snapshot, &unarmed, SHA, 5).skipped[0].2,
            SkipReason::NotArmedInTable
        );
        // Validity bounds.
        assert!(
            inputs(&snapshot, &table(ordinary()), SHA, 0)
                .facts
                .is_empty()
        );
        assert!(
            inputs(&snapshot, &table(ordinary()), SHA, MAX_VALIDITY_TICKS + 1)
                .facts
                .is_empty()
        );
        assert_eq!(
            inputs(&snapshot, &table(ordinary()), SHA, MAX_VALIDITY_TICKS)
                .facts
                .len(),
            1
        );
        // A snapshot for the other side.
        let report = own_weapon_readiness(
            &w,
            1,
            &ReadinessInputs {
                snapshot: &snapshot,
                table: &table(ordinary()),
                consumed_catalog_sha256: SHA,
                validity_ticks: 5,
            },
        );
        assert_eq!(report.skipped[0].2, SkipReason::WrongSide);
        // Stale: the world has stepped since the snapshot was taken.
        w.step();
        let stale = own_weapon_readiness(
            &w,
            0,
            &ReadinessInputs {
                snapshot: &snapshot,
                table: &table(ordinary()),
                consumed_catalog_sha256: SHA,
                validity_ticks: 5,
            },
        );
        assert!(stale.facts.is_empty());
        assert_eq!(stale.skipped[0].2, SkipReason::StaleSnapshot);
    }

    #[test]
    fn only_static_own_structures_are_described_and_mobile_units_never_are() {
        let mut w = world(0.0, true);
        spawn(&mut w, 0, "turret", 200.0);
        spawn(&mut w, 0, "fixture-ranger", 250.0);
        spawn(&mut w, 1, "turret", 800.0);
        let (snapshot, report) = run(&w, &table(ordinary()));
        let own_structures: Vec<_> = snapshot
            .units
            .iter()
            .filter(|u| u.role == UnitRole::Structure)
            .map(|u| u.id)
            .collect();
        assert_eq!(report.facts.len(), own_structures.len());
        assert!(
            report
                .facts
                .iter()
                .all(|f| own_structures.contains(&f.unit))
        );
    }

    #[test]
    fn real_facts_feed_the_existing_selector_and_a_cooling_mount_is_not_support() {
        use ach_core::armed_refuge::{
            NoUsefulSupport, RefugeRequest, RefugeRoute, RefugeSite, RefugeStation, assess_refuges,
        };
        use ach_core::{MissionId, MissionKey, Point2, Region};
        let request = |tick: Tick, support: UnitId| RefugeRequest {
            mission: MissionKey {
                id: MissionId(1),
                revision: 1,
            },
            roster_revision: 0,
            observed_at: tick,
            evidence_expires: Tick(tick.0 + 3),
            withdrawing: vec![UnitId(77)],
            sites: vec![RefugeSite {
                support,
                arrival: Region {
                    center: Point2::new(300.0, 200.0),
                    radius: 20.0,
                },
                entry: Point2::new(290.0, 200.0),
                stations: vec![RefugeStation {
                    unit: UnitId(77),
                    position: Point2::new(300.0, 200.0),
                    radius: 5.0,
                }],
                route: RefugeRoute::KnownClear,
            }],
            spacing: 0.0,
        };
        let mut w = world(0.0, true);
        let id = spawn(&mut w, 0, "turret", 200.0);
        let support = UnitId(id.to_raw());
        let t = table(ordinary());
        let (snapshot, report) = run(&w, &t);
        let ready = assess_refuges(
            &snapshot,
            &t,
            &request(snapshot.tick, support),
            &report.facts,
        )
        .unwrap();
        assert_eq!(ready.recommended, Some(0), "{ready:?}");
        // Without any readiness fact the selector refuses on its own; with a known-not-ready fact it does too.
        let none = assess_refuges(&snapshot, &t, &request(snapshot.tick, support), &[]).unwrap();
        assert_eq!(
            none.no_useful_support,
            Some(NoUsefulSupport::ReadinessUnknown)
        );
        spawn(&mut w, 1, "fixture-ranger", 300.0);
        for _ in 0..90 {
            w.step();
            if w.own_weapon_facts(0, id).unwrap().mounts[0].reload_remaining > 0.0 {
                break;
            }
        }
        let (snapshot, report) = run(&w, &t);
        assert!(!report.facts[0].ready);
        let cooling = assess_refuges(
            &snapshot,
            &t,
            &request(snapshot.tick, support),
            &report.facts,
        )
        .unwrap();
        assert!(cooling.recommended.is_none());
        assert_eq!(
            cooling.no_useful_support,
            Some(NoUsefulSupport::ReadinessUnknown)
        );
    }

    #[test]
    fn a_mobile_unit_is_never_described_even_if_the_table_lists_its_definition() {
        let mut w = world(0.0, true);
        spawn(&mut w, 0, "fixture-ranger", 250.0);
        let table = ArmedDefinitionTable {
            catalog_sha256: SHA.into(),
            definitions: BTreeMap::from([(
                "fixture-ranger".to_string(),
                vec![DefinitionWeapon {
                    index: 0,
                    range: 100.0,
                }],
            )]),
        };
        let (snapshot, report) = run(&w, &table);
        assert!(
            snapshot
                .units
                .iter()
                .any(|u| u.definition == "fixture-ranger")
        );
        assert!(
            report.facts.is_empty() && report.skipped.is_empty(),
            "{report:?}"
        );
    }
}
