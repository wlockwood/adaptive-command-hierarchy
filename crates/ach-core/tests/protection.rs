use ach_core::*;

fn view(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024.0, 512.0));
    for (id, role, position) in [
        (1, UnitRole::Combat, Point2::new(200.0, 200.0)),
        (90, UnitRole::Factory, Point2::new(150.0, 200.0)),
    ] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fixture".into(),
            position,
            health: 100.0,
            max_health: 100.0,
            active: true,
            role,
            range: if role == UnitRole::Combat { 100.0 } else { 0.0 },
            speed: if role == UnitRole::Combat { 50.0 } else { 0.0 },
        });
    }
    s.contacts.push(Contact {
        id: UnitId(7),
        position: Point2::new(220.0, 200.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 10.0,
    });
    s
}

fn order() -> MissionOrder {
    let mut value = serde_json::to_value(MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Defend,
        Tick(0),
        Tick(30),
        Region {
            center: Point2::new(200.0, 200.0),
            radius: 150.0,
        },
    ))
    .unwrap();
    value["target"] = serde_json::json!(90);
    value["deadline"] = serde_json::json!(20);
    value["success"] = serde_json::json!({"kind":"protect_until","target":90,"tick":20});
    serde_json::from_value(value).unwrap()
}

#[test]
fn intrusion_and_asset_damage_do_not_spoil_protection_or_complete_it_early() {
    let mut p = brains::platoon::PlatoonController::default();
    let mut s = view(0);
    let o = order();
    for tick in [0, 7, 19, 20] {
        s.tick = Tick(tick);
        s.units[1].health = 30.0;
        let r = p.report(&o, &s, &[UnitId(1)]);
        assert_eq!(
            r.status,
            if tick == 20 {
                MissionStatus::Completed
            } else {
                MissionStatus::Active
            }
        );
        assert_eq!(r.progress >= 1.0, tick == 20);
    }
}

#[test]
fn target_loss_fails_immediately_and_a_replacement_does_not_count() {
    let mut s = view(7);
    s.units[1].id = UnitId(91);
    let r = brains::platoon::PlatoonController::default().report(&order(), &s, &[UnitId(1)]);
    assert_eq!(r.status, MissionStatus::Failed);
    assert_eq!(
        serde_json::to_value(r.terminal_reason).unwrap(),
        "target_lost"
    );
}

#[test]
fn defenders_lost_is_not_the_same_as_the_protected_asset_lost() {
    let mut s = view(20);
    s.units.remove(0);
    let r = brains::platoon::PlatoonController::default().report(&order(), &s, &[]);
    assert_eq!(r.status, MissionStatus::Completed);
}

#[test]
fn protection_accepts_only_the_designated_friendly_asset() {
    let mut book = MissionBook::default();
    book.set_legal_targets(&view(0));
    assert_eq!(book.apply(order(), Tick(0)).result, AckResult::Accepted);
    let mut bad = order();
    bad.revision = 2;
    bad.target = Some(UnitId(7));
    let mut value = serde_json::to_value(bad).unwrap();
    value["success"]["target"] = serde_json::json!(7);
    assert_eq!(
        book.apply(serde_json::from_value(value).unwrap(), Tick(0))
            .result,
        AckResult::Rejected(CoreError::InvalidTarget)
    );
}

#[test]
fn endangered_defenders_do_not_silently_turn_protection_into_a_successful_withdrawal() {
    let config: BotConfig = serde_json::from_value(serde_json::json!({
        "mission":"defend", "target":90, "deadline":20, "expires":30,
        "region":{"center":{"x":200,"z":200},"radius":150},
        "rally":{"x":100,"z":200}
    }))
    .unwrap();
    let mut ops = brains::operations::OperationsController;
    let o = ops.order(&config, &view(0), None, None).unwrap();
    assert_eq!(
        serde_json::to_value(&o.success).unwrap()["kind"],
        "protect_until"
    );
    let mut r = MissionReport::status(o.key(), MissionStatus::AtRisk);
    r.recommended = Some(MissionKind::Withdraw);
    assert!(ops.order(&config, &view(7), Some(&o), Some(&r)).is_none());
}

#[test]
fn explicit_abandonment_closes_protection_as_failed() {
    let mut book = MissionBook::default();
    book.set_legal_targets(&view(0));
    assert_eq!(book.apply(order(), Tick(0)).result, AckResult::Accepted);
    let mut withdraw = order();
    withdraw.revision = 2;
    withdraw.kind = MissionKind::Withdraw;
    withdraw.target = None;
    withdraw.success = SuccessCondition::Reach {
        region: Region {
            center: withdraw.rally,
            radius: 20.0,
        },
    };
    assert_eq!(book.apply(withdraw, Tick(1)).result, AckResult::Accepted);
    assert_eq!(book.closures()[0].status, MissionStatus::Failed);
    assert_eq!(
        serde_json::to_value(book.closures()[0].reason).unwrap(),
        "protection_abandoned"
    );
}

#[test]
fn attacker_advances_on_the_objective_even_without_contacts() {
    let mut s = view(0);
    s.contacts.clear();
    let assignment = SquadAssignment {
        units: vec![UnitId(1)],
        key: order().key(),
        squad: SquadId(1),
        revision: 1,
        kind: MissionKind::Raid,
        anchor: Point2::new(400.0, 200.0),
        region: Region {
            center: Point2::new(400.0, 200.0),
            radius: 350.0,
        },
        rally: Point2::new(100.0, 200.0),
        target: None,
        deadline: Tick(20),
        expires: Tick(30),
        may_retreat: false,
        preset_revision: 1,
    };
    let out = brains::squad::SquadController::default().update(&assignment, &s);
    assert_eq!(out.report.requested, FormationMode::Charge);
    assert!(out.formation.intents[0].destination.x > s.units[0].position.x + 100.0);
}

#[test]
fn defend_cannot_substitute_area_control_or_an_earlier_survival_tick() {
    let mut o = order();
    o.success = SuccessCondition::OccupyUntil {
        region: o.region,
        tick: o.deadline,
    };
    assert!(o.validate(Tick(0)).is_err());
    o.success = SuccessCondition::ProtectUntil {
        target: UnitId(90),
        tick: Tick(19),
    };
    assert!(o.validate(Tick(0)).is_err());
}

#[test]
fn replacing_the_protected_asset_fails_the_original_protection_mission() {
    for change_target in [false, true] {
        let mut s = view(0);
        let mut replacement = s.units[1].clone();
        replacement.id = UnitId(91);
        s.units.push(replacement);
        let mut book = MissionBook::default();
        book.set_legal_targets(&s);
        assert_eq!(book.apply(order(), Tick(0)).result, AckResult::Accepted);
        let mut revised = order();
        revised.revision = 2;
        if change_target {
            revised.target = Some(UnitId(91));
            revised.success = SuccessCondition::ProtectUntil {
                target: UnitId(91),
                tick: revised.deadline,
            };
        }
        assert_eq!(book.apply(revised, Tick(1)).result, AckResult::Accepted);
        assert_eq!(
            book.closures()[0].status,
            if change_target {
                MissionStatus::Failed
            } else {
                MissionStatus::Canceled
            }
        );
        assert_eq!(
            book.closures()[0].reason,
            if change_target {
                TerminalReason::ProtectionAbandoned
            } else {
                TerminalReason::Superseded
            }
        );
    }
}
