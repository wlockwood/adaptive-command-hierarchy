use ach_core::team::rescue_authority::*;
use ach_core::*;
fn fixture() -> (RescueAuthority, CurrentRescueAuthority) {
    let units = vec![
        RescueUnitBinding {
            unit: UnitId(1),
            token: OwnershipToken {
                owner: ControllerId(80),
                epoch: 4,
            },
            platoon: Some(PlatoonId(7)),
            mission_recipient: ControllerId(10),
        },
        RescueUnitBinding {
            unit: UnitId(2),
            token: OwnershipToken {
                owner: ControllerId(81),
                epoch: 9,
            },
            platoon: Some(PlatoonId(7)),
            mission_recipient: ControllerId(10),
        },
    ];
    let a = RescueAuthority {
        mission: MissionKey {
            id: MissionId(3),
            revision: 1,
        },
        roster_revision: u64::from(u32::MAX) + 2,
        parent: ControllerId(5),
        mission_expires: Tick(100),
        mission_deadline: Tick(90),
        evidence_observed_at: Tick(10),
        evidence_expires: Tick(30),
        authorization_expires: Tick(25),
        original_cohort: units.clone(),
    };
    let c = CurrentRescueAuthority {
        now: Tick(15),
        mission: a.mission,
        roster_revision: a.roster_revision,
        parent: a.parent,
        mission_active: true,
        mission_expires: a.mission_expires,
        mission_deadline: a.mission_deadline,
        evidence_unchanged: true,
        current_cohort: units,
    };
    (a, c)
}
#[test]
fn independent_squad_owners_are_valid_and_epochs_remain_bound() {
    let (a, mut c) = fixture();
    assert_eq!(a.revalidate(&c), Ok(()));
    c.current_cohort[1].token.epoch += 1;
    assert_eq!(
        a.revalidate(&c),
        Err(RescueAuthorityRefusal::AssignmentChanged)
    );
}
#[test]
fn old_wide_roster_revision_cannot_alias_and_missing_original_member_refuses() {
    let (a, mut c) = fixture();
    c.roster_revision = 1;
    assert_eq!(a.revalidate(&c), Err(RescueAuthorityRefusal::StaleRoster));
    c.roster_revision = a.roster_revision;
    c.current_cohort.pop();
    assert_eq!(
        a.revalidate(&c),
        Err(RescueAuthorityRefusal::AssignmentChanged)
    );
}
#[test]
fn evidence_does_not_renew_on_refresh_and_expiry_is_strict() {
    let (a, mut c) = fixture();
    c.evidence_unchanged = false;
    assert_eq!(
        a.revalidate(&c),
        Err(RescueAuthorityRefusal::EvidenceChanged)
    );
    c.evidence_unchanged = true;
    c.now = a.authorization_expires;
    assert_eq!(a.revalidate(&c), Err(RescueAuthorityRefusal::Expired));
}
#[test]
fn revised_mission_and_counter_exhaustion_refuse_before_effect() {
    let (mut a, mut c) = fixture();
    c.mission.revision += 1;
    assert_eq!(a.revalidate(&c), Err(RescueAuthorityRefusal::StaleMission));
    c.mission = a.mission;
    a.roster_revision = u64::MAX;
    c.roster_revision = u64::MAX;
    assert_eq!(
        a.revalidate(&c),
        Err(RescueAuthorityRefusal::CounterOverflow)
    );
}
