//! Opt-in deterministic Operations salvage policy over actual actor-legal capture.
//! Nominal travel and replacement prices are screening facts, never calibrated
//! survival probabilities or incremental expected-loss estimates. Every release
//! relies on an explicit named parent priority and unknown-risk consent.
use super::{
    RescueGroupOrder,
    rescue::{Escape, LossRisk, LossValue, UnknownFact},
    rescue_evidence::CapturedRescueEvidence,
    rescue_parent::{OriginalObjective, ParentDecision, ParentResponse, UnknownRiskConsent},
};
use crate::{brains::orderly_withdrawal::WithdrawalRole, *};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnknownFallback {
    RetainOriginal,
    ReleaseNamedWithConsent,
}

/// Deliberate mission-value choice, NOT an energy/metal conversion or a claim
/// that nominal unit totals prove incremental loss dominance.
#[derive(Clone, Debug)]
pub struct NamedSalvagePriority {
    pub maximum_abandoned: ResourceAmount,
    pub minimum_salvaged: ResourceAmount,
    pub justification: String,
}
#[derive(Clone, Debug)]
pub struct RescuePolicyDelegation {
    pub source: PlatoonId,
    pub authorization: AuthorizationId,
    pub parent: ControllerId,
    pub released: Vec<UnitId>,
    pub abandoned_protected: Vec<UnitId>,
    pub child: RescueGroupOrder,
    pub residual: RescueGroupOrder,
    pub valid_until: Tick,
    pub review_after_ticks: u64,
    pub operations_interval: u64,
    pub fallback: UnknownFallback,
    pub priority: NamedSalvagePriority,
    pub unknown_consent: Option<UnknownRiskConsent>,
}
pub fn all_unknown_risk_consent() -> UnknownRiskConsent {
    use UnknownFact::*;
    UnknownRiskConsent {
        accepted_unknown: vec![
            PursuerForce,
            PursuerPosition,
            PathSafety,
            DestinationSupport,
            SupportArrival,
            EscapeBounds,
            LossRisk,
            LossValue,
        ],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum RescuePolicyDecision {
    RetainEscort,
    Pending,
    ReleaseNamed,
    RetainUnresolved,
}
#[derive(Clone, Debug, Serialize)]
pub struct RescueMobilityFact {
    pub unit: UnitId,
    pub active: bool,
    pub health_fraction: f32,
    pub maximum_speed: Option<f32>,
    /// Optimistic straight-line bound only. No turn, acceleration, obstacle,
    /// enemy or formation delay is inferred from this value.
    pub minimum_arrival_ticks: Option<u64>,
    pub public_route_length: Option<f64>,
    pub nominal_route_ticks: Option<u64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct RescuePolicyAssessment {
    pub observed_at: Tick,
    pub mission: MissionKey,
    pub protected_value: ResourceAmount,
    pub released_value: ResourceAmount,
    pub full_original_value: ResourceAmount,
    pub source_prices_complete: bool,
    pub original_deadline_impossible: bool,
    pub protected_stalled: bool,
    pub survivor_route_screen_passed: bool,
    pub unknown_current_contacts: usize,
    pub mobility: Vec<RescueMobilityFact>,
    pub continue_escape: Escape,
    pub release_escape: Escape,
    pub loss_risk: LossRisk,
    pub loss_value: LossValue,
    pub unknown: Vec<UnknownFact>,
}
#[derive(Clone, Debug)]
pub struct RescuePolicyEvaluation {
    pub assessment: RescuePolicyAssessment,
    pub decision: RescuePolicyDecision,
    pub latest_review_tick: Tick,
    pub reason: String,
    pub response: Option<ParentResponse>,
}
pub struct RescueOperationsParent {
    delegation: RescuePolicyDelegation,
    bound: Option<(
        MissionOrder,
        Vec<super::rescue_authority::RescueUnitBinding>,
    )>,
    last: Option<Tick>,
    review: Option<Tick>,
    progress: BTreeMap<UnitId, (Point2, Tick)>,
    finished: bool,
}
impl RescueOperationsParent {
    pub fn new(delegation: RescuePolicyDelegation) -> Result<Self, CoreError> {
        let d = &delegation;
        if d.source.0 == 0
            || d.parent.0 == 0
            || d.authorization.0 == 0
            || d.valid_until.0 == 0
            || !(1..=300).contains(&d.review_after_ticks)
            || !(1..=150).contains(&d.operations_interval)
            || !d.review_after_ticks.is_multiple_of(d.operations_interval)
            || d.released.is_empty()
            || d.released.len() > 8
            || d.abandoned_protected.is_empty()
            || d.abandoned_protected.len() > 128
            || d.released
                .iter()
                .chain(&d.abandoned_protected)
                .any(|u| u.0 == 0)
            || !d.released.windows(2).all(|w| w[0] < w[1])
            || !d.abandoned_protected.windows(2).all(|w| w[0] < w[1])
            || d.released.iter().any(|u| d.abandoned_protected.contains(u))
            || d.child.platoon.0 == 0
            || d.residual.platoon.0 == 0
            || d.child.platoon == d.residual.platoon
            || [d.child.platoon, d.residual.platoon].contains(&d.source)
            || !d.priority.maximum_abandoned.valid()
            || !d.priority.minimum_salvaged.valid()
            || d.priority.justification.trim().is_empty()
            || d.priority.justification.len() > 512
            || [d.child, d.residual].iter().any(|g| {
                !g.arrival.valid()
                    || g.arrival.radius <= 0.
                    || g.deadline >= g.expires
                    || g.expires > d.valid_until
            })
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            delegation,
            bound: None,
            last: None,
            review: None,
            progress: BTreeMap::new(),
            finished: false,
        })
    }
    pub fn delegation(&self) -> &RescuePolicyDelegation {
        &self.delegation
    }
    pub fn is_finished(&self) -> bool {
        self.finished
    }
    /// A lost/incomplete current capture grants no revised names or authority.
    /// Retire this delegated review; the original legal mission remains owned.
    pub fn retire_unresolved(&mut self) {
        self.finished = true;
    }
    /// Exactly one full current observation consumed at each eligible cadence.
    /// Healthy retention reports the next cadence. Once an escalation opens
    /// its fixed review, newly arriving uncertain evidence never moves it.
    pub fn evaluate(
        &mut self,
        e: &CapturedRescueEvidence,
    ) -> Result<Option<RescuePolicyEvaluation>, CoreError> {
        let now = e.observed_at();
        let d = &self.delegation;
        let o = e.active();
        if self.finished
            || self
                .last
                .is_some_and(|t| now <= t || now.0 < t.0.saturating_add(d.operations_interval))
        {
            return Ok(None);
        }
        if now >= e.expires() || now >= d.valid_until {
            self.finished = true;
            return Ok(None);
        }
        if o.parent != d.parent
            || o.kind != MissionKind::Withdraw
            || e.cohort().iter().any(|b| b.platoon != Some(d.source))
        {
            return Err(CoreError::AuthorityViolation);
        }
        let SuccessCondition::Reach { region: arrival } = o.success else {
            return Err(CoreError::UnsupportedConstraint);
        };
        if d.residual.arrival != arrival || d.valid_until > o.deadline.min(o.expires) {
            return Err(CoreError::AuthorityViolation);
        }
        match &self.bound {
            Some((order, cohort)) if order != o || cohort != e.cohort() => {
                return Err(CoreError::AuthorityViolation);
            }
            None => self.bound = Some((o.clone(), e.cohort().to_vec())),
            _ => {}
        }
        let protected = e
            .withdrawal_report()
            .roles
            .iter()
            .filter(|(_, r)| **r == WithdrawalRole::Protected)
            .map(|(u, _)| *u)
            .collect::<Vec<_>>();
        if protected != d.abandoned_protected
            || d.released
                .iter()
                .any(|u| !e.cohort().iter().any(|b| b.unit == *u))
        {
            return Err(CoreError::AuthorityViolation);
        }
        self.last = Some(now);
        let s = e.legal_snapshot();
        let prices = e.assessment().source_prices;
        let sum = |ids: &[UnitId]| {
            prices
                .as_ref()
                .map(|p| {
                    p.iter()
                        .filter(|(u, _)| ids.contains(u))
                        .fold(ResourceAmount::default(), |v, (_, p)| v.plus(*p))
                })
                .unwrap_or_default()
        };
        let all = e.cohort().iter().map(|b| b.unit).collect::<Vec<_>>();
        let protected_value = sum(&protected);
        let released_value = sum(&d.released);
        let full_original_value = sum(&all);
        let remaining = o.deadline.0.saturating_sub(now.0);
        let mut mobility = Vec::new();
        let mut impossible = false;
        let mut stalled = false;
        let mut routed = true;
        for id in &all {
            let u = s.own(*id).ok_or(CoreError::Missing)?;
            let profile = s.profiles.get(&u.definition);
            let speed = profile.map(|p| p.speed);
            let destination = if d.released.contains(id) {
                d.child.arrival
            } else {
                arrival
            };
            let distance = (u.position.distance(destination.center) - destination.radius).max(0.);
            let ticks = speed.and_then(|v| optimistic_ticks(distance, v));
            let (route_length, nominal) = if d.released.contains(id) {
                public_route(s, *id, destination)
            } else {
                (None, None)
            };
            if protected.contains(id) {
                let straight = (u.position.distance(arrival.center) - arrival.radius).max(0.);
                impossible |= speed.is_some_and(|v| {
                    v == 0. && straight > 0.
                        || optimistic_ticks(straight, v).is_some_and(|t| t > remaining)
                });
                let (point, at) = self.progress.entry(*id).or_insert((u.position, now));
                if u.position.distance(*point) >= 12. {
                    *point = u.position;
                    *at = now;
                }
                stalled |= straight > 0. && now.0.saturating_sub(at.0) >= 90;
            }
            if d.released.contains(id) {
                routed &= u.active
                    && u.health > 0.
                    && speed.is_some_and(|v| v > 0.)
                    && nominal.is_some_and(|t| t < d.child.deadline.0.saturating_sub(now.0));
            }
            mobility.push(RescueMobilityFact {
                unit: *id,
                active: u.active,
                health_fraction: u.health / u.max_health,
                maximum_speed: speed,
                minimum_arrival_ticks: ticks,
                public_route_length: route_length,
                nominal_route_ticks: nominal,
            });
        }
        let unknown_current_contacts = s
            .current_contacts()
            .filter(|c| c.identity.is_none() || s.profile_for_contact(c).is_none())
            .count();
        let mut unknown = all_unknown_risk_consent().accepted_unknown;
        if prices.is_none() {
            unknown.push(UnknownFact::OwnProfile);
        }
        let assessment = RescuePolicyAssessment {
            observed_at: now,
            mission: o.key(),
            protected_value,
            released_value,
            full_original_value,
            source_prices_complete: prices.is_some(),
            original_deadline_impossible: impossible,
            protected_stalled: stalled,
            survivor_route_screen_passed: routed,
            unknown_current_contacts,
            mobility,
            continue_escape: if impossible {
                Escape::KnownBlocked
            } else {
                Escape::Unknown
            },
            release_escape: Escape::Unknown,
            loss_risk: LossRisk::Unknown,
            loss_value: LossValue::Unknown,
            unknown,
        };
        let value_authorized = prices.is_some()
            && d.priority.maximum_abandoned.covers(protected_value)
            && released_value.covers(d.priority.minimum_salvaged);
        let consent = d.unknown_consent.as_ref().is_some_and(|c| {
            assessment
                .unknown
                .iter()
                .all(|u| c.accepted_unknown.contains(u))
                && c.accepted_unknown.len() <= 9
                && c.accepted_unknown
                    .iter()
                    .enumerate()
                    .all(|(i, u)| !c.accepted_unknown[..i].contains(u))
        });
        let needs_rescue = impossible || stalled;
        let profile_unknown = !assessment.source_prices_complete;
        let protected_capability_unknown = protected
            .iter()
            .any(|id| s.own(*id).is_none_or(|u| !u.active));
        // Healthy retained escort stays under observation. Its cadence does
        // not consume or silently renew the single finite escalation window.
        let escalated = needs_rescue || profile_unknown || protected_capability_unknown;
        let group_authority_expired = now >= d.child.deadline.min(d.residual.deadline);
        let review = if escalated {
            let limit = d.valid_until.min(d.child.deadline).min(d.residual.deadline);
            let available = limit.0.saturating_sub(now.0).saturating_sub(1) / d.operations_interval;
            let steps = (d.review_after_ticks / d.operations_interval).min(available);
            *self
                .review
                .get_or_insert(Tick(now.0.saturating_add(steps * d.operations_interval)))
        } else {
            Tick(now.0.saturating_add(d.operations_interval)).min(d.valid_until)
        };
        let (decision, reason) = if group_authority_expired {
            self.finished = true;
            (
                RescuePolicyDecision::RetainUnresolved,
                "Named child/residual deadlines have expired; retain original legal orders without release",
            )
        } else if profile_unknown {
            if now < review {
                (
                    RescuePolicyDecision::Pending,
                    "Current own source profile or replacement price unknown; keep existing orders until the fixed review",
                )
            } else {
                self.finished = true;
                (
                    RescuePolicyDecision::RetainUnresolved,
                    "Finite review exhausted without complete current own profiles/prices; no release authority",
                )
            }
        } else if !needs_rescue && !protected_capability_unknown {
            (
                RescuePolicyDecision::RetainEscort,
                "No current original-deadline impossibility or protected stall established; retain escort and continue current assessment",
            )
        } else if !value_authorized || !consent {
            self.finished = true;
            (
                RescuePolicyDecision::RetainUnresolved,
                "Separate-resource salvage priority or explicit unknown consent unavailable",
            )
        } else if needs_rescue
            && !protected_capability_unknown
            && routed
            && unknown_current_contacts == 0
            && s.current_contacts().next().is_some()
        {
            self.finished = true;
            (
                RescuePolicyDecision::ReleaseNamed,
                "Original arrival impossible or protected progress stalled; routed named salvage explicitly prioritized",
            )
        } else if now < review {
            (
                RescuePolicyDecision::Pending,
                "Missing route facts or unidentified force; retain escort until the fixed parent review",
            )
        } else if routed && d.fallback == UnknownFallback::ReleaseNamedWithConsent {
            self.finished = true;
            (
                RescuePolicyDecision::ReleaseNamed,
                "Finite parent review reached; execute explicit named unknown-risk salvage fallback",
            )
        } else {
            self.finished = true;
            (
                RescuePolicyDecision::RetainUnresolved,
                "Finite review exhausted without supported authorized release; retain original legal orders",
            )
        };
        let response = if decision == RescuePolicyDecision::ReleaseNamed {
            Some(ParentResponse {
                authorization_id: d.authorization,
                directive_revision: 1,
                assessment_digest: e.content_digest(),
                parent: d.parent,
                mission: o.key(),
                roster_revision: o.roster_revision,
                cohort: e.cohort().to_vec(),
                mission_expires: o.expires,
                mission_deadline: o.deadline,
                evidence_observed_at: now,
                evidence_expires: e.expires(),
                authorization_expires: d.valid_until.min(e.expires()),
                review_tick: d.valid_until.min(e.expires()),
                decision: ParentDecision::Release {
                    released: d.released.clone(),
                    abandoned_protected: protected,
                    consent: d.unknown_consent.clone(),
                },
                objective: OriginalObjective {
                    success: o.success.clone(),
                    cohort_retained: true,
                },
                prices: prices.unwrap(),
                loss_budget: full_original_value,
            })
        } else {
            None
        };
        Ok(Some(RescuePolicyEvaluation {
            assessment,
            decision,
            latest_review_tick: review,
            reason: format!("{reason}; parent priority: {}", d.priority.justification),
            response,
        }))
    }
}

fn optimistic_ticks(distance: f32, speed: f32) -> Option<u64> {
    if distance <= 0. {
        Some(0)
    } else if speed > 0. {
        Some((f64::from(distance) / f64::from(speed) * 30.).ceil() as u64)
    } else {
        None
    }
}

/// Real public terrain/body route screening. Dynamic enemies, future wrecks,
/// acceleration, weapon gates and route safety remain unknown, never feasible.
fn public_route(s: &ActorSnapshot, id: UnitId, arrival: Region) -> (Option<f64>, Option<u64>) {
    use crate::static_footprint::*;
    let build = || -> Option<(f64, u64)> {
        let u = s.own(id)?;
        let p = s.profiles.get(&u.definition)?;
        if p.combat.radius <= 0. || p.speed <= 0. {
            return None;
        }
        let map = s.known_terrain.as_ref()?;
        let service = map.service().ok()?;
        let class = s.own_movement_classes.get(&id)?;
        let inventory = s.known_static_blockers.as_ref()?;
        let mut rectangles = vec![];
        let mut circles = vec![];
        for other in s
            .units
            .iter()
            .filter(|v| v.id != id && (v.role != UnitRole::Combat || !v.active))
        {
            let profile = s.profiles.get(&other.definition)?;
            if other.role == UnitRole::Structure
                || other.role == UnitRole::Factory
                || other.role == UnitRole::Builder && profile.speed == 0.
            {
                rectangles.push(body_rect(
                    other.position,
                    profile.combat.static_footprint?,
                    Orientation::UnionOfCardinals,
                    0.,
                )?);
            } else {
                circles.push(CircleBody {
                    center: other.position,
                    radius: profile.combat.radius,
                });
            }
        }
        let clear = |a, b| {
            evaluate_path_with_blockers(
                &[a, b],
                p.combat.radius,
                &rectangles,
                &circles,
                None,
                0,
                rectangles.len(),
                Some(PublicBlockerInput {
                    inventory,
                    class_known: true,
                }),
            )
            .admission_clear()
                == Some(true)
        };
        let route = service
            .route_with_constraints(
                class,
                u.position,
                arrival.center,
                p.combat.radius,
                &[],
                &[],
                clear,
            )
            .ok()?;
        // Nominal route duration is a heuristic, never an upper travel bound.
        let ticks = (route.length / f64::from(p.speed) * 30.).ceil() as u64;
        Some((route.length, ticks))
    };
    build().map_or((None, None), |(length, ticks)| (Some(length), Some(ticks)))
}
