//! Pure cost observation of the actual executor and its retained cloned state.
use super::*;
#[test]
fn bounded_preparation_and_clone_costs_for_small_and_larger_named_groups() {
    for count in [3u64, 16, 32, 64] {
        let (mut config, mut s) = scene();
        config.initial_squad_size = 32;
        s.units.clear();
        s.own_movement_classes.clear();
        for index in 0..count {
            let id = UnitId(index + 1);
            s.units.push(OwnUnit {
                id,
                definition: "fighter".into(),
                position: Point2::new(
                    80. + (index % 8) as f32 * 96.,
                    80. + (index / 8) as f32 * 96.,
                ),
                health: 100.,
                max_health: 100.,
                active: true,
                role: UnitRole::Combat,
                range: 80.,
                speed: 60.,
            });
            s.own_movement_classes.insert(id, "BOT".into());
        }
        let mut bot = HierarchyBot::new(config).unwrap();
        let first = bot.step(&s, &Default::default()).unwrap();
        let order = first
            .decision
            .mission
            .expect("actual source cost fixture needs original parent order");
        s.tick = Tick(1);
        let request = CoherentTerrainExecution {
            station_target_role: None,
            choice: Requested::Shortest,
        };
        bot.config.coherent_terrain_execution = Some(request.clone());
        let commands = s
            .units
            .iter()
            .enumerate()
            .map(|(index, u)| {
                let token = bot.roster.token(u.id).unwrap();
                CommandProposal {
                    id: ProposalId(10000 + index as u64),
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: Some(order.key()),
                    valid_until: order.expires,
                    command: CoreCommand::CombatIntent {
                        unit: u.id,
                        destination: Some(Point2::new(u.position.x + 64., u.position.z)),
                        target: None,
                        pursuit: false,
                    },
                }
            })
            .collect();
        let started = std::time::Instant::now();
        let prepared = bot
            .prepare_coherent_terrain(
                &request,
                &order,
                &s,
                commands,
                &s.units.iter().map(|u| u.id).collect(),
                &BTreeSet::new(),
                BTreeMap::new(),
            )
            .unwrap();
        let prepare_us = started.elapsed().as_micros();
        let started = std::time::Instant::now();
        for _ in 0..8 {
            std::hint::black_box(prepared.positioner.clone());
            std::hint::black_box(prepared.navigator.clone());
        }
        let clone_us = started.elapsed().as_micros() / 8;
        assert!(prepared.record.paired_searches <= 32);
        assert!(!prepared.record.formation_capacity_known);
        assert_eq!(prepared.record.members.len(), count as usize);
        let points = prepared.navigator.retained_geometry_points();
        assert!(
            points <= 3 * 64 * 4096,
            "coherent cached geometry exceeds explicit group/path bound"
        );
        println!(
            "coherent_cost group={count} prepare_us={prepare_us} selected_pair_clone_us={clone_us} shared_searches={} retained_route_points={points} actor_binding_bytes={} config_binding_bytes={} selected={:?}; pure synthetic source, no World, no simultaneous-capacity proof",
            prepared.record.paired_searches,
            prepared.binding.actor_frame.len(),
            prepared.binding.configuration.len(),
            prepared.record.selected
        );
    }
}
