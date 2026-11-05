use ach_core::*;
use ach_core::opening::{BuildFacing, ConstructionId};
fn proposal(command: CoreCommand, owner: u64) -> CommandProposal {
    CommandProposal {id:ProposalId(1),owner:ControllerId(owner),epoch:1,mission:None,valid_until:Tick(50),command}
}
#[test]
fn construction_commands_require_a_quartermaster_owned_builder() {
    let command = CoreCommand::Build {builder:UnitId(1),definition:"armmex".into(),position:Point2::new(100.0,100.0),facing:BuildFacing::East,job:JobId(1)};
    assert_eq!(command.unit(),UnitId(1));
    let mut roster = Roster::default();
    roster.insert(UnitId(1),ControllerId(3),UnitRole::Builder).unwrap();
    assert!(roster.authorize(&proposal(command.clone(),3)).is_ok());
    assert!(roster.authorize(&proposal(command.clone(),4)).is_err());
    for role in [UnitRole::Combat,UnitRole::Factory,UnitRole::Structure] {
        let mut r = Roster::default();r.insert(UnitId(1),ControllerId(3),role).unwrap();
        assert!(r.authorize(&proposal(command.clone(),3)).is_err());
    }
    let cancel = CoreCommand::CancelConstruction {builder:UnitId(1),project:ConstructionId(8),job:JobId(1)};
    assert!(roster.authorize(&proposal(cancel.clone(),3)).is_err());
    roster.register_construction(ConstructionId(8),JobId(1),1).unwrap();
    roster.remove(UnitId(1));
    assert!(roster.authorize(&proposal(cancel.clone(),3)).is_ok(),"project authority survives loss of its builder");
    assert!(roster.authorize(&proposal(cancel,4)).is_err());
    let wire = serde_json::to_value(&command).unwrap();
    assert_eq!(wire["kind"],"build");
    assert_eq!(wire["facing"],"east");
    assert_eq!(serde_json::from_value::<CoreCommand>(wire).unwrap(),command);
}
