//! Opt-in current adapter intake -> legal candidate -> explicitly authorized parent response.
//! No World dependency, automatic parent decision, goal rewrite, budget executor or safety claim.
use crate::armed_refuge::*;
use crate::armed_refuge_adapter::{
    MAX_ROUTE_QUERIES_PER_ASSESSMENT, RefugeRouteEvidence, RouteBudgetReport,
    measure_site_route_budgeted,
};
use crate::static_blockers::InventoryKind;
use crate::team::rescue_evidence::CapturedRescueEvidence;
use crate::team::rescue_parent::{
    OriginalObjective, ParentDecision, ParentResponse, revised_order,
};
use crate::*;
use std::collections::BTreeSet;

/// Matches the current OWN adapter's finite assertion limit; every new step needs actual fresh input.
pub const MAX_REFUGE_READINESS_TICKS: u64 = 30;

#[derive(Clone, Debug)]
pub struct RefugeIntake {
    pub(crate) table: ArmedDefinitionTable,
    sites: Vec<RefugeSite>,
    pub(crate) readiness: Vec<ReadinessFact>,
    observed_at: Tick,
    side: u8,
    map_size: Point2,
    expires: Tick,
    spacing: f32,
    budget: usize,
    settled:bool,
}
impl RefugeIntake {
    /// Construct static-support candidate geometry from current owned facts. A
    /// candidate is only a proposal; the existing route/readiness/parent gates
    /// still apply and the original whole-cohort success goal is retained.
    #[allow(clippy::too_many_arguments)]
    pub fn from_owned_support(
        snapshot: &ActorSnapshot,
        table: &ArmedDefinitionTable,
        cohort: &[UnitId],
        readiness: &[ReadinessFact],
        spacing: f32,
        validity_ticks: u64,
        budget: usize,
    ) -> Result<Self, CoreError> {
        Self::generated(
            snapshot,
            table,
            cohort,
            readiness,
            spacing,
            validity_ticks,
            budget,
            false,
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn from_owned_support_settled(
        snapshot: &ActorSnapshot,
        table: &ArmedDefinitionTable,
        cohort: &[UnitId],
        readiness: &[ReadinessFact],
        spacing: f32,
        validity_ticks: u64,
        budget: usize,
    ) -> Result<Self, CoreError> {
        Self::generated(
            snapshot,
            table,
            cohort,
            readiness,
            spacing.max(crate::brains::orderly_withdrawal::settlement_spacing(
                snapshot,
            )),
            validity_ticks,
            budget,
            true,
        )
    }
    #[allow(clippy::too_many_arguments)]
    fn generated(
        snapshot: &ActorSnapshot,
        table: &ArmedDefinitionTable,
        cohort: &[UnitId],
        readiness: &[ReadinessFact],
        spacing: f32,
        validity_ticks: u64,
        budget: usize,
        settled: bool,
    ) -> Result<Self, CoreError> {
        let mut intake = Self::from_adapter(
            snapshot,
            table,
            &[],
            readiness,
            spacing,
            validity_ticks,
            budget,
        )?;
        intake.settled=settled;
        if cohort.is_empty() || cohort.len() > 128 || snapshot.units.len() > 4096 {
            return Err(CoreError::InvalidInput);
        }
        let ids = cohort.iter().copied().collect::<BTreeSet<_>>();
        if ids.is_empty()
            || ids.len() != cohort.len()
            || ids.len() > 128
            || snapshot
                .units
                .iter()
                .map(|u| u.id)
                .collect::<BTreeSet<_>>()
                .len()
                != snapshot.units.len()
        {
            return Err(CoreError::InvalidInput);
        }
        let mut bodies = Vec::with_capacity(ids.len());
        for id in ids.iter().copied() {
            let unit = snapshot
                .own(id)
                .filter(|u| {
                    u.role == UnitRole::Combat && u.active && u.health > 0. && u.position.finite()
                })
                .ok_or(CoreError::InvalidInput)?;
            let radius = snapshot
                .profiles
                .get(&unit.definition)
                .map(|p| p.combat.radius)
                .filter(|r| r.is_finite() && *r > 0.)
                .ok_or(CoreError::InvalidInput)?;
            bodies.push((id, radius));
        }
        let max_radius = bodies.iter().map(|(_, r)| *r).fold(0., f32::max);
        let columns = (bodies.len() as f32).sqrt().ceil() as usize;
        let rows = bodies.len().div_ceil(columns);
        let stride = spacing.max(2. * max_radius) + 1.;
        let extent_x = (columns - 1) as f32 * stride / 2.;
        let extent_z = (rows - 1) as f32 * stride / 2.;
        let arrival_radius = if settled {
            crate::brains::refuge_formation::layout(
                snapshot,
                cohort,
                Point2::new(snapshot.map_size.x / 2., snapshot.map_size.z / 2.),
                spacing,
            )?
            .0
            .radius
        } else {
            (extent_x.hypot(extent_z) + max_radius + 1.).max(
                crate::brains::orderly_withdrawal::minimum_settlement_radius(
                    snapshot,
                    bodies.len(),
                    max_radius,
                ),
            )
        };
        if !arrival_radius.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        let mut supports = snapshot
            .units
            .iter()
            .filter(|u| {
                !ids.contains(&u.id)
                    && u.role == UnitRole::Structure
                    && u.active
                    && u.health.is_finite()
                    && u.health > 0.
                    && u.max_health.is_finite()
                    && u.health <= u.max_health
                    && u.speed == 0.
                    && u.position.finite()
            })
            .collect::<Vec<_>>();
        supports.sort_by_key(|u| u.id);
        let mut sites = vec![];
        // Eight fixed alternatives per support, at most 64 retained sites. The
        // finite pattern is not an exhaustive capacity or escape proof.
        for support in supports {
            let Some(footprint) = snapshot
                .profiles
                .get(&support.definition)
                .and_then(|p| p.combat.static_footprint)
                .filter(|f| f.valid())
            else {
                continue;
            };
            let Some(weapons) = table.definitions.get(&support.definition) else {
                continue;
            };
            let ready_range = weapons
                .iter()
                .filter(|w| {
                    readiness
                        .iter()
                        .filter(|r| {
                            r.unit == support.id
                                && r.definition == support.definition
                                && r.weapon == w.index
                                && r.ready
                                && r.observed_at == snapshot.tick
                                && r.expires.0 >= snapshot.tick.0.saturating_add(validity_ticks)
                        })
                        .count()
                        == 1
                })
                .map(|w| w.range)
                .fold(0., f32::max);
            let support_radius = snapshot
                .profiles
                .get(&support.definition)
                .map_or(8., |p| p.combat.radius.max(8.));
            if settled {
                if let Ok((arrival, named)) = crate::brains::refuge_formation::support_layout(
                    snapshot, cohort, support.id, spacing,
                )
                    && arrival.radius <= ready_range {
                        sites.push(RefugeSite {
                            support: support.id,
                            arrival,
                            entry: named[0].position,
                            stations: named
                                .into_iter()
                                .map(|p| RefugeStation {
                                    unit: p.unit,
                                    radius: p.radius,
                                    position: p.position,
                                })
                                .collect(),
                            route: RefugeRoute::Unknown,
                        });
                    }
                if sites.len() == 64 {
                    break;
                }
                continue;
            }
            let reservation = crate::brains::orderly_withdrawal::settlement_spacing(snapshot)
                .max(max_radius.max(8.) + support_radius + 8.);
            let offset = (footprint.conservative_corner_radius()
                + arrival_radius
                + if settled { 8. } else { 1. })
            .max(reservation + 1.);
            if offset + arrival_radius > ready_range {
                continue;
            }
            for (dx, dz) in [
                (0., 1.),
                (0., -1.),
                (-1., 0.),
                (1., 0.),
                (
                    -std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2,
                ),
                (
                    std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2,
                ),
                (
                    -std::f32::consts::FRAC_1_SQRT_2,
                    -std::f32::consts::FRAC_1_SQRT_2,
                ),
                (
                    std::f32::consts::FRAC_1_SQRT_2,
                    -std::f32::consts::FRAC_1_SQRT_2,
                ),
            ] {
                if sites.len() == 64 {
                    break;
                }
                let center = Point2::new(
                    support.position.x + dx * offset,
                    support.position.z + dz * offset,
                );
                if center.x - arrival_radius < 0.
                    || center.z - arrival_radius < 0.
                    || center.x + arrival_radius > snapshot.map_size.x
                    || center.z + arrival_radius > snapshot.map_size.z
                {
                    continue;
                }
                let stations = if settled {
                    crate::brains::refuge_formation::layout(snapshot, cohort, center, spacing)?
                        .1
                        .into_iter()
                        .map(|p| RefugeStation {
                            unit: p.unit,
                            radius: p.radius,
                            position: p.position,
                        })
                        .collect()
                } else {
                    bodies
                        .iter()
                        .enumerate()
                        .map(|(i, (unit, radius))| RefugeStation {
                            unit: *unit,
                            radius: *radius,
                            position: Point2::new(
                                center.x + (i % columns) as f32 * stride - extent_x,
                                center.z + (i / columns) as f32 * stride - extent_z,
                            ),
                        })
                        .collect()
                };
                sites.push(RefugeSite {
                    support: support.id,
                    arrival: Region {
                        center,
                        radius: arrival_radius,
                    },
                    entry: center,
                    stations,
                    route: RefugeRoute::Unknown,
                });
            }
            if sites.len() == 64 {
                break;
            }
        }
        intake.sites = sites;
        Ok(intake)
    }
    /// Validate bounded public template inputs before an adapter clones them or reads weapon state.
    pub fn validate_template(
        table: &ArmedDefinitionTable,
        sites: &[RefugeSite],
        spacing: f32,
        budget: usize,
    ) -> Result<(), CoreError> {
        if table.catalog_sha256.len() != 64
            || !table.catalog_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || table.definitions.len() > 4096
            || sites.len() > 64
            || !spacing.is_finite()
            || spacing < 0.
            || budget > MAX_ROUTE_QUERIES_PER_ASSESSMENT
            || table.definitions.iter().any(|(name, weapons)| {
                name.is_empty()
                    || name.len() > 128
                    || weapons.len() > 128
                    || weapons
                        .iter()
                        .any(|w| w.index >= 128 || !w.range.is_finite() || w.range <= 0.)
                    || weapons
                        .iter()
                        .map(|w| w.index)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != weapons.len()
            })
            || sites.iter().any(|s| {
                s.support.0 == 0
                    || !s.arrival.valid()
                    || !s.entry.finite()
                    || s.stations.len() > 128
                    || s.stations.iter().any(|p| {
                        p.unit.0 == 0
                            || !p.position.finite()
                            || !p.radius.is_finite()
                            || p.radius <= 0.
                    })
            })
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
    /// Readiness is supplied by an actual owned-data adapter; empty/missing facts mean unknown.
    /// Proposed route labels are ignored and replaced by fresh legal route work.
    #[allow(clippy::too_many_arguments)]
    pub fn from_adapter(
        snapshot: &ActorSnapshot,
        table: &ArmedDefinitionTable,
        sites: &[RefugeSite],
        readiness: &[ReadinessFact],
        spacing: f32,
        validity_ticks: u64,
        budget: usize,
    ) -> Result<Self, CoreError> {
        Self::validate_template(table, sites, spacing, budget)?;
        if validity_ticks == 0
            || validity_ticks > MAX_REFUGE_READINESS_TICKS
            || readiness.len() > 128
        {
            return Err(CoreError::InvalidInput);
        }
        let expires = Tick(
            snapshot
                .tick
                .0
                .checked_add(validity_ticks)
                .ok_or(CoreError::InvalidInput)?,
        );
        if readiness.iter().any(|r| {
            r.definition.len() > 128
                || r.weapon >= 128
                || r.observed_at != snapshot.tick
                || r.expires <= snapshot.tick
                || r.expires > Tick(snapshot.tick.0.saturating_add(MAX_REFUGE_READINESS_TICKS))
                || snapshot
                    .own(r.unit)
                    .is_none_or(|u| u.definition != r.definition || u.health <= 0.)
        }) || readiness
            .iter()
            .map(|r| (r.unit, r.weapon))
            .collect::<BTreeSet<_>>()
            .len()
            != readiness.len()
        {
            return Err(CoreError::InvalidInput);
        }
        let mut readiness = readiness.to_vec();
        readiness.sort_by_key(|r| (r.unit, r.weapon));
        let mut sites = sites.to_vec();
        for s in &mut sites {
            s.route = RefugeRoute::Unknown;
        }
        Ok(Self {
            table: table.clone(),
            sites,
            readiness,
            observed_at: snapshot.tick,
            side: snapshot.side,
            map_size: snapshot.map_size,
            expires,
            spacing,
            budget,
            settled:false,
        })
    }
    pub(crate) fn validate_at(&self, s: &ActorSnapshot) -> Result<(), CoreError> {
        if self.observed_at != s.tick
            || self.side != s.side
            || self.map_size != s.map_size
            || self.expires <= s.tick
        {
            Err(CoreError::InvalidInput)
        } else {
            Ok(())
        }
    }
    pub(crate) fn evaluate(
        &self,
        s: &ActorSnapshot,
        active: &MissionOrder,
        cohort: &[UnitId],
    ) -> Result<RefugeEvaluation, CoreError> {
        self.validate_at(s)?;
        if active.kind != MissionKind::Withdraw
            || !matches!(
                active.success,
                SuccessCondition::Reach { .. } | SuccessCondition::SettleFormation { .. }
            )
        {
            return Err(CoreError::UnsupportedConstraint);
        }
        let mut request = RefugeRequest {
            mission: active.key(),
            roster_revision: active.roster_revision,
            observed_at: s.tick,
            evidence_expires: self.expires.min(active.expires).min(active.deadline),
            withdrawing: cohort.to_vec(),
            sites: self.sites.clone(),
            spacing: self.spacing,
        };
        validate_request(s, &request).map_err(|_| CoreError::InvalidInput)?;
        // Extra assignment is opt-in proposal work before the FIRST named
        // destination. The shared public layout and all route functions stay
        // exact. Once accepted, retain that actual contract only on an already
        // legitimate same-arrival candidate; never rematch moving goals.
        let station_matching=if self.settled {
            use crate::brains::refuge_formation::{StationMatchingBudget,StationMatchingSiteReport,StationMatchingSummary};
            let mut work=StationMatchingBudget::default();
            work.capacity(16*1024+request.sites.len()*std::mem::size_of::<StationMatchingSiteReport>())
                .map_err(|_|CoreError::InvalidInput)?;
            work.charge(request.sites.len()+8).map_err(|_|CoreError::InvalidInput)?;
            let mut reports=Vec::with_capacity(request.sites.len());
            match &active.success {
                SuccessCondition::Reach{..}=>{
                    for site in &mut request.sites {
                        let(replacement,report)=crate::brains::refuge_formation::repair_site_current_occupants(s,site,self.spacing,&mut work);
                        if let Some(named)=replacement {
                            site.entry=named[0].position;
                            site.stations=named.into_iter().map(|p|RefugeStation{unit:p.unit,radius:p.radius,position:p.position}).collect();
                        }
                        reports.push(report);
                    }
                },
                SuccessCondition::SettleFormation{region,stations,..}=>{
                    if stations.is_empty()||stations.len()>128{return Err(CoreError::InvalidInput);}
                    let before=work.used();
                    // A <=128-entry copy of the actual accepted order, not
                    // clearance or an invented missing support. Current route,
                    // role, readiness and parent checks still run below.
                    work.charge(16*(request.sites.len()+1)*(stations.len()+1)).map_err(|_|CoreError::InvalidInput)?;
                    let mut index=None;let mut ambiguous=false;
                    for(i,site)in request.sites.iter().enumerate(){
                        if site.arrival==*region && site.stations.len()==stations.len()
                            && site.stations.iter().zip(stations).all(|(a,b)|a.unit==b.unit){
                            if index.is_some(){ambiguous=true;break;}index=Some(i);
                        }
                    }
                    if let Some(i)=index.filter(|_|!ambiguous){
                        let site=&mut request.sites[i];
                        site.entry=stations[0].position;
                        site.stations=stations.iter().map(|p|RefugeStation{unit:p.unit,radius:p.radius,position:p.position}).collect();
                        reports.push(StationMatchingSiteReport{support:site.support,status:"accepted_contract_retained",
                            changed_bindings:0,operations:work.used()-before,scratch_capacity_bytes:work.scratch_capacity_bytes(),reason:None});
                    }
                },
                _=>{},
            }
            Some(StationMatchingSummary{operations:work.used(),remaining_operations:work.remaining(),
                scratch_capacity_bytes:work.scratch_capacity_bytes(),sites:reports})
        }else{None};
        let blockers_known = s.known_static_blockers.as_ref().is_some_and(|i| {
            i.validate().is_ok() && i.map_size == s.map_size && i.kind() != InventoryKind::Unknown
        });
        let mut budget = self.budget;
        let mut routes = Vec::with_capacity(request.sites.len());
        let mut diagnostics=vec![];
        let mut local=crate::armed_refuge_adapter::RefugeLocalRouteBudget::default();
        let mut budget_report = RouteBudgetReport {
            budget: self.budget,
            ..Default::default()
        };
        for site in &mut request.sites {
            let evidence = if blockers_known {
                Some(if self.settled{
                    crate::armed_refuge_adapter::measure_settled_site_route_budgeted(s,active,site,&mut budget,&mut local)
                }else{measure_site_route_budgeted(s, active, site, &mut budget)})
            } else {
                None
            };
            site.route = evidence.as_ref().map_or(RefugeRoute::Unknown, |r| r.route);
            budget_report.deferred_sites +=
                usize::from(evidence.as_ref().is_some_and(|r| r.route_budget_deferred));
            if let Some(e)=&evidence{
                budget_report.local_candidate_paths+=e.local_candidate_paths;
                budget_report.local_segment_checks+=e.local_segment_checks;
                budget_report.local_deferred_sites+=usize::from(e.local_budget_deferred);
                budget_report.discovery_operations+=e.discovery_operations;
                budget_report.discovery_scratch_capacity_bytes=budget_report.discovery_scratch_capacity_bytes.max(e.discovery_scratch_capacity_bytes);
                diagnostics.push(e.diagnostic(site.support));
            }
            routes.push(evidence);
        }
        budget_report.queries = self.budget - budget;
        let assessment = assess_refuges(s, &self.table, &request, &self.readiness)
            .map_err(|_| CoreError::InvalidInput)?;
        let route = assessment.recommended.and_then(|i| routes[i].take());
        let decision = assessment.recommended.and_then(|i| {
            let proposed = ParentDecision::ReviseSameCohort {
                region: active.region,
                rally: request.sites[i].arrival.center,
            };
            revised_order(active, &proposed, s.tick)
                .ok()
                .map(|_| proposed)
        });
        Ok(RefugeEvaluation {
            table: self.table.clone(),
            readiness: self.readiness.clone(),
            request,
            assessment,
            route,
            budget: budget_report,
            route_diagnostics:diagnostics,
            station_matching,
            decision,
        })
    }
}

#[derive(Clone, Debug)]
pub struct RefugeEvaluation {
    pub(crate) table: ArmedDefinitionTable,
    pub(crate) readiness: Vec<ReadinessFact>,
    pub request: RefugeRequest,
    pub assessment: ArmedRefugeAssessment,
    pub route: Option<RefugeRouteEvidence>,
    pub budget: RouteBudgetReport,
    pub route_diagnostics:Vec<crate::armed_refuge_adapter::RefugeSiteRouteDiagnostic>,
    pub station_matching:Option<crate::brains::refuge_formation::StationMatchingSummary>,
    decision: Option<ParentDecision>,
}


impl RefugeEvaluation {
    #[cfg(test)]
    pub(crate) fn destination_fixture(
        request: RefugeRequest,
        assessment: ArmedRefugeAssessment,
    ) -> Self {
        Self {
            table: ArmedDefinitionTable {
                catalog_sha256: "a".repeat(64),
                definitions: Default::default(),
            },
            readiness: vec![],
            request,
            assessment,
            route: None,
            budget: Default::default(),
            route_diagnostics:vec![],
            station_matching:None,
            decision: None,
        }
    }
    /// Rebase only the same-region rally change after its actual exact parent ACK. The route's
    /// legal region/constraints and every physical observation remain unchanged; no search is repeated.
    pub(crate) fn acknowledge(
        &mut self,
        before: &MissionOrder,
        after: &MissionOrder,
        ack: &OrderAck,
    ) {
        let mut allowed = before.clone();
        allowed.revision = after.revision;
        allowed.rally = after.rally;
        if self.request.mission == before.key()
            && before.revision.checked_add(1) == Some(after.revision)
            && allowed == *after
            && ack.result == AckResult::Accepted
            && ack.proposed == after.key()
            && ack.active_revision == Some(after.revision)
        {
            self.request.mission = after.key();
            self.assessment.mission = after.key();
        }
    }
    pub(crate) fn proposal(
        &self,
        evidence: &CapturedRescueEvidence,
    ) -> Option<RefugeParentProposal> {
        let index = self.assessment.recommended?;
        if evidence.active().key() != self.request.mission
            || evidence.observed_at() != self.request.observed_at
        {
            return None;
        }
        Some(RefugeParentProposal {
            support: self.request.sites[index].support,
            evidence: evidence.clone(),
            decision: self.decision.clone()?,
        })
    }
}

/// The parent supplies these fields explicitly. No default or local rule accepts unknown losses.
pub struct RefugeAuthorization {
    pub authorization_id: AuthorizationId,
    pub directive_revision: u32,
    pub assessment_digest: u64,
    pub authorization_expires: Tick,
    pub review_tick: Tick,
    pub loss_budget: ResourceAmount,
}
pub struct RefugeParentProposal {
    pub support: UnitId,
    evidence: CapturedRescueEvidence,
    decision: ParentDecision,
}
impl RefugeParentProposal {
    pub fn evidence(&self) -> &CapturedRescueEvidence {
        &self.evidence
    }
    pub fn decision(&self) -> &ParentDecision {
        &self.decision
    }
    /// Produces a real response for existing bound post/intake/ledger/MissionBook handling.
    /// This is a proposal only; actual real-priced bot offers remain UnsupportedConstraint.
    pub fn response(&self, a: RefugeAuthorization) -> Result<ParentResponse, CoreError> {
        let e = &self.evidence;
        let order = e.active();
        let prices = e.assessment().source_prices.ok_or(CoreError::Missing)?;
        if a.authorization_id.0 == 0
            || a.directive_revision == 0
            || a.review_tick <= e.observed_at()
            || a.review_tick > a.authorization_expires
            || a.authorization_expires > e.expires()
            || !a.loss_budget.valid()
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(ParentResponse {
            authorization_id: a.authorization_id,
            directive_revision: a.directive_revision,
            assessment_digest: a.assessment_digest,
            parent: order.parent,
            mission: order.key(),
            roster_revision: order.roster_revision,
            cohort: e.cohort().to_vec(),
            mission_expires: order.expires,
            mission_deadline: order.deadline,
            evidence_observed_at: e.observed_at(),
            evidence_expires: e.expires(),
            authorization_expires: a.authorization_expires,
            review_tick: a.review_tick,
            decision: self.decision.clone(),
            objective: OriginalObjective {
                success: e.original().success.clone(),
                cohort_retained: true,
            },
            prices,
            loss_budget: a.loss_budget,
        })
    }
}

#[cfg(test)]
mod station_matching_phase_tests {
    use super::*;
    use std::collections::BTreeMap;
    fn fixture()->(ActorSnapshot,Vec<UnitId>,ArmedDefinitionTable,BotConfig){
        let v:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-roadmap-53-v1.json")).unwrap();
        let m:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-station-ownership-53-v1.json")).unwrap();
        (serde_json::from_value(v["snapshot"].clone()).unwrap(),serde_json::from_value(v["cohort"].clone()).unwrap(),
            ArmedDefinitionTable{catalog_sha256:"5d9cd6db075042f033839e21b1f44f7410297ce3c37f7b79eea6d43aff489040".into(),
                definitions:BTreeMap::from([("armhlt".into(),vec![DefinitionWeapon{index:0,range:620.}])])},
            serde_json::from_value(m["config"].clone()).unwrap())
    }
    fn intake(s:&ActorSnapshot,ids:&[UnitId],table:&ArmedDefinitionTable)->RefugeIntake{
        let readiness=s.units.iter().filter(|u|u.role==UnitRole::Structure).map(|u|ReadinessFact{
            unit:u.id,definition:u.definition.clone(),weapon:0,observed_at:s.tick,
            expires:Tick(s.tick.0+30),ready:true}).collect::<Vec<_>>();
        RefugeIntake::from_owned_support_settled(s,table,ids,&readiness,96.,30,256).unwrap()
    }
    fn accepted()->(ActorSnapshot,Vec<UnitId>,ArmedDefinitionTable,MissionOrder){
        let(s,ids,table,config)=fixture();let i=intake(&s,&ids,&table);
        let mut bot=HierarchyBot::new(config).unwrap();bot.enable_refuge_settlement_destinations(Default::default(),true).unwrap();
        bot.step_with_refuge(&s,&AdapterFeedback::default(),&i).unwrap();
        let goal=bot.mission().unwrap().clone();assert!(matches!(goal.success,SuccessCondition::SettleFormation{..}));
        (s,ids,table,goal)
    }
    fn later_pose(s:&mut ActorSnapshot,ids:&[UnitId]){
        // Explicit supplied later-pose/current-readiness premises, not a native
        // replay or invented ACK. The actual accepted goal above is source-made.
        s.tick=Tick(30);
        for(i,id)in ids.iter().enumerate(){s.units.iter_mut().find(|u|u.id==*id).unwrap().position=
            Point2::new(2350.+(i%8)as f32*70.,160.+(i/8)as f32*170.);}
    }
    #[test]
    fn current_occupant_accepted_goal_does_not_revert_when_original_cells_become_clear(){
        let(mut s,ids,table,goal)=accepted();later_pose(&mut s,&ids);
        let SuccessCondition::SettleFormation{region,stations,..}=&goal.success else{unreachable!()};
        let i=intake(&s,&ids,&table);
        let old=i.sites.iter().find(|site|site.arrival==*region).unwrap();
        assert!(old.stations.iter().zip(stations).any(|(a,b)|a.position!=b.position),"meaningful old-binding reversion control");
        let before=goal.clone();let e=i.evaluate(&s,&goal,&ids).unwrap();
        let retained=e.request.sites.iter().find(|site|site.arrival==*region).unwrap();
        assert!(retained.stations.iter().zip(stations).all(|(a,b)|a.unit==b.unit&&a.position==b.position&&a.radius==b.radius));
        let summary=e.station_matching.unwrap();assert_eq!(summary.sites.len(),1);
        assert_eq!(summary.sites[0].status,"accepted_contract_retained");assert_eq!(goal,before);
    }
    #[test]
    fn current_occupant_retention_cannot_manufacture_a_missing_accepted_support_candidate(){
        let(mut s,ids,table,goal)=accepted();later_pose(&mut s,&ids);
        let SuccessCondition::SettleFormation{region,..}=&goal.success else{unreachable!()};
        let mut i=intake(&s,&ids,&table);i.sites.retain(|site|site.arrival!=*region);let count=i.sites.len();
        let e=i.evaluate(&s,&goal,&ids).unwrap();assert_eq!(e.request.sites.len(),count);
        assert!(!e.request.sites.iter().any(|site|site.arrival==*region));
        assert!(e.station_matching.unwrap().sites.is_empty());
    }
}
