//! Deterministic Operations reserve allocation (ACH-1099).
//!
//! A pure function over caller-prequalified (unit, recipient) pairs. It never
//! queries a map, infers hidden data or invents combat power; `value` and
//! `eta_seconds` are facts the caller supplies. Units are indivisible, so the
//! last unit given to a request may overshoot its shortfall; the caller derives
//! any residual shortfall from the returned credited values and never drops an
//! unfulfilled request.
use crate::{CoreError, MissionKey, PlatoonId, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveRequest {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    /// Higher priority is served first.
    pub priority: u8,
    pub issued: Tick,
    pub shortfall: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveCandidate {
    pub unit: UnitId,
    pub platoon: PlatoonId,
    pub value: f64,
    pub eta_seconds: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveAllocation {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub unit: UnitId,
    pub credited_value: f64,
}

/// Allocates each unit to at most one request.
///
/// Errors (checked in this order, with no partial result): `InvalidInput` for
/// zero ids or nonpositive/nonfinite numbers; `Duplicate` for repeated request
/// platoons or mission keys and repeated candidate (unit, platoon) pairs;
/// `Missing` for a candidate whose platoon has no request; `ConflictingRevision`
/// when one unit carries different values under different recipients.
///
/// Requests are served by descending priority, then ascending issued tick,
/// platoon and mission. Within a request its candidates are taken by ascending
/// ETA, then unit id, skipping units already allocated, until the credited
/// value meets or exceeds the shortfall.
pub fn allocate_reserves(
    requests: &[ReserveRequest],
    candidates: &[ReserveCandidate],
) -> Result<Vec<ReserveAllocation>, CoreError> {
    validate_numbers(requests, candidates)?;
    validate_identity(requests, candidates)?;

    let mut ordered: Vec<&ReserveRequest> = requests.iter().collect();
    ordered.sort_by_key(|r| (Reverse(r.priority), r.issued, r.platoon, r.mission));

    let mut by_platoon: BTreeMap<PlatoonId, Vec<&ReserveCandidate>> = BTreeMap::new();
    for candidate in candidates {
        by_platoon
            .entry(candidate.platoon)
            .or_default()
            .push(candidate);
    }
    for list in by_platoon.values_mut() {
        list.sort_by(|a, b| {
            a.eta_seconds
                .total_cmp(&b.eta_seconds)
                .then_with(|| a.unit.cmp(&b.unit))
        });
    }

    let mut taken = BTreeSet::new();
    let mut output = Vec::new();
    for request in ordered {
        let Some(list) = by_platoon.get(&request.platoon) else {
            continue;
        };
        let mut credited = 0.0_f64;
        for candidate in list {
            if credited >= request.shortfall {
                break;
            }
            if !taken.insert(candidate.unit) {
                continue;
            }
            credited += candidate.value;
            output.push(ReserveAllocation {
                platoon: request.platoon,
                mission: request.mission,
                unit: candidate.unit,
                credited_value: candidate.value,
            });
        }
    }
    Ok(output)
}

fn validate_numbers(
    requests: &[ReserveRequest],
    candidates: &[ReserveCandidate],
) -> Result<(), CoreError> {
    let positive = |value: f64| value.is_finite() && value > 0.0;
    for request in requests {
        if request.platoon.0 == 0
            || request.mission.id.0 == 0
            || request.mission.revision == 0
            || !positive(request.shortfall)
        {
            return Err(CoreError::InvalidInput);
        }
    }
    for candidate in candidates {
        if candidate.unit.0 == 0
            || candidate.platoon.0 == 0
            || !positive(candidate.value)
            || !candidate.eta_seconds.is_finite()
            || candidate.eta_seconds.is_sign_negative()
        {
            return Err(CoreError::InvalidInput);
        }
    }
    Ok(())
}

fn validate_identity(
    requests: &[ReserveRequest],
    candidates: &[ReserveCandidate],
) -> Result<(), CoreError> {
    let mut platoons = BTreeSet::new();
    let mut missions = BTreeSet::new();
    for request in requests {
        if !platoons.insert(request.platoon) || !missions.insert(request.mission) {
            return Err(CoreError::Duplicate);
        }
    }
    let mut pairs = BTreeSet::new();
    for candidate in candidates {
        if !pairs.insert((candidate.unit, candidate.platoon)) {
            return Err(CoreError::Duplicate);
        }
    }
    if candidates.iter().any(|c| !platoons.contains(&c.platoon)) {
        return Err(CoreError::Missing);
    }
    let mut values: BTreeMap<UnitId, f64> = BTreeMap::new();
    for candidate in candidates {
        if *values.entry(candidate.unit).or_insert(candidate.value) != candidate.value {
            return Err(CoreError::ConflictingRevision);
        }
    }
    Ok(())
}
