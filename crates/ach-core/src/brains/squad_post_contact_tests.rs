use super::*;
use crate::squad_policy::{PostContactEvent, identity_model_with_post_contact_role};

fn armed_profile(range: f32) -> UnitProfile {
    UnitProfile {
        name: "enemy".into(),
        health: 100.,
        cost: ResourceAmount::default(),
        build_time: 1.,
        build_power: 0.,
        speed: 40.,
        range,
        damage: 10.,
        role: UnitRole::Combat,
        build_options: Vec::new(),
        combat: Default::default(),
    }
}

fn fixture() -> (SquadAssignment, ActorSnapshot, DensePolicy) {
    let mut view = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 1024.));
    view.profiles.insert("enemy".into(), armed_profile(120.));
    view.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(300., 300.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 120.,
        speed: 40.,
    });
    view.contacts.push(Contact {
        id: UnitId(2),
        identity: Some("enemy".into()),
        position: Point2::new(400., 300.),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let assignment = SquadAssignment {
        units: vec![UnitId(1)],
        key: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        squad: SquadId(1),
        revision: 1,
        kind: MissionKind::Raid,
        anchor: Point2::new(400., 300.),
        region: Region {
            center: Point2::new(350., 300.),
            radius: 300.,
        },
        rally: Point2::new(280., 300.),
        target: Some(UnitId(2)),
        deadline: Tick(220),
        expires: Tick(240),
        may_retreat: true,
        preset_revision: 1,
    };
    let mut hold = identity_model_with_post_contact_role().unwrap();
    let stride = hold.input_names.len() + 1;
    hold.parameters[stride] = 10.;
    (assignment, view, hold)
}

#[test]
fn post_contact_override_waits_for_existing_formation_and_expires_once() {
    let (a, mut s, actor) = fixture();
    let mut controller = SquadController::default();
    let mut spent = false;
    let mut step = |tick| {
        s.tick = Tick(tick);
        let (output, _, event) = controller
            .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
            .unwrap();
        (output.formation.accepted, event)
    };
    assert_eq!(step(0), (FormationMode::Charge, None));
    assert_eq!(step(15), (FormationMode::Charge, None));
    assert_eq!(
        step(30),
        (FormationMode::Hold, Some(PostContactEvent::Activated))
    );
    assert_eq!(step(59), (FormationMode::Hold, None));
    assert_eq!(
        step(60),
        (FormationMode::Charge, Some(PostContactEvent::Expired))
    );
    assert_eq!(step(90), (FormationMode::Charge, None));
}

#[test]
fn post_contact_hold_is_masked_and_revoked_between_polls_when_outreached() {
    let (a, mut s, actor) = fixture();
    for (unsafe_before_selection, revoke) in [(true, false), (false, true)] {
        let mut controller = SquadController::default();
        let mut spent = false;
        s.tick = Tick(0);
        s.units[0].range = 120.;
        controller
            .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
            .unwrap();
        if unsafe_before_selection {
            s.units[0].range = 60.;
        }
        s.tick = Tick(30);
        let (output, decision, event) = controller
            .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
            .unwrap();
        if revoke {
            assert_eq!(output.formation.accepted, FormationMode::Hold);
            assert_eq!(event, Some(PostContactEvent::Activated));
            let slots = controller.executor.state.as_ref().unwrap().slots.clone();
            s.tick = Tick(31);
            s.units[0].range = 60.;
            let (output, _, event) = controller
                .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
                .unwrap();
            assert_eq!(output.formation.accepted, FormationMode::Charge);
            assert_eq!(event, Some(PostContactEvent::UnsafeHold));
            assert_eq!(controller.executor.state.as_ref().unwrap().slots, slots);
        } else {
            assert!(!decision.unwrap().mask[1]);
            assert_eq!(output.formation.accepted, FormationMode::Charge);
            assert_eq!(event, None);
        }
    }
}

#[test]
fn post_contact_contact_loss_revision_change_and_withdrawal_do_not_reopen_control() {
    for reason in [
        PostContactEvent::LocalContactLost,
        PostContactEvent::AssignmentChanged,
        PostContactEvent::AuthorityLost,
    ] {
        let (mut a, mut s, actor) = fixture();
        let mut controller = SquadController::default();
        let mut spent = false;
        controller
            .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
            .unwrap();
        s.tick = Tick(30);
        let (_, _, active) = controller
            .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
            .unwrap();
        assert_eq!(active, Some(PostContactEvent::Activated));
        let saved = s.contacts[0].clone();
        let original = a.clone();
        match reason {
            PostContactEvent::LocalContactLost => s.contacts[0].visibility = Visibility::Remembered,
            PostContactEvent::AssignmentChanged => a.key.revision += 1,
            PostContactEvent::AuthorityLost => a.kind = MissionKind::Withdraw,
            other => unreachable!("{other:?}"),
        }
        s.tick = Tick(31);
        let (_, _, revoked) = controller
            .update_post_contact(&a, &s, &actor, Some(SquadRole::Spearhead), None, &mut spent)
            .unwrap();
        assert_eq!(revoked, Some(reason));
        assert!(controller.post_contact.is_none());
        s.tick = Tick(90);
        s.contacts[0] = saved;
        let (out, _, event) = controller
            .update_post_contact(
                &original,
                &s,
                &actor,
                Some(SquadRole::Spearhead),
                None,
                &mut spent,
            )
            .unwrap();
        assert_eq!(out.formation.accepted, FormationMode::Charge);
        assert_eq!(event, None);
        assert!(spent);
    }
}

#[test]
fn post_contact_hold_guard_requires_known_exposure_and_no_reachable_response() {
    let (mut a, mut s, _) = fixture();
    s.units[0].range = 50.;
    assert!(post_contact::ContactReach::observe(&a, &s).unsafe_hold());
    s.contacts[0].position_error = 21.;
    assert!(!post_contact::ContactReach::observe(&a, &s).unsafe_hold());
    s.contacts[0].position_error = 0.;
    let mut reinforcing = s.units[0].clone();
    reinforcing.id = UnitId(3);
    reinforcing.range = 120.;
    s.units.push(reinforcing);
    a.units.push(UnitId(3));
    assert!(!post_contact::ContactReach::observe(&a, &s).unsafe_hold());
    a.units.pop();
    s.contacts[0].identity = None;
    assert!(!post_contact::ContactReach::observe(&a, &s).unsafe_hold());
}

#[test]
fn post_contact_hold_guard_accounts_for_disclosed_elevation() {
    use crate::range_envelope::{PrimaryRangeEnvelope, RANGE_ENVELOPE_VERSION};
    use crate::terrain::{ElevationGrid, TerrainKnowledge};
    use std::sync::Arc;

    let (a, mut s, _) = fixture();
    s.map_size = Point2::new(600., 600.);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 7,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 100.,
            step_z: 600.,
            values: [0., 0., 0., 0., 80., 80., 80.].repeat(2),
        },
        passability: vec![],
        metal_nodes: vec![],
    }));
    let enemy = s.profiles.get_mut("enemy").unwrap();
    enemy.range = 95.;
    enemy.combat.ground_movement = true;
    enemy.combat.aim_height = Some(6.);
    let mut mount = PrimaryRangeEnvelope {
        version: RANGE_ENVELOPE_VERSION,
        ballistic: true,
        nominal_range: 95.,
        mount_height: 6.,
        height_mod: 0.8,
        cylinder_targeting: 0.,
        projectile_speed: 150.,
        projectile_gravity: 100.,
        height_boost_factor: -1.,
    };
    enemy.combat.range_envelope = Some(mount);
    let mut own = armed_profile(120.);
    own.name = "own".into();
    own.combat.ground_movement = true;
    own.combat.aim_height = Some(6.);
    mount.nominal_range = 120.;
    mount.height_mod = 1.0;
    mount.ballistic = false;
    own.combat.range_envelope = Some(mount);
    s.profiles.insert("own".into(), own);
    assert!(post_contact::ContactReach::observe(&a, &s).unsafe_hold());
}

#[test]
fn post_contact_pending_reset_cannot_spend_or_retain_the_grant() {
    let (a, mut s, actor) = fixture();
    let mut controller = SquadController::default();
    let mut spent = false;
    let role = Some(SquadRole::Spearhead);
    controller
        .update_post_contact(&a, &s, &actor, role, None, &mut spent)
        .unwrap();
    s.tick = Tick(30);
    let (out, _, event) = controller
        .update_post_contact(&a, &s, &actor, None, None, &mut spent)
        .unwrap();
    assert_eq!(out.formation.accepted, FormationMode::Charge);
    assert_eq!(event, None);
    assert!(!spent);
    s.tick = Tick(45);
    let (_, _, event) = controller
        .update_post_contact(&a, &s, &actor, role, None, &mut spent)
        .unwrap();
    assert_eq!(event, Some(PostContactEvent::Activated));
    s.tick = Tick(46);
    let (out, _, event) = controller
        .update_post_contact(&a, &s, &actor, None, None, &mut spent)
        .unwrap();
    assert_eq!(out.formation.accepted, FormationMode::Charge);
    assert_eq!(event, Some(PostContactEvent::AuthorityLost));
    assert!(spent);
}
