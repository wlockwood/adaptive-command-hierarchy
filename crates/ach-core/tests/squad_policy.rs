use ach_core::brains::squad::SquadController;
use ach_core::squad_policy::{ACTION_NAMES, SquadPolicyContext, identity_model};
use ach_core::*;

fn assignment() -> SquadAssignment {
    let anchor = Point2::new(300.0, 200.0);
    SquadAssignment {
        units: vec![UnitId(1)],
        key: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        squad: SquadId(1),
        revision: 1,
        kind: MissionKind::Raid,
        anchor,
        region: Region {
            center: anchor,
            radius: 250.0,
        },
        rally: anchor,
        target: None,
        deadline: Tick(90),
        expires: Tick(100),
        may_retreat: false,
        preset_revision: 1,
    }
}

fn snapshot(tick: u64, visibility: Option<Visibility>) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(tick), Point2::new(640.0, 480.0));
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "unit".into(),
        position: Point2::new(220.0, 200.0),
        health: 40.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 80.0,
        speed: 50.0,
    });
    if let Some(visibility) = visibility {
        snapshot.contacts.push(Contact {
            id: UnitId(2),
            position: Point2::new(300.0, 200.0),
            identity: None,
            health_fraction: None,
            visibility,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    snapshot
}

#[test]
fn legal_context_matches_tactical_identity_and_ignores_ghosts() {
    let a = assignment();
    let none = SquadPolicyContext::observe(&a, &snapshot(0, None), None);
    let ghost = SquadPolicyContext::observe(&a, &snapshot(0, Some(Visibility::Ghost)), None);
    assert_eq!(none, ghost);
    assert_eq!(none.mask, [true, true, false, false, false]);
    let radar = SquadPolicyContext::observe(&a, &snapshot(0, Some(Visibility::Radar)), None);
    assert_eq!(radar.mask, [true; 5]);
    let identity = identity_model().unwrap();
    for context in [none, radar] {
        let action = identity.choose(&context.inputs, &context.mask).unwrap();
        assert_eq!(ACTION_NAMES[action], "charge");
    }
}

#[test]
fn role_aware_actor_preserves_identity_and_sees_only_the_assigned_role() {
    use ach_core::brains::platoon_plan::SquadRole;
    use ach_core::squad_policy::{decide_squad_action_for_role, identity_model_with_role};

    let a = assignment();
    let context = SquadPolicyContext::observe(&a, &snapshot(0, Some(Visibility::Radar)), None);
    let v1 = identity_model().unwrap();
    let mut v2 = identity_model_with_role().unwrap();
    assert_eq!(v2.feature_schema, "ach-squad-policy-v2");
    let choose = |model: &ach_core::policy::DensePolicy, role| {
        decide_squad_action_for_role(model, &context, role, None).unwrap()
    };
    let original = choose(&v1, None);
    for role in [None, Some(SquadRole::Spearhead), Some(SquadRole::FlankLeft)] {
        let new = choose(&v2, role);
        assert_eq!(new.action, original.action);
        assert_eq!(new.mask, original.mask);
        assert_eq!(new.log_probability, original.log_probability);
        assert_eq!(&new.inputs[..original.inputs.len()], &original.inputs);
    }
    assert_eq!(choose(&v1, Some(SquadRole::FlankLeft)), original);

    let flank = 1 + v2
        .input_names
        .iter()
        .position(|name| name == "role_flank_left")
        .unwrap();
    let width = v2.input_names.len() + 1;
    v2.parameters[2 * width + flank] = 2.0;
    assert_eq!(choose(&v2, Some(SquadRole::Spearhead)).mode(), FormationMode::Charge);
    assert_eq!(choose(&v2, Some(SquadRole::FlankLeft)).mode(), FormationMode::Orbit);
    assert_eq!(choose(&v2, None).mode(), FormationMode::Charge);

    let no_contact = SquadPolicyContext::observe(&a, &snapshot(0, None), None);
    let restricted =
        decide_squad_action_for_role(&v2, &no_contact, Some(SquadRole::FlankLeft), None).unwrap();
    assert_eq!(restricted.mode(), FormationMode::Charge);
}

#[test]
fn learned_dwell_is_idempotent_and_expiry_takes_priority_between_polls() {
    let mut a = assignment();
    let mut controller = SquadController::default();
    let mut actor = identity_model().unwrap();
    let width = actor.input_names.len() + 1;
    actor.parameters[2 * width] = 10.0;
    let v = |tick| snapshot(tick, Some(Visibility::LineOfSight));
    let (out, decision) = controller.update_learned(&a, &v(0), &actor, None).unwrap();
    assert_eq!(out.report.accepted, FormationMode::Orbit);
    assert_eq!(decision.unwrap().mask, [true; 5]);
    let initial = controller.executor.state.as_ref().unwrap().clone();
    let (out, decision) = controller.update_learned(&a, &v(15), &actor, None).unwrap();
    assert_eq!(out.report.accepted, FormationMode::Orbit);
    assert_eq!(decision.unwrap().mask, [false, false, true, false, false]);
    let retained = controller.executor.state.as_ref().unwrap();
    assert_eq!(initial.slots, retained.slots);
    assert_eq!(initial.clockwise, retained.clockwise);
    assert_eq!(initial.mode_started, retained.mode_started);
    assert_ne!(initial.phase, retained.phase);
    a.expires = Tick(16);
    let (out, _) = controller.update_learned(&a, &v(16), &actor, None).unwrap();
    assert_eq!(out.report.accepted, FormationMode::Hold);
}

#[test]
fn contact_loss_during_dwell_returns_raid_to_its_anchor_and_preserves_slots() {
    let a = assignment();
    let mut controller = SquadController::default();
    let mut actor = identity_model().unwrap();
    let width = actor.input_names.len() + 1;
    actor.parameters[2 * width] = 10.0;
    controller
        .update_learned(
            &a,
            &snapshot(0, Some(Visibility::LineOfSight)),
            &actor,
            None,
        )
        .unwrap();
    let slots = controller.executor.state.as_ref().unwrap().slots.clone();
    let (output, decision) = controller
        .update_learned(&a, &snapshot(3, Some(Visibility::Remembered)), &actor, None)
        .unwrap();
    assert!(decision.is_none());
    assert_eq!(output.report.accepted, FormationMode::Charge);
    assert_eq!(controller.executor.state.as_ref().unwrap().slots, slots);
    assert_eq!(output.formation.intents[0].destination, a.anchor);
    assert!(output.formation.intents[0].target.is_none());
}

#[test]
fn identity_actor_and_tactical_execute_identically_under_stable_authority() {
    let actor = identity_model().unwrap();
    for mission in [
        MissionKind::Hold,
        MissionKind::Defend,
        MissionKind::Raid,
        MissionKind::Delay,
        MissionKind::Withdraw,
    ] {
        for range in [20.0, 80.0, 200.0] {
            let mut a = assignment();
            a.kind = mission;
            let mut tactical = SquadController::default();
            tactical.selector = SelectorPolicy::Tactical;
            let mut learned = SquadController::default();
            for tick in (0..90).step_by(3) {
                let mut view = snapshot(tick, Some(Visibility::LineOfSight));
                view.contacts[0].identity = Some("hostile".into());
                view.profiles.insert(
                    "hostile".into(),
                    UnitProfile {
                        name: "hostile".into(),
                        health: 100.0,
                        cost: ResourceAmount::default(),
                        build_time: 1.0,
                        build_power: 0.0,
                        speed: 30.0,
                        range,
                        damage: 5.0,
                        role: UnitRole::Combat,
                        build_options: vec![],
                        combat: Default::default(),
                    },
                );
                let expected = tactical.update(&a, &view);
                let (actual, _) = learned.update_learned(&a, &view, &actor, None).unwrap();
                assert_eq!(actual.report, expected.report);
                assert_eq!(actual.formation, expected.formation);
            }
        }
    }
}
