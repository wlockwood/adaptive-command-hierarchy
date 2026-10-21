use ach_core::{brains::operations::OperationsController, *};

fn config(radius: f32) -> BotConfig {
    let mut value = serde_json::to_value(BotConfig::default()).unwrap();
    value["arrival_radius"] = serde_json::json!(radius);
    serde_json::from_value(value).expect("explicit requested arrival radius is supported")
}

#[test]
fn default_radius_preserves_configuration_and_custom_radius_round_trips() {
    let default = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(default.get("arrival_radius").is_none());
    let s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024.0, 512.0));
    let mut c = BotConfig {
        mission: MissionKind::Withdraw,
        ..Default::default()
    };
    let old = OperationsController.order(&c, &s, None, None).unwrap();
    assert_eq!(
        old.success,
        SuccessCondition::Reach {
            region: Region {
                center: c.rally,
                radius: 24.0
            }
        }
    );
    c = config(64.0);
    c.mission = MissionKind::Withdraw;
    assert_eq!(serde_json::to_value(&c).unwrap()["arrival_radius"], 64.0);
    let requested = OperationsController.order(&c, &s, None, None).unwrap();
    assert_eq!(
        requested.success,
        SuccessCondition::Reach {
            region: Region {
                center: c.rally,
                radius: 64.0
            }
        }
    );
}

#[test]
fn hold_to_withdraw_revision_preserves_explicit_arrival_request() {
    let c = config(64.0);
    let s = ActorSnapshot::empty(0, Tick(30), Point2::new(1024.0, 512.0));
    let mut operations = OperationsController;
    let initial = operations.order(&c, &s, None, None).unwrap();
    let report = MissionReport::status(initial.key(), MissionStatus::AtRisk);
    let next = operations
        .order(&c, &s, Some(&initial), Some(&report))
        .unwrap();
    assert_eq!(next.kind, MissionKind::Withdraw);
    assert_eq!(next.revision, initial.revision + 1);
    assert_eq!(
        next.success,
        SuccessCondition::Reach {
            region: Region {
                center: c.rally,
                radius: 64.0
            }
        }
    );
}

#[test]
fn actor_completes_only_the_explicitly_requested_arrival_area() {
    for (radius, completed) in [(24.0, false), (64.0, true)] {
        let mut c = config(radius);
        c.mission = MissionKind::Withdraw;
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024.0, 512.0));
        s.units.push(OwnUnit {
            id: UnitId(1),
            definition: "fixture".into(),
            position: Point2::new(c.rally.x + 40.0, c.rally.z),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 180.0,
            speed: 60.0,
        });
        let mut bot = HierarchyBot::new(c).unwrap();
        let step = bot.step(&s, &AdapterFeedback::default()).unwrap();
        assert_eq!(
            step.decision
                .reports
                .iter()
                .any(|r| r.status == MissionStatus::Completed),
            completed
        );
    }
}

#[test]
fn nonpositive_requested_areas_are_rejected() {
    for radius in [0.0, -1.0] {
        assert!(HierarchyBot::new(config(radius)).is_err());
    }
}

#[test]
fn invalid_or_out_of_authority_arrival_areas_are_rejected_before_running() {
    for radius in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut c = config(64.0);
        c.arrival_radius = radius;
        assert!(HierarchyBot::new(c).is_err());
    }
    for mission in [MissionKind::Withdraw, MissionKind::Hold] {
        let mut c = config(128.0);
        c.mission = mission;
        c.region = Region {
            center: c.rally,
            radius: 100.0,
        };
        assert!(
            HierarchyBot::new(c).is_err(),
            "the requested Reach area cannot exceed travel authority"
        );
    }
}
