//! Constructors only: no MiniBAR World or physical step.
use ach_core::{team::*, *};
use ach_minibar::team_host::MiniBarTeamStrategy;

fn config() -> TeamConfig {
    let site = Region {
        center: Point2::new(500., 500.),
        radius: 100.,
    };
    let authority = Region {
        center: site.center,
        radius: 1000.,
    };
    TeamConfig {
        schema_version: 1,
        platoons: vec![PlatoonSpec {
            id: PlatoonId(1),
            members: vec![UnitId(1)],
            priority: 1,
            settings: BotConfig {
                mission: MissionKind::Hold,
                region: authority,
                rally: site.center,
                deadline: Tick(1200),
                expires: Tick(1230),
                request_reinforcement: false,
                budget: ResourceAmount::default(),
                destruction_evidence: DestructionEvidence::Witnessed,
                ..Default::default()
            },
            objective_region: site,
            assembly_region: site,
            desired_combat_value: 100.,
        }],
        reserve: vec![],
        reserve_region: site,
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    }
}

#[test]
fn opening_constructor_reuses_host_and_preserves_legacy_constructor_validation() {
    assert!(MiniBarTeamStrategy::new(config()).is_err());
    let host = MiniBarTeamStrategy::new_opening(config()).unwrap();
    assert_eq!(host.destruction_evidence(), DestructionEvidence::Witnessed);
    assert!(host.last.is_none());
    assert!(host.error.is_none());
    assert!(host.bot.missions().is_empty());
}

#[test]
fn opening_constructor_does_not_bypass_team_validation() {
    let mut c = config();
    c.platoons[0].settings.target = Some(UnitId(99));
    assert!(MiniBarTeamStrategy::new_opening(c).is_err());
    let mut c = config();
    c.platoons[0].members.push(UnitId(1));
    assert!(MiniBarTeamStrategy::new_opening(c).is_err());
    let mut c = config();
    c.allocation = AllocationPolicy::ReserveByDeliveryV1;
    assert!(MiniBarTeamStrategy::new_opening(c).is_err());
}
