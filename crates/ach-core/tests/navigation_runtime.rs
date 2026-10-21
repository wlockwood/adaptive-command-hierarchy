use ach_core::platoon_policy::PolicyTeacher;
use ach_core::*;

const OWN: UnitId = UnitId(1);
const THREAT: UnitId = UnitId(8);
const TARGET: UnitId = UnitId(9);
const MAP: Point2 = Point2 {
    x: 1024.0,
    z: 512.0,
};
const RALLY: Point2 = Point2 { x: 400.0, z: 100.0 };
const CONTACT_GOAL: Point2 = Point2 { x: 450.0, z: 100.0 };
const THREAT_POSITION: Point2 = Point2 { x: 240.0, z: 100.0 };

fn config(policy: PlatoonPolicy) -> BotConfig {
    BotConfig {
        mission: MissionKind::Raid,
        target: Some(TARGET),
        region: Region {
            center: Point2::new(512.0, 256.0),
            radius: 600.0,
        },
        rally: RALLY,
        deadline: Tick(500),
        expires: Tick(600),
        platoon_policy: policy,
        cadences: Cadences {
            execution: 1,
            ..Default::default()
        },
        policy_teacher: PolicyTeacher::Direct,
        ..Default::default()
    }
}

fn snapshot(tick: u64) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(tick), MAP);
    snapshot.units.push(OwnUnit {
        id: OWN,
        definition: "ranger".into(),
        position: Point2::new(40.0, 100.0),
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 120.0,
        speed: 20.0,
    });
    snapshot.contacts = vec![
        Contact {
            id: THREAT,
            position: THREAT_POSITION,
            identity: Some("long-range-gun".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        },
        Contact {
            id: TARGET,
            position: CONTACT_GOAL,
            identity: Some("factory".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        },
    ];
    snapshot.profiles.insert(
        "long-range-gun".into(),
        UnitProfile {
            name: "long-range-gun".into(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 0.0,
            range: 120.0,
            damage: 10.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    snapshot
}

fn issued_destination(step: &BotStep) -> Point2 {
    let proposal = step
        .commands
        .iter()
        .find(|proposal| proposal.command.unit() == OWN)
        .expect("runtime should issue a movement proposal");
    let CoreCommand::CombatIntent {
        destination: Some(destination),
        ..
    } = proposal.command
    else {
        panic!("expected a movement proposal")
    };
    destination
}

fn navigation_records(step: &BotStep) -> Vec<(ProposalId, serde_json::Value)> {
    step.decision
        .events
        .iter()
        .filter(|event| event.event == "assault_navigation")
        .map(|event| {
            let detail: serde_json::Value =
                serde_json::from_str(&event.detail).expect("navigation JSON detail");
            let proposal = ProposalId(detail["proposal_id"].as_str().unwrap().parse().unwrap());
            (proposal, detail)
        })
        .collect()
}

#[test]
fn regroup_plan_keeps_the_rally_route_even_when_it_crosses_enemy_weapon_range() {
    let mut bot = HierarchyBot::new(config(PlatoonPolicy::Regroup)).unwrap();
    let step = bot.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
    let destination = issued_destination(&step);

    // The emitted path crosses the identified LOS threat's danger radius. It
    // remains the planner's rally command because its execution intent is Regroup.
    assert!(distance_to_segment(THREAT_POSITION, Point2::new(40.0, 100.0), destination) < 140.0);
    assert!(navigation_records(&step).is_empty());
}

#[test]
fn assault_report_json_matches_only_emitted_redirects_and_uses_string_ids() {
    let mut bot = HierarchyBot::new(config(PlatoonPolicy::Direct)).unwrap();
    let first = bot.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
    let records = navigation_records(&first);
    assert_eq!(records.len(), 1);
    let (proposal_id, report) = &records[0];
    let emitted: Vec<_> = first
        .commands
        .iter()
        .filter(|proposal| proposal.id == *proposal_id)
        .collect();
    assert_eq!(emitted.len(), 1);
    assert_eq!(report["proposal_id"], proposal_id.0.to_string());
    assert_eq!(report["unit"], OWN.0.to_string());
    assert_eq!(report["intent"], "assault");
    assert_eq!(report["threat"], THREAT.0.to_string());
    assert_eq!(report["threat_range"], 120.0);
    let mut unobstructed = snapshot(0);
    unobstructed.contacts.retain(|contact| contact.id != THREAT);
    let mut baseline = HierarchyBot::new(config(PlatoonPolicy::Direct)).unwrap();
    let baseline = baseline
        .step(&unobstructed, &AdapterFeedback::default())
        .unwrap();
    let original = issued_destination(&baseline);
    assert_eq!(report["original_destination"]["x"], original.x);
    assert_eq!(report["original_destination"]["z"], original.z);
    assert_eq!(report["reason"], "avoid_enemy_weapon_range");
    let actual = issued_destination(&first);
    assert_eq!(report["actual_destination"]["x"], actual.x);
    assert_eq!(report["actual_destination"]["z"], actual.z);
    assert!(THREAT_POSITION.distance(actual) >= 154.0);

    // The next identical command is suppressed as already in flight. Its
    // computed redirect must not appear as an emitted navigation event.
    let second = bot.step(&snapshot(1), &AdapterFeedback::default()).unwrap();
    assert!(second.commands.is_empty());
    assert!(second.decision.suppressed > 0);
    assert!(navigation_records(&second).is_empty());
}

fn distance_to_segment(point: Point2, start: Point2, end: Point2) -> f32 {
    let dx = end.x - start.x;
    let dz = end.z - start.z;
    let length_squared = dx * dx + dz * dz;
    let t =
        (((point.x - start.x) * dx + (point.z - start.z) * dz) / length_squared).clamp(0.0, 1.0);
    Point2::new(start.x + t * dx, start.z + t * dz).distance(point)
}
