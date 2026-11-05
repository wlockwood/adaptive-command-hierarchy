//! Actual actor inputs; synthetic accepted transport, no native World.
use ach_core::armed_refuge::*;
use ach_core::team::refuge_intake::RefugeIntake;
use ach_core::*;
use serde_json::Value;
#[test]
fn captured_contact_gets_both_legitimate_final_holds_before_a_new_final_move() {
    let v: Value =
        serde_json::from_str(include_str!("fixtures/refuge-pair-runtime-v10.json")).unwrap();
    let mut bot = HierarchyBot::new(serde_json::from_value(v["config"].clone()).unwrap()).unwrap();
    bot.enable_refuge_settlement_destinations(
        serde_json::from_value(v["hysteresis"].clone()).unwrap(),
        true,
    )
    .unwrap();
    let table = ArmedDefinitionTable::from_export_json(
        v["table_export"].as_str().unwrap(),
        v["refuge"]["catalog_sha256"].as_str().unwrap(),
    )
    .unwrap();
    let template: ActorSnapshot = serde_json::from_value(v["template"].clone()).unwrap();
    let mut feedback = AdapterFeedback::default();
    let mut pair_seen = false;
    let mut holds = std::collections::BTreeMap::new();
    let mut moved = false;
    for f in v["frames"].as_array().unwrap() {
        let mut s = template.clone();
        s.tick = Tick(f["tick"].as_u64().unwrap());
        for u in &mut s.units {
            let a = f["own"]
                .as_array()
                .unwrap()
                .iter()
                .find(|a| a["id"] == u.id.0)
                .unwrap();
            u.position = serde_json::from_value(a["position"].clone()).unwrap();
            u.health = a["health"].as_f64().unwrap() as f32;
            u.active = a["active"].as_bool().unwrap();
        }
        s.contacts = serde_json::from_value(f["actor_contacts"].clone()).unwrap();
        s.own_kinematics = serde_json::from_value(f["actor_kinematics"].clone()).unwrap();
        s.own_ground_motion = serde_json::from_value(f["actor_ground_motion"].clone()).unwrap();
        s.own_ground_updates = serde_json::from_value(f["actor_ground_updates"].clone()).unwrap();
        s.own_static_occupancy =
            serde_json::from_value(f["actor_static_occupancy"].clone()).unwrap();
        s.own_route_grid = serde_json::from_value(f["actor_route_grid"].clone()).unwrap();
        s.validate().unwrap();
        let readiness = f["readiness"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| ReadinessFact {
                unit: UnitId(a["unit"].as_u64().unwrap()),
                definition: s
                    .own(UnitId(a["unit"].as_u64().unwrap()))
                    .unwrap()
                    .definition
                    .clone(),
                weapon: a["weapon"].as_u64().unwrap() as usize,
                observed_at: Tick(a["observed_at"].as_u64().unwrap()),
                expires: Tick(a["expires"].as_u64().unwrap()),
                ready: a["ready"].as_bool().unwrap(),
            })
            .collect::<Vec<_>>();
        let cohort = s
            .units
            .iter()
            .filter(|u| u.role == UnitRole::Combat)
            .map(|u| u.id)
            .collect::<Vec<_>>();
        let intake =
            RefugeIntake::from_owned_support_settled(&s, &table, &cohort, &readiness, 96., 30, 256)
                .unwrap();
        let step = bot.step_with_refuge(&s, &feedback, &intake).unwrap();
        let pair = bot
            .refuge_pair_reports()
            .into_iter()
            .find(|a| a["mover"] == 4294967300u64);
        if let Some(pair) = pair {
            if !pair_seen {
                eprintln!("PUBLIC_PAIR_CLAIM tick{} {}", s.tick.0, pair);
                pair_seen = true;
            }
            assert_eq!(pair["peer_owner"], 12);
            let order = step.decision.mission.as_ref().unwrap();
            assert_eq!(order.recipient, ControllerId(10));
            assert!(matches!(
                order.success,
                SuccessCondition::SettleFormation { .. }
            ));
            assert!(
                step.decision
                    .closures
                    .iter()
                    .all(|c| c.mission != order.key() || c.status != MissionStatus::Completed)
            );
            for p in step
                .commands
                .iter()
                .filter(|p| [UnitId(4294967300), UnitId(4294967312)].contains(&p.command.unit()))
            {
                assert_eq!(
                    p.owner,
                    if p.command.unit() == UnitId(4294967300) {
                        ControllerId(11)
                    } else {
                        ControllerId(12)
                    }
                );
                match p.command {
                    CoreCommand::CancelOrders { unit } => {
                        holds.entry(unit).or_insert((s.tick, p.id));
                    }
                    CoreCommand::CombatIntent {
                        unit,
                        destination: Some(_),
                        ..
                    } => {
                        assert_eq!(unit, UnitId(4294967300));
                        assert_eq!(holds.len(), 2, "BOTH fresh final holds precede mover");
                        assert!(holds.values().all(|(t, _)| *t < s.tick));
                        assert_eq!(pair["hold"]["ack"], true);
                        assert!(bot.refuge_escape_reports().iter().any(|r| r.unit == unit
                            && r.initial_cancel.ack
                            && r.pulses == 1
                            && r.move_issued == Some(s.tick)));
                        moved = true;
                        eprintln!(
                            "PUBLIC_PAIR_FINAL_MOVE tick{} {}",
                            s.tick.0,
                            serde_json::to_string(p).unwrap()
                        );
                    }
                    _ => {}
                }
            }
        }
        feedback = AdapterFeedback {
            commands: step
                .commands
                .iter()
                .map(|p| CommandResult {
                    proposal: p.id,
                    accepted: true,
                    reason: None,
                })
                .collect(),
            ..Default::default()
        };
        if moved {
            break;
        } // Later V9 poses follow old Cancel, not this NEW pulse.
    }
    assert!(
        pair_seen && moved,
        "actual accepted hierarchy/scheduler must final-issue the fresh holds and first Move"
    );
}
