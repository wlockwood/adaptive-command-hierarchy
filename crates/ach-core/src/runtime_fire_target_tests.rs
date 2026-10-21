use super::*;
#[test]
fn each_legal_snapshot_invalidates_fire_delivery_before_late_feedback_even_off_execution_cadence() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "unit".into(),
        position: Point2::new(200., 200.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 50.,
    });
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(250., 200.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    });
    bot.step(&s, &Default::default()).unwrap();
    let token = bot.roster.token(UnitId(1)).unwrap();
    let proposal = |id| CommandProposal {
        id: ProposalId(id),
        owner: token.owner,
        epoch: token.epoch,
        mission: None,
        valid_until: Tick(100),
        command: CoreCommand::SetFireTarget {
            unit: UnitId(1),
            target: Some(UnitId(90)),
        },
    };
    bot.scheduler.submit(proposal(10000));
    assert_eq!(bot.scheduler.drain(Tick(0), &bot.roster).len(), 1);
    s.tick = Tick(1);
    s.contacts.clear();
    bot.step(
        &s,
        &AdapterFeedback {
            commands: vec![CommandResult {
                proposal: ProposalId(10000),
                accepted: true,
                reason: None,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    s.tick = Tick(2);
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(250., 200.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    });
    bot.step(&s, &Default::default()).unwrap();
    bot.scheduler.submit(proposal(10001));
    assert_eq!(
        bot.scheduler.drain(s.tick, &bot.roster).len(),
        1,
        "off-cadence lost contact plus late ACK must not suppress reacquired target"
    );
    s.tick = Tick(3);
    s.contacts.clear();
    bot.observe_final(
        &s,
        &AdapterFeedback {
            commands: vec![CommandResult {
                proposal: ProposalId(10001),
                accepted: true,
                reason: None,
            }],
            ..Default::default()
        },
    )
    .unwrap();
    s.tick = Tick(4);
    bot.scheduler.submit(proposal(10002));
    assert_eq!(
        bot.scheduler.drain(s.tick, &bot.roster).len(),
        1,
        "final legal observation also invalidates fire delivery before ACK"
    );
}
