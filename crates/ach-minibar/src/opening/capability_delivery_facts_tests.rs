use super::*;
use ach_core::{
    AuthorizationId, MissionId, OwnUnit, ProposalId, RequestId, Visibility,
    own_lifecycle::{OwnLifecycleEvent, OwnLifecycleKind},
};

const PRODUCT: UnitId = UnitId((3 << 32) | 10);
const FACTORY: UnitId = UnitId(20);
const HOSTILE: UnitId = UnitId(50);
const JOB: JobId = JobId(60);
const PLATOON: PlatoonId = PlatoonId(7);

fn binding() -> DemandBinding {
    DemandBinding {
        request: RequestId(1),
        revision: 2,
        mission: MissionKey {
            id: MissionId(3),
            revision: 4,
        },
        requester: ControllerId(2),
        epoch: 1,
        issued: Tick(10),
        expires: Tick(70),
        authorization: AuthorizationId(2),
    }
}

struct Fixture {
    continuity: bool,
    binding: DemandBinding,
    current: Option<DemandBinding>,
    snapshot: ActorSnapshot,
    roster: Roster,
    release: DeliveryRelease,
    membership: DeliveryMembership,
    mission: DeliveryMission,
    resets: [DeliveryResetAck; 2],
    motion: Option<DeliveryAssembly>,
    effect: Option<DeliveryNativeEffect>,
    losses: OwnLossLedger,
    products: Vec<ProductRequirements>,
}

impl Fixture {
    fn new() -> Self {
        let binding = binding();
        let owner = ControllerId(8);
        let scope = DeliveryScope {
            unit: PRODUCT,
            platoon: PLATOON,
            mission: binding.mission,
            owner,
            epoch: 2,
        };
        let region = Region {
            center: Point2::new(100., 100.),
            radius: 25.,
        };
        let mut snapshot = ActorSnapshot::empty(0, Tick(40), Point2::new(1000., 1000.));
        snapshot.units.push(OwnUnit {
            id: PRODUCT,
            definition: "ground".into(),
            position: region.center,
            active: true,
            health: 100.,
            max_health: 100.,
            role: UnitRole::Combat,
            range: 40.,
            speed: 5.,
        });
        snapshot.contacts.push(Contact {
            id: HOSTILE,
            position: region.center,
            identity: Some("hostile".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        let mut roster = Roster::default();
        roster
            .insert(PRODUCT, ControllerId(9), UnitRole::Combat)
            .unwrap();
        roster
            .transfer(PRODUCT, roster.token(PRODUCT).unwrap(), owner, Tick(25))
            .unwrap();
        let resets = [
            CoreCommand::CancelOrders { unit: PRODUCT },
            CoreCommand::SetFireTarget {
                unit: PRODUCT,
                target: None,
            },
        ]
        .map(|command| {
            let id = ProposalId(if matches!(command, CoreCommand::CancelOrders { .. }) {
                10
            } else {
                11
            });
            DeliveryResetAck {
                proposal: CommandProposal {
                    id,
                    owner,
                    epoch: scope.epoch,
                    mission: None,
                    valid_until: Tick(60),
                    command,
                },
                result: CommandResult {
                    proposal: id,
                    accepted: true,
                    reason: None,
                },
                issued_at: Tick(26),
                observed_at: Tick(27),
            }
        });
        Self {
            continuity: false,
            current: Some(binding.clone()),
            binding,
            snapshot,
            roster,
            release: DeliveryRelease {
                side: 0,
                job: JOB,
                project: ConstructionId(61),
                producer: FACTORY,
                sequence: 42,
                product: PRODUCT,
                tick: Tick(22),
            },
            membership: DeliveryMembership::Assigned {
                scope,
                assigned_at: Tick(25),
                reset_complete: true,
                reset_proposals: [ProposalId(10), ProposalId(11)],
            },
            mission: DeliveryMission {
                platoon: PLATOON,
                mission: scope.mission,
                owner,
                issued_at: Tick(11),
                expires: Tick(200),
                assembly: Some(region),
                objective: Some(region),
            },
            resets,
            motion: None,
            effect: Some(DeliveryNativeEffect {
                event_sequence: 108,
                tick: Tick(40),
                source: PRODUCT,
                target: HOSTILE,
                kind: DeliveryEffectKind::Launch,
            }),
            losses: OwnLossLedger::default(),
            products: vec![ProductRequirements {
                definition: "ground".into(),
                capabilities: Some(vec![Capability::GroundCombat]),
                capability_ranges: vec![],
                required_active_definitions: Some(vec![]),
            }],
        }
    }

    fn fact(&self) -> CapabilityDeliveryFact {
        observe_capability_delivery(CapabilityDeliveryInput {
            committed_work_continuity: self.continuity,
            snapshot: &self.snapshot,
            roster: &self.roster,
            binding: &self.binding,
            current_binding: self.current.as_ref(),
            platoon: PLATOON,
            job: JOB,
            producer: FACTORY,
            native_sequence: Some(42),
            expected_product: Some(PRODUCT),
            definition: "ground",
            release: Some(self.release),
            membership: self.membership,
            mission: Some(self.mission),
            reset_acknowledgements: Some(&self.resets),
            prior_arrival: self.motion,
            native_effect: self.effect,
            own_losses: &self.losses,
            products: &self.products,
        })
    }
}

#[test]
fn committed_work_keeps_admission_binding_after_preference_revision() {
    let mut fixture = Fixture::new();
    fixture.continuity = true;
    fixture.current.as_mut().unwrap().revision += 1;
    let fact = fixture.fact();
    assert_eq!(fact.binding, fixture.binding);
    assert!(fact.binding_current);
    assert_eq!(fact.disposition, CapabilityDeliveryDisposition::Arrived);
    assert!(fact.ready_for_request);
}

#[test]
fn committed_work_rejects_changed_authority_expiry_and_capability_loss() {
    for change in 0..10 {
        let mut fixture = Fixture::new();
        fixture.continuity = true;
        let current = fixture.current.as_mut().unwrap();
        current.revision += 1;
        match change {
            0 => current.request = RequestId(99),
            1 => current.mission.revision += 1,
            2 => current.requester = ControllerId(99),
            3 => current.epoch += 1,
            4 => current.authorization = AuthorizationId(99),
            5 => current.issued = Tick(11),
            6 => current.expires = fixture.snapshot.tick,
            7 => fixture.products.clear(),
            8 => current.revision = fixture.binding.revision - 1,
            9 => fixture.current = None,
            _ => unreachable!(),
        }
        let fact = fixture.fact();
        assert_eq!(fact.disposition, CapabilityDeliveryDisposition::HistoricalBinding, "case {change}");
        assert!(!fact.ready_for_request, "case {change}");
    }
}

#[test]
fn committed_work_rejects_changed_mission_or_transferred_owner() {
    for change in 0..3 {
        let mut fixture = Fixture::new();
        fixture.continuity = true;
        match change {
            0 => fixture.mission.mission.revision += 1,
            1 => fixture.mission.owner = ControllerId(99),
            2 => {
                let token = fixture.roster.token(PRODUCT).unwrap();
                fixture.roster.transfer(PRODUCT, token, ControllerId(99), Tick(30)).unwrap();
            }
            _ => unreachable!(),
        }
        let fact = fixture.fact();
        assert_eq!(fact.disposition, CapabilityDeliveryDisposition::HistoricalBinding, "case {change}");
        assert!(!fact.ready_for_request);
    }
}

#[test]
fn arrived_and_same_pressure_native_launch_are_exact_and_replay_stable() {
    let mut fixture = Fixture::new();
    let arrived = fixture.fact();
    assert_eq!(arrived.disposition, CapabilityDeliveryDisposition::Arrived);
    assert!(arrived.ready_for_request);
    assert_eq!(arrived.assembly.unwrap().tick, Tick(40));
    assert!(arrived.contribution.is_none());
    fixture.motion = arrived.assembly;
    fixture.snapshot.tick = Tick(41);
    fixture.effect.as_mut().unwrap().tick = Tick(41);
    let fact = fixture.fact();
    assert_eq!(fact.contribution.as_ref().unwrap().pressure.id, HOSTILE);
    assert_eq!(fact, fixture.fact());
    fixture.snapshot.contacts[0].id = UnitId(HOSTILE.0 + (1 << 32));
    assert!(fixture.fact().contribution.is_none());
}

#[test]
fn wrong_mission_diversion_and_reused_product_slots_receive_no_credit() {
    let mut fixture = Fixture::new();
    fixture.mission.mission.revision += 1;
    let fact = fixture.fact();
    assert_eq!(fact.disposition, CapabilityDeliveryDisposition::Diverted);
    assert!(!fact.ready_for_request);
    assert!(fact.contribution.is_none());
    let mut fixture = Fixture::new();
    fixture.release.product = UnitId(PRODUCT.0 + (1 << 32));
    assert_eq!(
        fixture.fact().disposition,
        CapabilityDeliveryDisposition::ReleaseUnobserved
    );
    let mut fixture = Fixture::new();
    fixture.release.sequence += 1;
    assert_eq!(
        fixture.fact().disposition,
        CapabilityDeliveryDisposition::ReleaseUnobserved
    );
}

#[test]
fn stale_reset_and_pre_handoff_fire_receive_no_credit() {
    let mut fixture = Fixture::new();
    fixture.resets[0].proposal.epoch -= 1;
    let fact = fixture.fact();
    assert_eq!(
        fact.disposition,
        CapabilityDeliveryDisposition::ResetPending
    );
    assert!(!fact.ready_for_request);
    let mut fixture = Fixture::new();
    fixture.snapshot.tick = Tick(26);
    fixture.effect.as_mut().unwrap().tick = Tick(26);
    assert!(fixture.fact().contribution.is_none());
    let mut fixture = Fixture::new();
    fixture.resets[1] = fixture.resets[0].clone();
    assert_eq!(
        fixture.fact().disposition,
        CapabilityDeliveryDisposition::ResetPending
    );
}

#[test]
fn acknowledgement_tick_does_not_imply_a_post_handoff_arrival() {
    let mut fixture = Fixture::new();
    fixture.snapshot.tick = Tick(27);
    let fact = fixture.fact();
    assert_eq!(fact.handoff_at, Some(Tick(27)));
    assert_eq!(fact.arrival, DeliveryArrival::Unknown);
    assert!(!fact.ready_for_request);
}

#[test]
fn assignment_outside_assembly_and_unknown_arrival_leave_ready_gap_open() {
    let mut fixture = Fixture::new();
    fixture.snapshot.units[0].position = Point2::new(300., 300.);
    let fact = fixture.fact();
    assert_eq!(fact.disposition, CapabilityDeliveryDisposition::Assigned);
    assert_eq!(fact.arrival, DeliveryArrival::Outside);
    assert!(!fact.ready_for_request);
    fixture.mission.assembly = None;
    assert_eq!(fixture.fact().arrival, DeliveryArrival::Unknown);
}

#[test]
fn expired_or_revised_release_stays_with_original_binding() {
    let mut fixture = Fixture::new();
    fixture.current.as_mut().unwrap().revision += 1;
    let fact = fixture.fact();
    assert_eq!(fact.binding, fixture.binding);
    assert_eq!(
        fact.disposition,
        CapabilityDeliveryDisposition::HistoricalBinding
    );
    assert!(!fact.ready_for_request);
    let mut fixture = Fixture::new();
    fixture.binding.expires = Tick(20);
    let fact = fixture.fact();
    assert!(fact.deadline_elapsed);
    assert_eq!(
        fact.disposition,
        CapabilityDeliveryDisposition::HistoricalBinding
    );
    assert_eq!(fact.release_age_ticks, Some(18));
}

#[test]
fn missing_unit_and_explicit_certified_own_loss_are_distinct() {
    let mut fixture = Fixture::new();
    fixture.snapshot.units.clear();
    assert_eq!(fixture.fact().loss, DeliveryLoss::Unknown);
    fixture.losses.ingest(
        &fixture.snapshot,
        &[OwnLifecycleEvent {
            unit: PRODUCT,
            side: 0,
            tick: Tick(39),
            kind: OwnLifecycleKind::Destroyed,
        }],
    );
    let fact = fixture.fact();
    assert_eq!(fact.disposition, CapabilityDeliveryDisposition::Lost);
    assert_eq!(fact.loss, DeliveryLoss::Destroyed(Tick(39)));
    assert!(!fact.ready_for_request);
}

#[test]
fn prior_arrival_only_counts_with_same_scope_and_original_deadline() {
    let mut fixture = Fixture::new();
    fixture.motion = fixture.fact().assembly;
    fixture.snapshot.tick = Tick(45);
    fixture.snapshot.units[0].position = Point2::new(300., 300.);
    assert!(fixture.fact().ready_for_request);
    fixture.motion.as_mut().unwrap().scope.epoch += 1;
    assert!(!fixture.fact().ready_for_request);
    fixture.current.as_mut().unwrap().expires = Tick(35);
    let fact = fixture.fact();
    assert!(fact.deadline_elapsed);
    assert_eq!(fact.disposition, CapabilityDeliveryDisposition::Assigned);
}

#[test]
fn arrival_on_exclusive_deadline_is_explicitly_late() {
    let mut fixture = Fixture::new();
    fixture.current.as_mut().unwrap().expires = fixture.snapshot.tick;
    let fact = fixture.fact();
    assert_eq!(fact.disposition, CapabilityDeliveryDisposition::Arrived);
    assert_eq!(fact.arrival, DeliveryArrival::Late);
    assert!(fact.deadline_elapsed);
    assert!(!fact.ready_for_request);
    assert_eq!(fact.release_timely, Some(true));
}

#[test]
fn reserve_and_unclassified_products_do_not_receive_credit() {
    let mut fixture = Fixture::new();
    fixture.membership = DeliveryMembership::Reserve;
    assert_eq!(
        fixture.fact().disposition,
        CapabilityDeliveryDisposition::Reserve
    );
    let mut fixture = Fixture::new();
    fixture.products[0].capabilities = Some(vec![Capability::Recon]);
    assert_eq!(
        fixture.fact().disposition,
        CapabilityDeliveryDisposition::CapabilityUnverified
    );
}
