//! Bounded V1 allocation over one coherent actor observation. No roster/IDs,
//! native commands or runtime feature switches are changed by this module.
use super::reserve_delivery_types::*;
use crate::UnitId;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

fn error(reason: DeliveryReason) -> DeliveryError {
    DeliveryError(reason)
}
fn nonnegative(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}
fn add(a: f64, b: f64) -> Result<f64, DeliveryError> {
    let sum = a + b;
    if sum.is_finite() {
        Ok(sum)
    } else {
        Err(error(DeliveryReason::CounterOverflow))
    }
}
fn validate_value(value: &Fact<f64>) -> Result<(), DeliveryError> {
    value.validate()?;
    if value.known().is_some_and(|v| !nonnegative(*v)) {
        return Err(error(DeliveryReason::SourceValueInvalid));
    }
    Ok(())
}

pub fn plan_batches(
    demands: &[DemandView],
    candidates: &[QualifiedCandidate],
    holdback: &HoldbackView,
) -> Result<AllocationPlan, DeliveryError> {
    validate_value(&holdback.protected_value)?;
    let mut free = BTreeMap::new();
    for reserve in &holdback.free_reserve {
        validate_value(&reserve.value)?;
        if reserve.unit.0 == 0 || free.insert(reserve.unit, &reserve.value).is_some() {
            return Err(error(DeliveryReason::ConfigurationInvalid));
        }
    }
    let mut defenses = BTreeSet::new();
    let mut computed_h = Some(0.0);
    for defense in &holdback.defenses {
        defense.binding.validate()?;
        validate_value(&defense.base)?;
        if defense.binding.kind != RecipientKind::Defend
            || !defense.binding.live()
            || defense.binding.side != holdback.side
            || defense.binding.observed_at != holdback.observed_at
            || !defenses.insert((defense.binding.recipient, defense.binding.mission))
        {
            return Err(error(DeliveryReason::StalePlan));
        }
        match &defense.base {
            Fact::Known(value) => {
                if *value < 0.25 * defense.binding.desired_value {
                    return Err(error(DeliveryReason::ConfigurationInvalid));
                }
                if let Some(sum) = computed_h {
                    computed_h = Some(add(sum, *value)?);
                }
            }
            Fact::Unknown(_) => computed_h = None,
        }
    }
    match (&holdback.protected_value, computed_h) {
        (Fact::Known(actual), Some(expected)) if (*actual - expected).abs() <= VALUE_DUST => (),
        (Fact::Unknown(_), None) => (),
        _ => return Err(error(DeliveryReason::ConfigurationInvalid)),
    }
    let mut recipients = BTreeMap::new();
    let mut mission_ids = BTreeSet::new();
    for demand in demands {
        demand.binding.validate()?;
        validate_value(&demand.joined_value)?;
        validate_value(&demand.observed_gap)?;
        validate_value(&demand.effective_demand)?;
        if !nonnegative(demand.pending_value)
            || demand.first_unmet > holdback.observed_at
            || demand.binding.side != holdback.side
            || demand.binding.observed_at != holdback.observed_at
            || recipients
                .insert(demand.binding.recipient, demand)
                .is_some()
            || !mission_ids.insert(demand.binding.mission)
            || demand.eligible_members.windows(2).any(|w| w[0] >= w[1])
            || demand
                .eligible_members
                .iter()
                .any(|u| !demand.binding.assigned.contains(u))
        {
            return Err(error(DeliveryReason::StalePlan));
        }
        match (
            &demand.joined_value,
            &demand.observed_gap,
            &demand.effective_demand,
        ) {
            (Fact::Known(joined), Fact::Known(gap), Fact::Known(effective)) => {
                let expected_gap = (demand.binding.desired_value - joined).max(0.0);
                let expected_effective = (expected_gap - demand.pending_value).max(0.0);
                if (gap - expected_gap).abs() > VALUE_DUST
                    || (effective - expected_effective).abs() > VALUE_DUST
                {
                    return Err(error(DeliveryReason::ConfigurationInvalid));
                }
            }
            (Fact::Unknown(_), Fact::Unknown(_), Fact::Unknown(_)) => (),
            _ => return Err(error(DeliveryReason::ConfigurationInvalid)),
        }
    }
    let mut pairs = BTreeSet::new();
    let mut source: BTreeMap<UnitId, &QualifiedCandidate> = BTreeMap::new();
    for candidate in candidates {
        candidate.validate()?;
        let demand = recipients
            .get(&candidate.recipient.recipient)
            .ok_or(error(DeliveryReason::StalePlan))?;
        if candidate.recipient != demand.binding
            || !pairs.insert((candidate.unit, candidate.recipient.recipient))
            || candidate.recipient.assigned.contains(&candidate.unit)
            || free.get(&candidate.unit).copied() != Some(&Fact::Known(candidate.value))
        {
            return Err(error(DeliveryReason::StalePlan));
        }
        if let Some(previous) = source.insert(candidate.unit, candidate) {
            if previous.value != candidate.value || previous.source_token != candidate.source_token
            {
                return Err(error(DeliveryReason::StalePlan));
            }
        }
    }
    let mut ordered: Vec<_> = demands.iter().collect();
    ordered.sort_by_key(|d| {
        (
            d.binding.kind != RecipientKind::Defend,
            Reverse(d.binding.priority),
            d.first_unmet,
            d.binding.recipient,
            d.binding.mission,
        )
    });
    let mut taken = BTreeSet::new();
    let mut result = AllocationPlan {
        observed_at: holdback.observed_at,
        side: holdback.side,
        batches: vec![],
        deferred: vec![],
    };
    for demand in ordered {
        let mut reasons = Vec::new();
        if !demand.binding.live() {
            reasons.push(DeliveryReason::MissionTerminal);
        }
        if demand.batch_open {
            reasons.push(DeliveryReason::OpenBatch);
        }
        if demand.paused {
            reasons.push(DeliveryReason::DeliveryPaused);
        }
        let effective = match demand.effective_demand {
            Fact::Known(value) => value,
            Fact::Unknown(_) => {
                reasons.push(DeliveryReason::JoinedValueUnknown);
                0.0
            }
        };
        let mut available: Vec<_> = candidates
            .iter()
            .filter(|c| {
                c.recipient.recipient == demand.binding.recipient && !taken.contains(&c.unit)
            })
            .collect();
        let minimum = available.iter().map(|c| c.value).min_by(f64::total_cmp);
        if effective <= VALUE_DUST || minimum.is_some_and(|v| effective < 0.5 * v) {
            reasons.push(DeliveryReason::MinimumGap);
        }
        if available.is_empty() {
            reasons.push(DeliveryReason::NoQualifiedRoute);
        }
        let raid = demand.binding.kind == RecipientKind::Raid;
        let mut free_total = Some(0.0);
        for (unit, value) in &free {
            if taken.contains(unit) {
                continue;
            }
            match value {
                Fact::Known(value) => {
                    if let Some(sum) = free_total {
                        free_total = Some(add(sum, *value)?);
                    }
                }
                Fact::Unknown(_) => free_total = None,
            }
        }
        if raid && holdback.protected_value.known().is_none() {
            reasons.push(DeliveryReason::ProtectedThreatUnknown);
        }
        if raid && free_total.is_none() {
            reasons.push(DeliveryReason::SourceValueUnknown);
        }
        if !reasons.is_empty() {
            reasons.sort_unstable();
            reasons.dedup();
            result.deferred.push(DeferredDemand {
                binding: demand.binding.clone(),
                reasons,
            });
            continue;
        }
        let cap = effective * 2.0;
        if !cap.is_finite() {
            return Err(error(DeliveryReason::CounterOverflow));
        }
        let h = holdback.protected_value.known().copied().unwrap_or(0.0);
        let mut selected = vec![];
        let mut credited = 0.0;
        let mut holdback_blocked = false;
        while selected.len() < MAX_BATCH_UNITS && credited + VALUE_DUST < effective {
            let residual = effective - credited;
            available.sort_by(|a, b| {
                let a_meets = a.value >= residual;
                let b_meets = b.value >= residual;
                b_meets
                    .cmp(&a_meets)
                    .then_with(|| {
                        if a_meets {
                            a.value.total_cmp(&b.value)
                        } else {
                            b.value.total_cmp(&a.value)
                        }
                    })
                    .then_with(|| a.eta_ticks.cmp(&b.eta_ticks))
                    .then_with(|| a.unit.cmp(&b.unit))
            });
            let mut choice = None;
            for (index, candidate) in available.iter().enumerate() {
                let next = add(credited, candidate.value)?;
                if next > cap {
                    continue;
                }
                if raid && free_total.unwrap_or(0.0) - next < h {
                    holdback_blocked = true;
                    continue;
                }
                choice = Some(index);
                break;
            }
            let Some(index) = choice else {
                break;
            };
            let candidate = available.remove(index);
            credited = add(credited, candidate.value)?;
            taken.insert(candidate.unit);
            selected.push(candidate.clone());
        }
        if selected.is_empty() {
            result.deferred.push(DeferredDemand {
                binding: demand.binding.clone(),
                reasons: vec![if holdback_blocked {
                    DeliveryReason::ProtectedHoldback
                } else {
                    DeliveryReason::IndivisibleValueCap
                }],
            });
        } else {
            result.batches.push(PlannedBatch {
                binding: demand.binding.clone(),
                initial_effective_demand: effective,
                candidates: selected,
                credited_value: credited,
            });
        }
    }
    Ok(result)
}
