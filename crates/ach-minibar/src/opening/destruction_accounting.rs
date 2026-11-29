//! Referee-only destruction provenance. No actor/reward inputs or native stepping.
use super::{OpeningCasualty, OpeningReferee};
use ach_core::{ResourceAmount, Tick, UnitId, UnitRole};
use minibar::construction::FactoryState;
use minibar::world::RealizedBuildWork;
use minibar::{EntityId, EntityRole, World, WorldEvent};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct FactoryStart {
    side: u8,
    definition: String,
    role: UnitRole,
    source_cost: ResourceAmount,
    builder_project: Option<u64>,
}

pub(super) fn starting_factories(world: &World) -> BTreeMap<EntityId, FactoryStart> {
    world
        .entities
        .iter()
        .filter(|(_, entity)| entity.owner < 2)
        .filter_map(|(id, entity)| {
            let FactoryState::Starting { item } = world.factory_state(id)? else {
                return None;
            };
            let (_, definition) = world.catalog.get_by_name(&item.definition)?;
            Some((
                id,
                FactoryStart {
                    side: entity.owner,
                    definition: definition.name.clone(),
                    role: crate::observation::role(definition),
                    source_cost: ResourceAmount::new(
                        definition.metal_cost as f64,
                        definition.energy_cost as f64,
                    ),
                    builder_project: world.builder_task(id).map(|task| task.project_id),
                },
            ))
        })
        .collect()
}

pub(super) fn recover_factory_frame_losses(
    starts: &BTreeMap<EntityId, FactoryStart>,
    events: &[WorldEvent],
    work_by_side: [&[RealizedBuildWork]; 2],
    casualties: &mut BTreeMap<UnitId, OpeningCasualty>,
) {
    for event in events {
        let WorldEvent::ProjectLost {
            project_id,
            side,
            entity,
            ..
        } = *event
        else {
            continue;
        };
        let Some(work) = work_by_side.get(usize::from(side)) else {
            continue;
        };
        let unit = UnitId(entity.to_raw());
        if casualties.contains_key(&unit)
            || !events.iter().any(|event| {
                matches!(event,
                WorldEvent::ProjectPlaced { project_id: placed, entity: frame }
                if *placed == project_id && *frame == entity)
            })
            || !events.iter().any(|event| {
                matches!(event,
                WorldEvent::EntityDestroyed { entity: lost } if *lost == entity)
            })
            || events.iter().any(|event| {
                matches!(event,
                WorldEvent::ProjectOrdered { project_id: ordered, .. } if *ordered == project_id)
            })
        {
            continue;
        }
        // Positive native work survives removal of the factory frame and project.
        // Match the full producer ID and this exact project within the step.
        let mut producers = work.iter().filter_map(|record| {
            let start = starts.get(&record.builder)?;
            (start.side == side
                && record.project_id == project_id
                // Also exclude a normal builder order from an earlier step.
                && start.builder_project != Some(project_id)
                && record.work.is_finite()
                && record.work > 0.0
                && record.applied_progress.is_finite()
                && record.applied_progress > 0.0)
                .then_some(start)
        });
        if let (Some(start), None) = (producers.next(), producers.next()) {
            casualties.insert(
                unit,
                OpeningCasualty {
                    tick: Tick(0),
                    unit,
                    side,
                    definition: start.definition.clone(),
                    role: start.role,
                    source_cost: start.source_cost,
                    was_active: false,
                    pre_step_platoon: None,
                },
            );
        }
    }
}

pub(super) fn proven_neutral_entities(
    entities: impl IntoIterator<Item = (UnitId, u8, EntityRole)>,
) -> BTreeSet<UnitId> {
    entities
        .into_iter()
        .filter_map(|(id, owner, kind)| {
            (owner == u8::MAX && kind == EntityRole::Feature).then_some(id)
        })
        .collect()
}

pub(super) fn record_destruction(
    referee: &mut OpeningReferee,
    casualties: &mut BTreeMap<UnitId, OpeningCasualty>,
    neutral: &BTreeSet<UnitId>,
    unit: UnitId,
    tick: Tick,
    activated_this_step: bool,
) {
    referee
        .destructions
        .push(super::super::OpeningDestruction { unit, tick });
    if let Some(mut casualty) = casualties.remove(&unit) {
        // Preserve owned metadata even if a conflicting neutral proof exists.
        referee.destroyed_units.push(unit);
        casualty.tick = tick;
        casualty.was_active |= activated_this_step;
        referee.casualties.push(casualty);
    } else if neutral.contains(&unit) {
        referee
            .neutral_destructions
            .push(super::super::OpeningDestruction { unit, tick });
    } else {
        // Losses without exact native provenance stay fail-closed.
        referee.destroyed_units.push(unit);
        referee
            .unattributed_casualties
            .push(super::super::OpeningDestruction { unit, tick });
    }
}

#[cfg(test)]
mod pure_tests {
    use super::*;
    use ach_core::PlatoonId;
    fn casualty(id: UnitId) -> OpeningCasualty {
        OpeningCasualty {
            tick: Tick(0),
            unit: id,
            side: 1,
            definition: "armmex".into(),
            role: UnitRole::Structure,
            source_cost: ResourceAmount::new(50., 500.),
            was_active: false,
            pre_step_platoon: Some(PlatoonId(7)),
        }
    }
    #[test]
    fn native_neutral_owner_and_feature_kind_are_both_required() {
        let ids = proven_neutral_entities([
            (UnitId(1), u8::MAX, EntityRole::Feature),
            (UnitId(2), 0, EntityRole::Feature),
            (UnitId(3), u8::MAX, EntityRole::Mobile),
            (UnitId(4), 2, EntityRole::Feature),
        ]);
        assert_eq!(ids, BTreeSet::from([UnitId(1)]));
    }
    #[test]
    fn known_wreck_preserves_full_destruction_without_priced_unit_loss() {
        let unit = UnitId(8_589_934_634);
        let neutral = BTreeSet::from([unit]);
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut BTreeMap::new(),
            &neutral,
            unit,
            Tick(7896),
            false,
        );
        assert_eq!(referee.destructions.len(), 1);
        assert_eq!(referee.destructions[0].unit, unit);
        assert_eq!(referee.neutral_destructions.len(), 1);
        assert!(
            referee.destroyed_units.is_empty()
                && referee.casualties.is_empty()
                && referee.unattributed_casualties.is_empty()
        );
    }
    #[test]
    fn owned_metadata_wins_and_preserves_source_cost_ownership_and_activation() {
        let unit = UnitId(4_294_967_338);
        let mut known = BTreeMap::from([(unit, casualty(unit))]);
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut known,
            &BTreeSet::from([unit]),
            unit,
            Tick(7816),
            true,
        );
        assert_eq!(referee.destroyed_units, vec![unit]);
        assert!(referee.neutral_destructions.is_empty());
        let loss = &referee.casualties[0];
        assert_eq!(loss.side, 1);
        assert_eq!(loss.tick, Tick(7816));
        assert!(loss.was_active);
        assert_eq!(loss.source_cost, ResourceAmount::new(50., 500.));
        assert_eq!(loss.pre_step_platoon, Some(PlatoonId(7)));
    }
    #[test]
    fn unknown_same_step_frame_and_reused_generation_remain_unattributed() {
        let old = UnitId(4_294_967_338);
        let newborn = UnitId(8_589_934_634);
        assert_eq!(
            minibar::EntityId::from_raw(old.0).slot(),
            minibar::EntityId::from_raw(newborn.0).slot()
        );
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut BTreeMap::new(),
            &BTreeSet::from([old]),
            newborn,
            Tick(10),
            false,
        );
        assert_eq!(referee.destroyed_units, vec![newborn]);
        assert_eq!(referee.unattributed_casualties[0].unit, newborn);
        assert!(referee.neutral_destructions.is_empty());
    }

    #[test]
    fn same_step_factory_loss_reuses_only_project_bound_native_work() {
        let producer = EntityId::from_raw(4_294_967_330);
        let entity = EntityId::from_raw(8_589_934_634);
        let start = FactoryStart {
            side: 1,
            definition: "armck".into(),
            role: UnitRole::Builder,
            source_cost: ResourceAmount::new(110., 1600.),
            builder_project: Some(16),
        };
        let mut starts = BTreeMap::from([(producer, start)]);
        let work = RealizedBuildWork {
            builder: producer,
            project_id: 17,
            work: 0.4,
            applied_progress: 0.01,
        };
        let placed = WorldEvent::ProjectPlaced {
            project_id: 17,
            entity,
        };
        let lost = WorldEvent::ProjectLost {
            project_id: 17,
            side: 1,
            spent_metal: 1.1,
            spent_energy: 16.,
            entity,
        };
        let destroyed = WorldEvent::EntityDestroyed { entity };
        let events = [placed.clone(), lost.clone(), destroyed.clone()];
        let mut identities = BTreeMap::new();
        recover_factory_frame_losses(&starts, &events, [&[], &[work]], &mut identities);
        let unit = UnitId(entity.to_raw());
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut identities,
            &BTreeSet::new(),
            unit,
            Tick(25),
            false,
        );
        let attributed = &referee.casualties[0];
        assert_eq!(
            (attributed.unit, attributed.tick, attributed.side),
            (unit, Tick(25), 1)
        );
        assert_eq!(attributed.definition, "armck");
        assert!(!attributed.was_active && referee.unattributed_casualties.is_empty());

        for bad in [
            vec![placed.clone(), lost.clone()],
            vec![
                placed.clone(),
                lost.clone(),
                destroyed.clone(),
                WorldEvent::ProjectOrdered {
                    project_id: 17,
                    builder: producer,
                },
            ],
            vec![
                WorldEvent::ProjectPlaced {
                    project_id: 16,
                    entity,
                },
                lost.clone(),
                destroyed.clone(),
            ],
        ] {
            recover_factory_frame_losses(&starts, &bad, [&[], &[work]], &mut identities);
            assert!(identities.is_empty());
        }
        for bad in [
            RealizedBuildWork {
                applied_progress: 0.,
                ..work
            },
            RealizedBuildWork {
                project_id: 18,
                ..work
            },
        ] {
            recover_factory_frame_losses(&starts, &events, [&[], &[bad]], &mut identities);
            assert!(identities.is_empty());
        }
        recover_factory_frame_losses(&starts, &events, [&[work], &[]], &mut identities);
        assert!(identities.is_empty());

        starts.get_mut(&producer).unwrap().builder_project = Some(17);
        recover_factory_frame_losses(&starts, &events, [&[], &[work]], &mut identities);
        assert!(identities.is_empty());
    }

    #[test]
    fn same_step_factory_loss_has_native_work_after_combat_destroys_frame() {
        use crate::fixtures::{flat_map, synthetic_factory, synthetic_unit};
        use minibar::placement::BuildFacing;
        use minibar::{Vec2, WorldCatalog, WorldConfig};
        use std::sync::Arc;

        let mut product = synthetic_unit("fixture-ranger", 0.0);
        // First-step health stays exactly representable across the combat bridge.
        product.health = 32.0;
        let mut enemy = synthetic_unit("fixture-enemy", 100.0);
        enemy.weapons[0].area_of_effect = 24.0;
        let catalog =
            Arc::new(WorldCatalog::new(vec![product, enemy, synthetic_factory()]).unwrap());
        let mut world =
            World::new(flat_map(1024.0, 512.0), catalog, WorldConfig::default()).unwrap();
        world.enable_combat(7, "BOT", 16.0).unwrap();
        let factory = world.catalog.id("fixture-factory").unwrap();
        let product = world.catalog.id("fixture-ranger").unwrap();
        let enemy = world.catalog.id("fixture-enemy").unwrap();
        let producer = world
            .spawn_active(0, factory, Vec2::new(200.0, 200.0), BuildFacing::South)
            .unwrap();
        world.queue_factory(producer, product).unwrap();
        world.step();
        world
            .spawn_active(1, enemy, Vec2::new(260.0, 200.0), BuildFacing::West)
            .unwrap();
        let starts = starting_factories(&world);
        assert!(starts.contains_key(&producer));

        world.step();
        let mut identities = BTreeMap::new();
        let work = world.realized_build_work(0);
        recover_factory_frame_losses(&starts, &world.events, [&work, &[]], &mut identities);
        assert_eq!(
            identities.len(),
            1,
            "native events {:?}, work {work:?}",
            world.events
        );
        let frame = identities.values().next().unwrap();
        assert_eq!(frame.definition, "fixture-ranger");
        assert_eq!(frame.side, 0);
        assert_eq!(frame.source_cost, ResourceAmount::new(40., 20.));
        assert!(
            world
                .entities
                .get(EntityId::from_raw(frame.unit.0))
                .is_none()
        );
    }

    #[test]
    fn neutral_snapshot_is_current_and_does_not_survive_owner_transition() {
        let unit = UnitId(9);
        assert!(proven_neutral_entities([(unit, u8::MAX, EntityRole::Feature)]).contains(&unit));
        let next = proven_neutral_entities([(unit, 0, EntityRole::Mobile)]);
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut BTreeMap::new(),
            &next,
            unit,
            Tick(2),
            false,
        );
        assert_eq!(referee.unattributed_casualties.len(), 1);
    }
    #[test]
    fn old_referee_json_without_neutral_field_remains_compatible() {
        let value = serde_json::json!({"damage_events":0,"damage_received":[0,0],"destroyed_units":[],"destructions":[],
            "casualties":[],"unattributed_casualties":[],"native_combat_enabled":true});
        let referee: OpeningReferee = serde_json::from_value(value).unwrap();
        assert!(referee.neutral_destructions.is_empty());
        let roundtrip: OpeningReferee =
            serde_json::from_value(serde_json::to_value(referee).unwrap()).unwrap();
        assert!(roundtrip.neutral_destructions.is_empty() && roundtrip.native_combat_enabled);
    }
}
