use super::*;

fn unit(id: u64) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "mobile".into(),
        position: Point2::new(1., 1.),
        health: 10.,
        max_health: 10.,
        active: true,
        role: UnitRole::Combat,
        range: 10.,
        speed: 1.,
    }
}
fn bot() -> HierarchyBot {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    bot.members = BTreeMap::from([
        (SquadId(1), vec![UnitId(1), UnitId(2), UnitId(4)]),
        (SquadId(2), vec![UnitId(2), UnitId(3)]),
    ]);
    for (id, owner) in [(1, 11), (2, 12), (3, 12), (4, 11), (5, 3), (6, 3)] {
        bot.roster
            .insert(
                UnitId(id),
                ControllerId(owner),
                if id >= 5 {
                    UnitRole::Builder
                } else {
                    UnitRole::Combat
                },
            )
            .unwrap();
    }
    let project = crate::opening::ConstructionId(10);
    bot.roster
        .register_construction(project, JobId(7), 1)
        .unwrap();
    for id in [5, 6] {
        bot.roster
            .register_build_priority_assignment(UnitId(id), project, 1)
            .unwrap();
    }
    bot
}
// The pre-refactor reconciliation defines removal and authority semantics.
fn original_reconcile(bot: &mut HierarchyBot, snapshot: &ActorSnapshot) {
    let alive: BTreeSet<_> = snapshot.units.iter().map(|u| u.id).collect();
    let owners: BTreeMap<_, _> = bot
        .members
        .keys()
        .map(|&id| (id, bot.squad_owner(id)))
        .collect();
    for (&squad, units) in &mut bot.members {
        units.retain(|id| {
            if !alive.contains(id) {
                bot.roster.remove(*id);
                false
            } else {
                bot.roster
                    .token(*id)
                    .is_some_and(|t| t.owner == owners[&squad])
            }
        });
    }
    let dead: Vec<_> = bot
        .roster
        .records()
        .into_iter()
        .filter(|r| !alive.contains(&r.unit))
        .map(|r| r.unit)
        .collect();
    for id in dead {
        bot.roster.remove(id);
    }
}
fn assert_same(actual: &HierarchyBot, expected: &HierarchyBot) {
    assert_eq!(actual.members, expected.members);
    assert_eq!(actual.roster, expected.roster);
    for id in 0..=6 {
        assert_eq!(
            actual.roster.role(UnitId(id)),
            expected.roster.role(UnitId(id))
        );
    }
}
#[test]
fn reconciliation_preserves_loss_transfer_and_duplicate_membership_semantics() {
    let mut actual = bot();
    let mut expected = bot();
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(100., 100.));
    snapshot.units = [1, 2, 3, 6].map(unit).into();
    actual.reconcile_members(&snapshot);
    original_reconcile(&mut expected, &snapshot);
    assert_same(&actual, &expected);
    for bot in [&mut actual, &mut expected] {
        let token = bot.roster.token(UnitId(3)).unwrap();
        bot.roster
            .transfer(UnitId(3), token, ControllerId(11), Tick(2))
            .unwrap();
    }
    snapshot.units.retain(|u| u.id != UnitId(2));
    snapshot.units.reverse();
    actual.reconcile_members(&snapshot);
    original_reconcile(&mut expected, &snapshot);
    assert_same(&actual, &expected);
    snapshot.units.clear();
    actual.reconcile_members(&snapshot);
    original_reconcile(&mut expected, &snapshot);
    assert_same(&actual, &expected);
}

fn directive(squad: u64, units: &[u64]) -> SquadDirective {
    SquadDirective {
        role: crate::brains::platoon_plan::SquadRole::Support,
        mode: FormationMode::Hold,
        selector_allowed: false,
        selector_region: None,
        assignment: SquadAssignment {
            units: units.iter().map(|&id| UnitId(id)).collect(),
            key: MissionKey {
                id: MissionId(1),
                revision: 1,
            },
            squad: SquadId(squad),
            revision: 1,
            kind: MissionKind::Hold,
            anchor: Point2::new(1., 1.),
            region: Region {
                center: Point2::new(1., 1.),
                radius: 10.,
            },
            rally: Point2::new(1., 1.),
            target: None,
            deadline: Tick(30),
            expires: Tick(40),
            may_retreat: false,
            preset_revision: 1,
        },
    }
}
#[test]
fn plan_membership_change_ignores_order_duplicates_and_empty_squads_but_detects_live_changes() {
    let mut bot = bot();
    bot.members = BTreeMap::from([
        (SquadId(1), vec![UnitId(3), UnitId(1), UnitId(1)]),
        (SquadId(2), vec![UnitId(2)]),
        (SquadId(3), vec![UnitId(99)]),
    ]);
    bot.plan_directives = BTreeMap::from([
        (SquadId(1), directive(1, &[1, 3])),
        (SquadId(2), directive(2, &[2])),
    ]);
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(100., 100.));
    snapshot.units = [3, 2, 1].map(unit).into();
    assert!(!bot.plan_members_changed(&snapshot));
    bot.members.get_mut(&SquadId(1)).unwrap().reverse();
    assert!(!bot.plan_members_changed(&snapshot));
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .active = false;
    assert!(bot.plan_members_changed(&snapshot));
    bot.plan_directives.remove(&SquadId(2));
    assert!(!bot.plan_members_changed(&snapshot));
    bot.plan_directives.insert(SquadId(3), directive(3, &[99]));
    assert!(bot.plan_members_changed(&snapshot));
    bot.plan_directives.remove(&SquadId(3));
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(3))
        .unwrap()
        .health = 0.;
    assert!(bot.plan_members_changed(&snapshot));
    bot.plan_directives.insert(SquadId(1), directive(1, &[1]));
    assert!(!bot.plan_members_changed(&snapshot));
}
