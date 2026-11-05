//! Source capability and certified own-loss facts for opt-in ground supply.
use super::*;
use ach_core::capability_supply::{Capability, ProductRequirements};

pub(super) struct SupplyReadiness {
    pub(super) ground_definitions: BTreeSet<String>,
    pub(super) losses: ach_core::own_lifecycle::OwnLossLedger,
}

impl OpeningOperations {
    pub(crate) fn configure_supply_readiness(&mut self, products: &[ProductRequirements]) {
        self.supply_readiness = Some(SupplyReadiness {
            ground_definitions: products
                .iter()
                .filter(|p| {
                    p.capabilities
                        .as_ref()
                        .is_some_and(|caps| caps.contains(&Capability::GroundCombat))
                })
                .map(|p| p.definition.clone())
                .collect(),
            losses: Default::default(),
        });
    }

    pub(crate) fn observe_supply_lifecycle(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) {
        if let Some(facts) = &mut self.supply_readiness {
            facts.losses.ingest(s, &feedback.own_lifecycle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn operations(enabled: bool) -> OpeningOperations {
        let mut ops = OpeningOperations::new(
            OpeningOperationsConfig {
                authority: Region {
                    center: Point2::new(500., 500.),
                    radius: 710.,
                },
                enemy_survey: Region {
                    center: Point2::new(800., 800.),
                    radius: 100.,
                },
                deadline: Tick(900),
                scout_definitions: vec![],
                defend_value: 70.,
                raid_value: 400.,
                seed: 1,
            },
            Arc::new(BTreeMap::new()),
        )
        .unwrap();
        if enabled {
            ops.configure_supply_readiness(&[]);
        }
        ops
    }
    #[test]
    fn missing_roster_member_is_known_zero_only_after_explicit_own_destruction() {
        let mut ops = operations(true);
        let s = ActorSnapshot::empty(0, Tick(100), Point2::new(1000., 1000.));
        let team = TeamRuntime::new_opening(TeamConfig {
            schema_version: 1,
            platoons: vec![],
            reserve: vec![],
            reserve_region: Region {
                center: Point2::new(500., 500.),
                radius: 400.,
            },
            allocation: AllocationPolicy::Fixed,
            operations_interval: 30,
            budget: ResourceAmount::default(),
        })
        .unwrap();
        assert_eq!(ops.ready_source_value(&team, &s, UnitId(42)), None);
        let reclaimed = AdapterFeedback {
            own_lifecycle: vec![OwnLifecycleEvent {
                unit: UnitId(42),
                side: 0,
                tick: s.tick,
                kind: OwnLifecycleKind::Reclaimed,
            }],
            ..Default::default()
        };
        ops.observe_supply_lifecycle(&s, &reclaimed);
        assert_eq!(ops.ready_source_value(&team, &s, UnitId(42)), None);
        let destroyed = AdapterFeedback {
            own_lifecycle: vec![OwnLifecycleEvent {
                unit: UnitId(43),
                side: 0,
                tick: s.tick,
                kind: OwnLifecycleKind::Destroyed,
            }],
            ..Default::default()
        };
        ops.observe_supply_lifecycle(&s, &destroyed);
        assert_eq!(ops.ready_source_value(&team, &s, UnitId(43)), Some(0.));
        assert_eq!(
            ops.ready_source_value(&team, &s, UnitId(43 + (1u64 << 32))),
            None
        );
        let mut off = operations(false);
        off.observe_supply_lifecycle(&s, &destroyed);
        assert_eq!(off.ready_source_value(&team, &s, UnitId(43)), None);
    }

    #[test]
    fn source_ground_capabilities_filter_scouts_and_other_armed_roles_only_when_enabled() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/bar-opening/wind-inputs/catalog.json");
        let catalog = minibar::WorldCatalog::new(
            minibar::catalog::load_catalog(&path)
                .unwrap()
                .units
                .into_values()
                .collect(),
        )
        .unwrap();
        let mut ops = operations(true);
        ops.configure_supply_readiness(&crate::opening::source_capability_products(&catalog));
        let off = operations(false);
        let mut s = ActorSnapshot::empty(0, Tick(100), Point2::new(1000., 1000.));
        for (id, name) in [(1, "armpw"), (2, "armflea")] {
            let profile = crate::observation::profile(catalog.get_by_name(name).unwrap().1);
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: name.into(),
                position: Point2::new(500., 500.),
                health: profile.health,
                max_health: profile.health,
                active: true,
                role: profile.role,
                range: profile.range,
                speed: profile.speed,
            });
            s.profiles.insert(name.into(), profile);
        }
        let mut team = TeamRuntime::new_opening(TeamConfig {
            schema_version: 1,
            platoons: vec![],
            reserve: vec![],
            reserve_region: Region {
                center: Point2::new(500., 500.),
                radius: 400.,
            },
            allocation: AllocationPolicy::Fixed,
            operations_interval: 30,
            budget: ResourceAmount::default(),
        })
        .unwrap();
        team.step(&s, &AdapterFeedback::default()).unwrap();
        assert!(ops.ready_source_value(&team, &s, UnitId(1)).unwrap() > 0.);
        assert_eq!(ops.ready_source_value(&team, &s, UnitId(2)), Some(0.));
        assert!(
            off.ready_source_value(&team, &s, UnitId(2)).unwrap() > 0.,
            "legacy unconfigured scout behavior is unchanged"
        );
    }
}
