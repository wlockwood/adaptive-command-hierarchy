use ach_core::*;

fn proposal(work: BuilderWorkKind) -> CommandProposal {
    CommandProposal {
        id: ProposalId(1),
        owner: ControllerId(3),
        epoch: 1,
        mission: None,
        valid_until: Tick(20),
        command: CoreCommand::BuilderWork {
            builder: UnitId(1),
            work,
        },
    }
}

#[test]
fn every_builder_work_kind_requires_quartermaster_builder_and_current_epoch() {
    for work in [
        BuilderWorkKind::Assist { target: UnitId(2) },
        BuilderWorkKind::Repair { target: UnitId(2) },
        BuilderWorkKind::Reclaim { target: UnitId(2) },
    ] {
        let p = proposal(work);
        assert_eq!(p.command.unit(), UnitId(1));
        let mut roster = Roster::default();
        roster
            .insert(UnitId(1), ControllerId(3), UnitRole::Builder)
            .unwrap();
        assert_eq!(roster.authorize(&p), Ok(()));
        let mut wrong = p.clone();
        wrong.owner = ControllerId(99);
        assert_eq!(roster.authorize(&wrong), Err(CoreError::AuthorityViolation));
        wrong = p.clone();
        wrong.epoch = 2;
        assert_eq!(roster.authorize(&wrong), Err(CoreError::NotOwner));
        for role in [UnitRole::Combat, UnitRole::Factory, UnitRole::Structure] {
            let mut other = Roster::default();
            other.insert(UnitId(1), ControllerId(3), role).unwrap();
            assert_eq!(other.authorize(&p), Err(CoreError::AuthorityViolation));
        }
        let wire = serde_json::to_value(&p.command).unwrap();
        assert_eq!(wire["kind"], "builder_work");
        assert_eq!(
            serde_json::from_value::<CoreCommand>(wire).unwrap(),
            p.command
        );
    }
}
