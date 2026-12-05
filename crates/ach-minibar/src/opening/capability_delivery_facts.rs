//! Read-only delivery projection for one historically bound Quartermaster job.
use ach_core::capability_supply::{Capability, DemandBinding, ProductRequirements};
use ach_core::opening::{ConstructionId, ConstructionJob};
use ach_core::own_lifecycle::OwnLossLedger;
use ach_core::{
    ActorSnapshot, CommandProposal, CommandResult, Contact, ControllerId, CoreCommand, JobId,
    MissionKey, PlatoonId, Point2, ProposalId, Region, Roster, Tick, UnitId, UnitRole,
};
use serde::{Deserialize, Serialize};

/// Join the bridge's native factory release to the scheduler and its exact frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryRelease {
    pub side: u8,
    pub job: JobId,
    pub project: ConstructionId,
    pub producer: UnitId,
    pub sequence: u64,
    pub product: UnitId,
    pub tick: Tick,
}

impl DeliveryRelease {
    /// The existing factory bridge records completion for a matched native
    /// release after final progress and spend. Use only its Produce jobs.
    pub fn from_factory_job(side: u8, sequence: u64, job: &ConstructionJob) -> Option<Self> {
        Some(Self {
            side,
            job: job.job(),
            project: job.project()?,
            producer: job.builder(),
            sequence,
            product: job.frame()?,
            tick: job.completed_tick()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryScope {
    pub unit: UnitId,
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub owner: ControllerId,
    pub epoch: u64,
}

/// Read from authoritative TeamRuntime membership and its transfer/reset source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeliveryMembership {
    Unknown,
    Unenrolled,
    Reserve,
    Assigned {
        scope: DeliveryScope,
        assigned_at: Tick,
        reset_complete: bool,
        /// Movement cancel and target clear, in that order.
        reset_proposals: [ProposalId; 2],
    },
}

/// Current nonterminal TeamRuntime mission context.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliveryMission {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub owner: ControllerId,
    pub issued_at: Tick,
    pub expires: Tick,
    pub assembly: Option<Region>,
    pub objective: Option<Region>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliveryResetAck {
    pub proposal: CommandProposal,
    pub result: CommandResult,
    pub issued_at: Tick,
    pub observed_at: Tick,
}

/// Position sample taken after handoff. A retained first arrival must keep this scope.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliveryAssembly {
    pub scope: DeliveryScope,
    pub tick: Tick,
    pub region: Region,
    pub position: Point2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryEffectKind {
    Launch,
    AttributedDamage,
}

/// Passive evaluator evidence from the engine event stream. Command proposals
/// and accepted target orders cannot populate this field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryNativeEffect {
    pub event_sequence: u64,
    pub tick: Tick,
    pub source: UnitId,
    pub target: UnitId,
    pub kind: DeliveryEffectKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeliveryContribution {
    pub native: DeliveryNativeEffect,
    pub pressure: Contact,
    pub objective: Region,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityDeliveryDisposition {
    Pending,
    ReleaseUnobserved,
    UnitUnobserved,
    ReleasedUnenrolled,
    Reserve,
    ResetPending,
    AssignmentUnknown,
    CapabilityUnverified,
    Assigned,
    Arrived,
    Diverted,
    HistoricalBinding,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryArrival {
    Unknown,
    Outside,
    OnTime,
    Late,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryLoss {
    Unknown,
    Present,
    Destroyed(Tick),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilityDeliveryFact {
    pub side: u8,
    pub binding: DemandBinding,
    pub platoon: PlatoonId,
    pub job: JobId,
    pub producer: UnitId,
    pub sequence: Option<u64>,
    pub expected_product: Option<UnitId>,
    pub definition: String,
    pub observed_at: Tick,
    pub request_age_ticks: u64,
    pub deadline: Tick,
    pub deadline_elapsed: bool,
    pub binding_current: bool,
    pub release: Option<DeliveryRelease>,
    pub release_age_ticks: Option<u64>,
    pub release_timely: Option<bool>,
    pub membership: DeliveryMembership,
    pub mission: Option<DeliveryMission>,
    pub reset_acknowledgements: Option<[DeliveryResetAck; 2]>,
    pub handoff_at: Option<Tick>,
    pub assembly: Option<DeliveryAssembly>,
    pub arrival: DeliveryArrival,
    pub loss: DeliveryLoss,
    pub disposition: CapabilityDeliveryDisposition,
    /// This is per-unit status. Consumers fold by full UnitId, never by poll or
    /// event count. Scheduler pending value is independent of this field.
    pub ready_for_request: bool,
    pub native_effect: Option<DeliveryNativeEffect>,
    pub contribution: Option<DeliveryContribution>,
}

pub struct CapabilityDeliveryInput<'a> {
    pub committed_work_continuity: bool,
    pub snapshot: &'a ActorSnapshot,
    pub roster: &'a Roster,
    pub binding: &'a DemandBinding,
    pub current_binding: Option<&'a DemandBinding>,
    pub platoon: PlatoonId,
    pub job: JobId,
    pub producer: UnitId,
    pub native_sequence: Option<u64>,
    pub expected_product: Option<UnitId>,
    pub definition: &'a str,
    pub release: Option<DeliveryRelease>,
    pub membership: DeliveryMembership,
    pub mission: Option<DeliveryMission>,
    pub reset_acknowledgements: Option<&'a [DeliveryResetAck; 2]>,
    pub prior_arrival: Option<DeliveryAssembly>,
    pub native_effect: Option<DeliveryNativeEffect>,
    pub own_losses: &'a OwnLossLedger,
    pub products: &'a [ProductRequirements],
}

fn same_request(a: &DemandBinding, b: &DemandBinding) -> bool {
    a.request == b.request
        && a.revision == b.revision
        && a.mission == b.mission
        && a.requester == b.requester
        && a.epoch == b.epoch
        && a.issued == b.issued
        && a.authorization == b.authorization
}

pub(super) fn committed_request(a: &DemandBinding, b: &DemandBinding) -> bool {
    a.request == b.request
        && a.revision <= b.revision
        && a.mission == b.mission
        && a.requester == b.requester
        && a.epoch == b.epoch
        && a.issued == b.issued
        && a.authorization == b.authorization
}

fn handoff_at(
    acknowledgements: &[DeliveryResetAck; 2],
    scope: DeliveryScope,
    expected: [ProposalId; 2],
    assigned_at: Tick,
    now: Tick,
) -> Option<Tick> {
    if expected[0] == expected[1] {
        return None;
    }
    let commands = [
        CoreCommand::CancelOrders { unit: scope.unit },
        CoreCommand::SetFireTarget {
            unit: scope.unit,
            target: None,
        },
    ];
    acknowledgements
        .iter()
        .zip(expected)
        .zip(commands)
        .all(|((ack, id), command)| {
            ack.proposal.id == id
                && ack.result.proposal == id
                && ack.result.accepted
                && ack.proposal.owner == scope.owner
                && ack.proposal.epoch == scope.epoch
                && ack.proposal.mission.is_none()
                && ack.proposal.command == command
                && assigned_at <= ack.issued_at
                && ack.issued_at <= ack.observed_at
                && ack.observed_at < ack.proposal.valid_until
                && ack.observed_at <= now
        })
        .then(|| {
            acknowledgements[0]
                .observed_at
                .max(acknowledgements[1].observed_at)
        })
}

/// Project one scheduler row at one poll. Supply scheduling and TeamRuntime
/// remain the authorities for duplicate suppression, assignment and reset.
/// The evaluator may supply a passive native effect at its source poll.
pub fn observe_capability_delivery(input: CapabilityDeliveryInput<'_>) -> CapabilityDeliveryFact {
    use CapabilityDeliveryDisposition as D;

    let now = input.snapshot.tick;
    let current = input
        .current_binding
        .filter(|binding| if input.committed_work_continuity {
            committed_request(input.binding, binding)
        } else {
            same_request(input.binding, binding)
        });
    let deadline = current.map_or(input.binding.expires, |binding| {
        input.binding.expires.min(binding.expires)
    });
    let release = input.release.filter(|release| {
        release.side == input.snapshot.side
            && release.job == input.job
            && release.producer == input.producer
            && Some(release.sequence) == input.native_sequence
            && Some(release.product) == input.expected_product
            && input.binding.issued <= release.tick
            && release.tick <= now
    });
    let mut fact = CapabilityDeliveryFact {
        side: input.snapshot.side,
        binding: input.binding.clone(),
        platoon: input.platoon,
        job: input.job,
        producer: input.producer,
        sequence: input.native_sequence,
        expected_product: input.expected_product,
        definition: input.definition.into(),
        observed_at: now,
        request_age_ticks: now.0.saturating_sub(input.binding.issued.0),
        deadline,
        deadline_elapsed: now >= deadline,
        binding_current: current.is_some() && (!input.committed_work_continuity || now < deadline),
        release,
        release_age_ticks: release.map(|release| now.0 - release.tick.0),
        release_timely: release.map(|release| release.tick < deadline),
        membership: input.membership,
        mission: input.mission,
        reset_acknowledgements: input.reset_acknowledgements.cloned(),
        handoff_at: None,
        assembly: None,
        arrival: DeliveryArrival::Unknown,
        loss: DeliveryLoss::Unknown,
        disposition: D::Pending,
        ready_for_request: false,
        native_effect: input.native_effect,
        contribution: None,
    };

    fact.disposition = delivery_disposition(&mut fact, &input);
    fact
}

fn delivery_disposition(
    fact: &mut CapabilityDeliveryFact,
    input: &CapabilityDeliveryInput<'_>,
) -> CapabilityDeliveryDisposition {
    use CapabilityDeliveryDisposition as D;

    let now = fact.observed_at;
    if input.committed_work_continuity && !fact.binding_current {
        return D::HistoricalBinding;
    }
    let Some(release) = fact.release else {
        return if input.expected_product.is_some() || input.release.is_some() {
            D::ReleaseUnobserved
        } else {
            D::Pending
        };
    };
    if let Some(tick) = input.own_losses.destroyed_at(release.product)
        && release.tick <= tick
        && tick <= now
    {
        fact.loss = DeliveryLoss::Destroyed(tick);
        return D::Lost;
    }
    let unit = input.snapshot.own(release.product);
    if unit.is_some_and(|unit| unit.health.is_finite() && unit.health > 0.) {
        fact.loss = DeliveryLoss::Present;
    }
    if !fact.binding_current || fact.release_timely != Some(true) {
        return D::HistoricalBinding;
    }
    let Some(unit) = unit.filter(|unit| unit.active && fact.loss == DeliveryLoss::Present) else {
        return D::UnitUnobserved;
    };
    let DeliveryMembership::Assigned {
        scope,
        assigned_at,
        reset_complete,
        reset_proposals,
    } = input.membership
    else {
        return match input.membership {
            DeliveryMembership::Unenrolled => D::ReleasedUnenrolled,
            DeliveryMembership::Reserve => D::Reserve,
            _ => D::AssignmentUnknown,
        };
    };
    if scope.unit != release.product || !(release.tick <= assigned_at && assigned_at <= now) {
        return D::AssignmentUnknown;
    }
    if !input
        .roster
        .token(scope.unit)
        .is_some_and(|token| token.owner == scope.owner && token.epoch == scope.epoch)
    {
        if input.committed_work_continuity {
            fact.binding_current = false;
            return D::HistoricalBinding;
        }
        return D::AssignmentUnknown;
    }
    if scope.platoon != input.platoon || scope.mission != fact.binding.mission {
        if input.committed_work_continuity {
            fact.binding_current = false;
            return D::HistoricalBinding;
        }
        return D::Diverted;
    }
    let Some(mission) = input.mission else {
        if input.committed_work_continuity {
            fact.binding_current = false;
            return D::HistoricalBinding;
        }
        return D::AssignmentUnknown;
    };
    if mission.platoon != scope.platoon || mission.mission != scope.mission {
        if input.committed_work_continuity {
            fact.binding_current = false;
            return D::HistoricalBinding;
        }
        return D::Diverted;
    }
    if mission.owner != scope.owner || !(mission.issued_at <= now && now < mission.expires) {
        if input.committed_work_continuity {
            fact.binding_current = false;
            return D::HistoricalBinding;
        }
        return D::AssignmentUnknown;
    }
    if !reset_complete {
        return D::ResetPending;
    }
    let Some(handoff) = input
        .reset_acknowledgements
        .and_then(|acks| handoff_at(acks, scope, reset_proposals, assigned_at, now))
    else {
        return D::ResetPending;
    };
    fact.handoff_at = Some(handoff);
    if unit.role != UnitRole::Combat
        || unit.definition != input.definition
        || !input.products.iter().any(|product| {
            product.definition == unit.definition
                && product
                    .capabilities
                    .as_ref()
                    .is_some_and(|caps| caps.contains(&Capability::GroundCombat))
        })
    {
        if input.committed_work_continuity {
            fact.binding_current = false;
            return D::HistoricalBinding;
        }
        return D::CapabilityUnverified;
    }
    let Some(region) = mission.assembly.filter(|region| region.valid()) else {
        return D::Assigned;
    };

    // Assignment can precede a revised mission. Credit an assembly observation
    // only during the current mission and after the scoped transfer reset.
    let earliest_arrival = handoff.max(mission.issued_at);
    fact.assembly = input.prior_arrival.filter(|arrival| {
        arrival.scope == scope
            && arrival.region == region
            && handoff < arrival.tick
            && earliest_arrival <= arrival.tick
            && arrival.tick <= now
            && region.contains(arrival.position)
    });
    if fact.assembly.is_none() && handoff < now && region.contains(unit.position) {
        fact.assembly = Some(DeliveryAssembly {
            scope,
            tick: now,
            region,
            position: unit.position,
        });
    }
    let Some(assembly) = fact.assembly else {
        if handoff < now && unit.position.finite() {
            fact.arrival = DeliveryArrival::Outside;
        }
        return D::Assigned;
    };

    fact.arrival = if assembly.tick < fact.deadline {
        DeliveryArrival::OnTime
    } else {
        DeliveryArrival::Late
    };
    fact.ready_for_request = !fact.deadline_elapsed && fact.arrival == DeliveryArrival::OnTime;
    fact.contribution = contribution(input, mission, assembly, handoff);
    D::Arrived
}

fn contribution(
    input: &CapabilityDeliveryInput<'_>,
    mission: DeliveryMission,
    assembly: DeliveryAssembly,
    handoff: Tick,
) -> Option<DeliveryContribution> {
    let effect = input.native_effect?;
    if effect.source != assembly.scope.unit
        || effect.tick != input.snapshot.tick
        || effect.tick <= handoff
        || effect.tick <= assembly.tick
    {
        return None;
    }
    let objective = mission.objective.filter(|region| region.valid())?;
    let pressure = input.snapshot.contacts.iter().find(|contact| {
        contact.id == effect.target
            && contact.current()
            && contact.identity.is_some()
            && contact.age_seconds == 0.
            && objective.contains(contact.position)
    })?;
    Some(DeliveryContribution {
        native: effect,
        pressure: pressure.clone(),
        objective,
    })
}

#[cfg(test)]
#[path = "capability_delivery_facts_tests.rs"]
mod tests;
