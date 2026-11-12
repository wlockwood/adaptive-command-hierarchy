//! Bounded, default-off integration of actor-only construction risk.
use super::super::{
    ConstructionRiskObserver, ContinuationLease, ContinueReason, RiskAction, RiskConfig,
    RiskConstructor, RiskCover, RiskDecision, RiskEscape, RiskPoint, RiskProject, RiskThreat,
    WithdrawReason, decide_continuation,
};
use super::*;
use std::collections::VecDeque;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionRiskRecord {
    pub tick: Tick,
    pub job: JobId,
    pub builder: UnitId,
    pub action: String,
    pub progress: f64,
    pub remaining_seconds: Option<f64>,
    pub builder_health: f64,
    pub frame_health: Option<f64>,
    pub uncertain: bool,
    pub continue_damage_fraction: Option<f64>,
    pub unsuppressed_damage_fraction: Option<f64>,
    pub continue_loss: Option<f64>,
    pub withdraw_loss: Option<f64>,
    pub lease_started: Option<u64>,
    #[serde(default)]
    pub qualified_cover_units: usize,
    #[serde(default)]
    pub constructor_cover_dps: f64,
    /// Exact priced inputs/output. Older captures legitimately have no record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation: Option<ConstructionRiskEvaluation>,
}

/// Diagnostic model receipt, not a guarantee of future pursuit or native fire.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionRiskEvaluation {
    pub schema_version: u32,
    pub escape_model: String,
    pub constructor: RiskConstructor,
    pub project: RiskProject,
    pub threats: Vec<RiskThreat>,
    pub cover: Vec<RiskCover>,
    pub config: RiskConfig,
    pub threat_salvo_bounds: Vec<f64>,
    pub anonymous_salvo_bound: f64,
    pub lease: Option<ContinuationLease>,
    pub tick: u64,
    pub decision: RiskDecision,
    pub unsuppressed_incoming_damage: f64,
}
impl ConstructionRiskEvaluation {
    /// Recompute the recorded model; reject an unsupported model identity.
    pub fn reprice(&self) -> Option<RiskDecision> {
        (self.schema_version == 1
            && self.escape_model == "current_envelopes_full_route_no_pursuit_prediction")
            .then(|| {
                host_risk_decision(
                    &self.constructor,
                    &self.project,
                    &self.threats,
                    &self.cover,
                    &self.config,
                    &self.threat_salvo_bounds,
                    self.anonymous_salvo_bound,
                    self.lease,
                    self.tick,
                )
            })
    }
}

#[derive(Default)]
struct WorkWindow {
    samples: VecDeque<(u64, f64)>,
    last_progress: u64,
    last_health: Option<f64>,
    last_frame_health: Option<(UnitId, f64)>,
    damaged: bool,
}
impl WorkWindow {
    fn observe_frame(&mut self, frame: Option<(UnitId, f64)>) {
        self.damaged |= matches!((self.last_frame_health, frame),
            (Some((before_id, before)), Some((id, health))) if before_id == id && health + 0.01 < before);
        self.last_frame_health = frame;
    }
    fn observe(&mut self, tick: u64, progress: f64, health: Option<f64>) {
        self.damaged = matches!((self.last_health, health), (Some(a), Some(b)) if b + 0.01 < a);
        self.last_health = health;
        if self
            .samples
            .back()
            .is_none_or(|(_, p)| progress > *p + 1e-8)
        {
            self.last_progress = tick;
        }
        self.samples.push_back((tick, progress));
        while self.samples.len() > 2 && self.samples[1].0 + 90 < tick {
            self.samples.pop_front();
        }
    }
    fn remaining(&self) -> Option<f64> {
        let (a, p) = *self.samples.front()?;
        let (b, q) = *self.samples.back()?;
        let &(recent_tick, recent_progress) = self
            .samples
            .iter()
            .find(|(t, _)| *t >= b.saturating_sub(30))?;
        if b <= a || q <= p + 1e-8 || b <= recent_tick || q <= recent_progress + 1e-8 {
            return None;
        }
        let estimate =
            |t: u64, progress: f64| (1. - q).max(0.) * (b - t) as f64 / (q - progress) / 30.;
        Some(estimate(a, p).max(estimate(recent_tick, recent_progress)))
    }
}
pub(super) struct RiskRuntime {
    observer: Option<ConstructionRiskObserver>,
    work: BTreeMap<JobId, WorkWindow>,
    leases: BTreeMap<JobId, ContinuationLease>,
    pub(super) approved: BTreeSet<JobId>,
    pub(super) discs: BTreeMap<UnitId, Vec<super::super::ThreatDisc>>,
    pub(super) events: Vec<ConstructionRiskRecord>,
    /// Configured starting-commander definition (`OpeningConfig.starts[side]`).
    commander_definition: Option<String>,
    /// Owned unit latched as the commander at the first risk sample.
    commander: Option<UnitId>,
}

/// Health fraction a protected constructor must keep after a continuation.
const COMMANDER_RESERVE_FRACTION: f64 = 0.65;
/// Health fraction every other constructor must keep.
const ORDINARY_RESERVE_FRACTION: f64 = 0.5;

fn reserve_fraction(protected: bool) -> f64 {
    if protected {
        COMMANDER_RESERVE_FRACTION
    } else {
        ORDINARY_RESERVE_FRACTION
    }
}

impl RiskRuntime {
    pub(super) fn new(enabled: bool, siting: &super::super::DefenseSiting) -> Self {
        Self {
            observer: enabled
                .then(|| ConstructionRiskObserver::new(siting.map.clone(), siting.catalog.clone())),
            work: Default::default(),
            leases: Default::default(),
            approved: Default::default(),
            discs: Default::default(),
            events: vec![],
            commander_definition: None,
            commander: None,
        }
    }

    /// Bind the configured starting-commander definition (immutable authority
    /// from `OpeningConfig.starts[side].definition`). Unbound runtimes keep the
    /// catalog `key_unit`-only behavior.
    pub(super) fn bind_commander(&mut self, definition: &str) {
        self.commander_definition = Some(definition.into());
        self.commander = None;
    }

    /// Builder-style [`Self::bind_commander`] for `OpeningHost::new`.
    #[allow(dead_code)] // Wired from runner.rs by the integration owner.
    pub(super) fn with_commander(mut self, definition: &str) -> Self {
        self.bind_commander(definition);
        self
    }

    /// The commander is spawned at tick 0 from the configured start, so its
    /// id is the lowest own id of the configured definition at the first
    /// sample; later same-definition units (built, or captured) cannot take it.
    fn latch_commander(&mut self, s: &ActorSnapshot) {
        if self.commander.is_some() {
            return;
        }
        if let Some(definition) = &self.commander_definition {
            self.commander = s
                .units
                .iter()
                .filter(|u| &u.definition == definition)
                .map(|u| u.id)
                .min();
        }
    }

    fn is_commander(&self, unit: &OwnUnit) -> bool {
        match (self.commander, &self.commander_definition) {
            (Some(id), _) => unit.id == id,
            (None, Some(definition)) => &unit.definition == definition,
            (None, None) => false,
        }
    }

    /// Single reserve classification for the hard fence, the pure decision and
    /// the temporary-priority check. Catalog `key_unit` is experiment-assigned
    /// and false for ordinary `armcom`, so it only adds protection.
    fn reserve_for(&self, unit: &OwnUnit, key_unit: bool) -> f64 {
        reserve_fraction(self.is_commander(unit) || key_unit)
    }
}
impl OpeningHost {
    pub(super) fn sample_construction_risk(&mut self, s: &ActorSnapshot) {
        self.risk.latch_commander(s);
        if self.risk.observer.is_none() {
            return;
        }
        self.risk.approved.clear();
        self.risk.discs.clear();
        let jobs = self.job_results();
        let live = jobs
            .iter()
            .filter(|j| {
                !matches!(
                    j.state,
                    S::Completed | S::Canceled | S::Lost | S::Rejected | S::Unresolved
                )
            })
            .map(|j| j.job)
            .collect::<BTreeSet<_>>();
        self.risk.work.retain(|id, _| live.contains(id));
        self.risk.leases.retain(|id, _| live.contains(id));
        for j in jobs.into_iter().filter(|j| live.contains(&j.job)) {
            let window = self.risk.work.entry(j.job).or_default();
            window.observe(
                s.tick.0,
                j.progress,
                s.own(j.builder).map(|u| f64::from(u.health)),
            );
            window.observe_frame(
                j.frame
                    .and_then(|id| s.own(id).map(|u| (id, f64::from(u.health)))),
            );
        }
    }

    // The complete proved route is an intentionally conservative exposure estimate.
    // It includes a turning/acceleration allowance, but cannot predict dynamic traffic.
    fn risk_escape(
        &self,
        s: &ActorSnapshot,
        builder: UnitId,
        discs: &[super::super::ThreatDisc],
    ) -> Result<RiskEscape, AdapterError> {
        let own = s.own(builder).ok_or_else(|| err("missing risk actor"))?;
        // Full-route exposure charges currently reaching threats throughout the
        // route. A current mobile/anonymous contact OUTSIDE its present envelope
        // can enter range later; no pursuit route/speed proof exists here. Do
        // not call that zero risk or turn missing proof into a blocked escape.
        for contact in s.current_contacts() {
            let matching = discs
                .iter()
                .filter(|d| d.center.distance(contact.position) < 0.01);
            let mobile_or_unknown = self
                .siting
                .catalog
                .get_by_name(contact.identity.as_deref().unwrap_or(""))
                .is_none_or(|(_, definition)| {
                    definition.strategic.is_mobile || definition.flight.is_some()
                });
            if mobile_or_unknown
                && matching
                    .clone()
                    .any(|d| own.position.distance(d.center) > d.radius)
            {
                return Ok(RiskEscape::Unknown);
            }
        }
        if super::super::segment_clear(discs, own.position, own.position) {
            return Ok(RiskEscape::Clear {
                exposed_seconds: 0.,
            });
        }
        if own.speed <= 0. {
            return Ok(RiskEscape::Blocked);
        }
        for (x, z) in [(0., 0.), (-160., 0.), (160., 0.), (0., -160.), (0., 160.)] {
            let goal = Point2::new(self.home.x + x, self.home.z + z);
            if !super::super::segment_clear(discs, goal, goal) {
                continue;
            }
            let escaping = |a: Point2, b: Point2| {
                discs.iter().all(|d| {
                    if a.distance(d.center) <= d.radius {
                        (a.x - d.center.x) * (b.x - a.x) + (a.z - d.center.z) * (b.z - a.z) >= 0.
                            && b.distance(d.center) + 0.1 >= a.distance(d.center)
                    } else {
                        super::super::segment_clear(std::slice::from_ref(d), a, b)
                    }
                })
            };
            if let Some(path) = super::super::security::body_route(
                s,
                &self.siting.map,
                &self.siting.catalog,
                builder,
                goal,
                escaping,
            )? {
                let length: f64 = path
                    .windows(2)
                    .map(|w| f64::from(w[0].distance(w[1])))
                    .sum();
                return Ok(RiskEscape::Clear {
                    exposed_seconds: length / f64::from(own.speed) + 2.,
                });
            }
        }
        Ok(RiskEscape::Blocked)
    }

    pub(super) fn construction_risk_requires_review(&self, s: &ActorSnapshot, job: JobId) -> bool {
        let Some(observer) = &self.risk.observer else {
            return false;
        };
        let Some(j) = self.bridge.jobs().find(|j| j.job() == job) else {
            return false;
        };
        let Some((site, _, _)) = self.sites.get(&job) else {
            return false;
        };
        let Some(own) = s.own(j.builder()) else {
            return false;
        };
        if j
            .project().is_none_or(|p| self.current_projects.get(&j.builder()) != Some(&p))
            || !j
                .frame()
                .and_then(|id| s.own(id))
                .is_some_and(|u| !u.active && u.health > 0.)
        {
            return false;
        }
        if self.risk.work.get(&job).is_some_and(|w| w.damaged) {
            return true;
        }
        let Ok(facts) = observer.observe(s, j.builder(), j.definition(), *site) else {
            return true;
        };
        let builder_radius = self
            .siting
            .catalog
            .get_by_name(&own.definition)
            .map_or(16., |(_, d)| d.movement.radius);
        let project_radius = self
            .siting
            .catalog
            .get_by_name(j.definition())
            .map_or(32., |(_, d)| d.movement.radius);
        let discs = risk_discs(
            &facts.threats,
            facts.anonymous_range_bound,
            builder_radius.max(project_radius),
        );
        !super::super::segment_clear(&discs, own.position, own.position)
            || !super::super::segment_clear(&discs, *site, *site)
    }
    pub(super) fn construction_risk_forced_retreat(
        &self,
        s: &ActorSnapshot,
        builder: UnitId,
        job: JobId,
    ) -> bool {
        self.risk.work.get(&job).is_some_and(|w| w.damaged)
            || self.risk.discs.get(&builder).is_some_and(|d| {
                s.own(builder)
                    .is_some_and(|u| !super::super::segment_clear(d, u.position, u.position))
            })
    }

    /// Priority is reconciled each tick. A 15-tick continuation sample cannot
    /// certify a newly arriving attacker, fresh damage, or a pending cancel.
    pub(super) fn construction_risk_priority_safe(&self, s: &ActorSnapshot, job: JobId) -> bool {
        if !self.risk.approved.contains(&job) || self.canceled.contains(&job) {
            return false;
        }
        let Some(j) = self
            .bridge
            .jobs()
            .find(|j| j.job() == job && s.tick < j.deadline())
        else {
            return false;
        };
        let Some(own) = s.own(j.builder()).filter(|u| u.active && u.health > 0.) else {
            return false;
        };
        let Some(window) = self.risk.work.get(&job) else {
            return false;
        };
        if window
            .last_health
            .is_none_or(|h| f64::from(own.health) + 0.01 < h)
        {
            return false;
        }
        let Some(remaining) = window.remaining() else {
            return false;
        };
        let Some(observer) = &self.risk.observer else {
            return false;
        };
        let Some((site, _, _)) = self.sites.get(&job) else {
            return false;
        };
        let Ok(facts) = observer.observe(s, j.builder(), j.definition(), *site) else {
            return false;
        };
        let horizon = remaining.clamp(0.001, 45.);
        let Some((_, definition)) = self.siting.catalog.get_by_name(&own.definition) else {
            return false;
        };
        let constructor = RiskConstructor {
            position: RiskPoint::new(own.position.x, own.position.z),
            radius: definition.movement.radius,
            health: f64::from(own.health),
            max_health: f64::from(own.max_health),
            value: 0.,
            reserve_fraction: self.risk.reserve_for(own, definition.strategic.key_unit),
            self_dps: 0.,
            self_range: 0.,
            escape: RiskEscape::Blocked,
        };
        let mut threats = facts.threats;
        for (t, alpha) in threats.iter_mut().zip(facts.threat_salvo_bounds) {
            if let RiskThreat::Known { dps, .. } = t {
                *dps += alpha / horizon;
            }
        }
        let cfg = RiskConfig {
            anonymous_range: facts.anonymous_range_bound,
            anonymous_worst_dps: facts.anonymous_worst_dps_bound
                + facts.anonymous_salvo_bound / horizon,
            ..Default::default()
        };
        let damage = hard_incoming_damage(&constructor, &threats, &cfg, horizon);
        let lease_ok = self.risk.leases.get(&job).is_none_or(|l| {
            s.tick.0.saturating_sub(l.started_tick) < cfg.max_continue_ticks
                && (l.start_health - constructor.health) / l.start_health
                    < cfg.max_health_loss_fraction
        });
        lease_ok
            && remaining <= cfg.max_horizon_seconds
            && damage < constructor.health * cfg.lethal_fraction
            && constructor.health - damage >= constructor.max_health * constructor.reserve_fraction
    }

    pub(super) fn continue_construction_risk(
        &mut self,
        s: &ActorSnapshot,
        job: JobId,
    ) -> Result<bool, AdapterError> {
        self.risk.approved.remove(&job);
        let Some(observer) = self.risk.observer.as_ref() else {
            return Ok(false);
        };
        let Some(j) = self.job_results().into_iter().find(|j| j.job == job) else {
            return Ok(false);
        };
        let Some(own) = s
            .own(j.builder)
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
        else {
            return Ok(false);
        };
        let Some(site) = j.requested_position else {
            return Ok(false);
        };
        let frame = j
            .frame
            .and_then(|id| s.own(id))
            .filter(|u| !u.active && u.health > 0. && u.definition == j.definition);
        let window = self.risk.work.get(&job);
        let remaining = window.and_then(WorkWindow::remaining);
        let mut record = ConstructionRiskRecord {
            tick: s.tick,
            job,
            builder: j.builder,
            action: "withdraw: missing current owned project".into(),
            progress: j.progress,
            remaining_seconds: remaining,
            builder_health: f64::from(own.health),
            frame_health: frame.map(|u| f64::from(u.health)),
            uncertain: false,
            continue_damage_fraction: None,
            unsuppressed_damage_fraction: None,
            continue_loss: None,
            withdraw_loss: None,
            lease_started: self.risk.leases.get(&job).map(|l| l.started_tick),
            qualified_cover_units: 0,
            constructor_cover_dps: 0.,
            evaluation: None,
        };
        let current = j
            .project
            .is_some_and(|p| self.current_projects.get(&j.builder) == Some(&p));
        let mut allowed = false;
        if current && frame.is_some() {
            let observation = observer.observe(s, j.builder, &j.definition, site);
            if let Ok(mut facts) = observation {
                record.qualified_cover_units = facts.cover.len();
                record.constructor_cover_dps = facts.self_dps;
                let seconds = remaining.unwrap_or(f64::INFINITY).max(0.001);
                let horizon = seconds.clamp(0.001, 45.);
                for (threat, salvo) in facts.threats.iter_mut().zip(&facts.threat_salvo_bounds) {
                    if let RiskThreat::Known { dps, .. } = threat {
                        *dps += salvo / horizon;
                    }
                }
                let cfg = RiskConfig {
                    anonymous_range: facts.anonymous_range_bound.max(1.),
                    anonymous_worst_dps: (facts.anonymous_worst_dps_bound
                        + facts.anonymous_salvo_bound / horizon)
                        .max(12.),
                    anonymous_health: facts.anonymous_health_bound.max(1.),
                    ..Default::default()
                };
                let (_, bd) = self
                    .siting
                    .catalog
                    .get_by_name(&own.definition)
                    .ok_or_else(|| err("missing builder source"))?;
                let (_, pd) = self
                    .siting
                    .catalog
                    .get_by_name(&j.definition)
                    .ok_or_else(|| err("missing project source"))?;
                let facing = match j.requested_facing.unwrap_or(BuildFacing::East) {
                    BuildFacing::East => minibar::placement::BuildFacing::East,
                    BuildFacing::West => minibar::placement::BuildFacing::West,
                    BuildFacing::South => minibar::placement::BuildFacing::South,
                    BuildFacing::North => minibar::placement::BuildFacing::North,
                };
                let snapped = minibar::placement::snap_position(
                    Vec2::new(site.x, site.z),
                    pd.strategic.footprint,
                    facing,
                );
                if frame
                    .is_none_or(|u| u.position.distance(Point2::new(snapped.x, snapped.z)) > 0.1)
                {
                    record.action =
                        "withdraw: project frame does not match source placement".into();
                    self.risk.events.push(record);
                    return Ok(false);
                }
                let value = |m: f64, e: f64| m + e / 60.;
                let sunk = value(j.spent.metal, j.spent.energy);
                let constructor = RiskConstructor {
                    position: RiskPoint::new(own.position.x, own.position.z),
                    radius: bd.movement.radius,
                    health: f64::from(own.health),
                    max_health: f64::from(own.max_health),
                    value: value(f64::from(bd.metal_cost), f64::from(bd.energy_cost)),
                    reserve_fraction: self.risk.reserve_for(own, bd.strategic.key_unit),
                    self_dps: facts.self_dps,
                    self_range: facts.self_range,
                    escape: self.risk_escape(
                        s,
                        j.builder,
                        &risk_discs(&facts.threats, cfg.anonymous_range, bd.movement.radius),
                    )?,
                };
                self.risk.discs.insert(
                    j.builder,
                    risk_discs(&facts.threats, cfg.anonymous_range, bd.movement.radius),
                );
                let project = RiskProject {
                    position: RiskPoint::new(site.x, site.z),
                    radius: pd.movement.radius,
                    remaining_seconds: seconds,
                    spent_value: sunk,
                    completion_value: (value(f64::from(pd.metal_cost), f64::from(pd.energy_cost))
                        - sunk)
                        .max(0.),
                    health_now: record.frame_health.unwrap(),
                    critical_defense: pd.strategic.is_building
                        && pd.weapons.iter().any(|w| w.damage > 0.),
                };
                let decision = host_risk_decision(
                    &constructor,
                    &project,
                    &facts.threats,
                    &facts.cover,
                    &cfg,
                    &facts.threat_salvo_bounds,
                    facts.anonymous_salvo_bound,
                    self.risk.leases.get(&job).copied(),
                    s.tick.0,
                );
                record.action = format!("{:?}", decision.action);
                record.uncertain = decision.uncertain;
                record.continue_damage_fraction = Some(decision.continue_damage);
                record.continue_loss = Some(decision.continue_loss);
                record.withdraw_loss = decision.withdraw_loss;
                allowed = matches!(decision.action, RiskAction::Continue(_));
                // Independent host safety fence: expected suppression and a blocked
                // escape never authorize spending the required health reserve.
                let damage = hard_incoming_damage(&constructor, &facts.threats, &cfg, horizon);
                record.unsuppressed_damage_fraction = Some(damage / constructor.health);
                record.evaluation = Some(ConstructionRiskEvaluation {
                    schema_version: 1,
                    escape_model: "current_envelopes_full_route_no_pursuit_prediction".into(),
                    constructor,
                    project,
                    threats: facts.threats.clone(),
                    cover: facts.cover.clone(),
                    config: cfg.clone(),
                    threat_salvo_bounds: facts.threat_salvo_bounds.clone(),
                    anonymous_salvo_bound: facts.anonymous_salvo_bound,
                    lease: self.risk.leases.get(&job).copied(),
                    tick: s.tick.0,
                    decision: decision.clone(),
                    unsuppressed_incoming_damage: damage,
                });
                let constructor = &record.evaluation.as_ref().unwrap().constructor;
                if decision.engaged
                    && (damage >= constructor.health * cfg.lethal_fraction
                        || constructor.health - damage
                            < constructor.max_health * constructor.reserve_fraction)
                {
                    allowed = false;
                    record.action = "withdraw: unsuppressed survival bound".into();
                }
                if decision.engaged
                    && window.is_none_or(|w| s.tick.0.saturating_sub(w.last_progress) >= 90)
                {
                    allowed = false;
                    record.action = "withdraw: 90 ticks without realized progress".into();
                } else if window.is_some_and(|w| w.damaged) && !decision.engaged {
                    allowed = false;
                    record.action = "withdraw: observed damage without modeled pressure".into();
                }
                if allowed && decision.engaged {
                    let lease = self.risk.leases.entry(job).or_insert(ContinuationLease {
                        started_tick: s.tick.0,
                        start_health: f64::from(own.health),
                    });
                    record.lease_started = Some(lease.started_tick);
                }
            } else {
                record.action = format!(
                    "withdraw: observation {:?}",
                    observation.expect_err("failed observation")
                );
            }
        }
        if allowed {
            self.risk.approved.insert(job);
        }
        let previous = self.risk.events.iter().rev().find(|r| r.job == job);
        if previous
            .is_none_or(|r| r.action != record.action || s.tick.0.saturating_sub(r.tick.0) >= 90)
        {
            self.risk.events.push(record);
        }
        Ok(allowed)
    }
}

fn risk_discs(threats: &[RiskThreat], unknown: f32, radius: f32) -> Vec<super::super::ThreatDisc> {
    threats
        .iter()
        .map(|t| {
            let (p, e, r) = match t {
                RiskThreat::Known {
                    position,
                    position_error,
                    range,
                    ..
                } => (*position, *position_error, *range),
                RiskThreat::Anonymous {
                    position,
                    position_error,
                } => (*position, *position_error, unknown),
            };
            super::super::ThreatDisc {
                center: Point2::new(p.x, p.z),
                radius: r + e + radius + 32.,
            }
        })
        .collect()
}

/// Bind the pure prototype to source initial salvos. Its threat DPS includes
/// salvo/finish-horizon; retreat must instead pay one salvo at its own horizon.
/// Constructor fire is continuation cover only, never retreat suppression.
#[expect(clippy::too_many_arguments, reason = "Risk admission keeps source salvos, continuation authority, and current tick explicit.")]
fn host_risk_decision(
    c: &RiskConstructor,
    p: &RiskProject,
    threats: &[RiskThreat],
    cover: &[RiskCover],
    cfg: &RiskConfig,
    salvos: &[f64],
    anonymous_salvo: f64,
    lease: Option<ContinuationLease>,
    tick: u64,
) -> RiskDecision {
    let mut building = c.clone();
    building.self_dps = 0.;
    building.self_range = 0.;
    let mut supporting = cover.to_vec();
    if c.self_dps > 0. {
        supporting.push(RiskCover {
            position: c.position,
            range: c.self_range,
            dps: c.self_dps,
        });
    }
    // Only sustained fire can be suppressed. Initial salvos are already in
    // flight in this conservative model, even if nominal cover kills instantly.
    let h = p.remaining_seconds.clamp(0.001, cfg.max_horizon_seconds);
    let mut sustained = threats.to_vec();
    for (t, alpha) in sustained.iter_mut().zip(salvos) {
        if let RiskThreat::Known { dps, .. } = t {
            *dps = (*dps - alpha / h).max(0.);
        }
    }
    let sustained_cfg = RiskConfig {
        anonymous_worst_dps: (cfg.anonymous_worst_dps - anonymous_salvo / h)
            .max(cfg.anonymous_prior_dps),
        ..cfg.clone()
    };
    let mut d = decide_continuation(
        &building,
        p,
        &sustained,
        &supporting,
        &sustained_cfg,
        lease,
        tick,
    );
    if !d.engaged || matches!(d.action, RiskAction::Withdraw(WithdrawReason::InvalidInput)) {
        return d;
    }
    let probability =
        |f: f64| ((f - cfg.risk_free_fraction) / (1. - cfg.risk_free_fraction)).clamp(0., 1.);
    let initial_damage = |point: RiskPoint, radius: f32| {
        threats
            .iter()
            .zip(salvos)
            .map(|(t, alpha)| {
                let (source, error, range, damage) = match t {
                    RiskThreat::Known {
                        position,
                        position_error,
                        range,
                        ..
                    } => (*position, *position_error, *range, *alpha),
                    RiskThreat::Anonymous {
                        position,
                        position_error,
                    } => (
                        *position,
                        *position_error,
                        cfg.anonymous_range,
                        cfg.anonymous_pessimism * anonymous_salvo,
                    ),
                };
                if (source.x - point.x).hypot(source.z - point.z)
                    <= range + error + radius + cfg.reach_margin
                {
                    damage
                } else {
                    0.
                }
            })
            .sum::<f64>()
    };
    d.continue_damage =
        (d.continue_damage + initial_damage(c.position, c.radius) / c.health).clamp(0., 1.);
    d.project_loss_probability = if p.health_now <= 0. {
        1.
    } else {
        (d.project_loss_probability + initial_damage(p.position, p.radius) / p.health_now)
            .clamp(0., 1.)
    };
    let builder_loss = probability(d.continue_damage);
    let failure = 1. - (1. - builder_loss) * (1. - d.project_loss_probability);
    let completion = p.completion_value
        * if p.critical_defense {
            cfg.defense_multiplier
        } else {
            1.
        };
    d.continue_loss =
        builder_loss * c.value + d.project_loss_probability * p.spent_value + failure * completion;
    if let RiskEscape::Clear { exposed_seconds: e } = c.escape {
        let damage = threats
            .iter()
            .zip(salvos)
            .map(|(t, salvo)| {
                let (point, error, range, rate, alpha) = match t {
                    RiskThreat::Known {
                        position,
                        position_error,
                        range,
                        dps,
                        ..
                    } => (*position, *position_error, *range, *dps, *salvo),
                    RiskThreat::Anonymous {
                        position,
                        position_error,
                    } => (
                        *position,
                        *position_error,
                        cfg.anonymous_range,
                        cfg.anonymous_prior_dps
                            + cfg.anonymous_pessimism
                                * (cfg.anonymous_worst_dps - cfg.anonymous_prior_dps),
                        cfg.anonymous_pessimism * anonymous_salvo,
                    ),
                };
                if e > 0.
                    && (point.x - c.position.x).hypot(point.z - c.position.z)
                        <= range + error + c.radius + cfg.reach_margin
                {
                    (rate - alpha / h).max(0.) * e + alpha
                } else {
                    0.
                }
            })
            .sum::<f64>();
        let fraction = (damage / c.health).clamp(0., 1.);
        d.withdraw_loss = d.withdraw_loss.map(|loss| {
            loss + (probability(fraction) - probability(d.withdraw_damage.unwrap())) * c.value
        });
        d.withdraw_damage = Some(fraction);
    }
    // Declared prototype repair/opportunity price: losing all current HP costs
    // another quarter of replacement value, even below the death-risk threshold.
    d.continue_loss += 0.25 * d.continue_damage * c.value;
    d.withdraw_loss = d
        .withdraw_loss
        .zip(d.withdraw_damage)
        .map(|(loss, damage)| loss + 0.25 * damage * c.value);
    match d.action {
        RiskAction::Continue(ContinueReason::Priced)
        | RiskAction::Continue(ContinueReason::NoEscape)
        | RiskAction::Withdraw(WithdrawReason::Priced) => {
            d.action = if d.withdraw_loss.is_some_and(|loss| d.continue_loss < loss) {
                RiskAction::Continue(ContinueReason::Priced)
            } else {
                RiskAction::Withdraw(WithdrawReason::Priced)
            };
        }
        _ => {}
    }
    d
}

fn hard_incoming_damage(
    c: &RiskConstructor,
    threats: &[RiskThreat],
    cfg: &RiskConfig,
    horizon: f64,
) -> f64 {
    threats
        .iter()
        .map(|t| {
            let (p, error, range, dps) = match t {
                RiskThreat::Known {
                    position,
                    position_error,
                    range,
                    dps,
                    ..
                } => (*position, *position_error, *range, *dps),
                RiskThreat::Anonymous {
                    position,
                    position_error,
                } => (
                    *position,
                    *position_error,
                    cfg.anonymous_range,
                    cfg.anonymous_worst_dps,
                ),
            };
            if (p.x - c.position.x).hypot(p.z - c.position.z)
                <= range + error + c.radius + cfg.reach_margin
            {
                dps * horizon
            } else {
                0.
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outside_current_disc_does_not_prove_escape_from_a_mobile_pursuer() {
        let (h, mut s) = pressure_fixture();
        s.contacts[0].position = Point2::new(920., 768.);
        let discs = [super::super::super::ThreatDisc {
            center: s.contacts[0].position,
            radius: 180.,
        }];
        assert!(super::super::super::segment_clear(
            &discs,
            s.units[0].position,
            s.units[0].position
        ));
        assert_ne!(
            h.risk_escape(&s, UnitId(1), &discs).unwrap(),
            RiskEscape::Clear {
                exposed_seconds: 0.
            }
        );
    }

    #[test]
    fn accepted_continuation_saves_replayable_price_and_escape_assumptions() {
        let (mut h, s) = pressure_fixture();
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        let row = serde_json::to_value(h.risk.events.last().unwrap()).unwrap();
        assert!(row["evaluation"].is_object());
        assert!(row["evaluation"]["decision"]["project_loss_probability"].is_number());
        assert!(row["evaluation"]["constructor"]["escape"].is_object());
        assert_eq!(
            row["evaluation"]["escape_model"],
            "current_envelopes_full_route_no_pursuit_prediction"
        );
        let restored: ConstructionRiskRecord = serde_json::from_value(row.clone()).unwrap();
        let evaluation = restored.evaluation.unwrap();
        assert_eq!(evaluation.reprice().unwrap(), evaluation.decision);
        let mut legacy = row;
        legacy.as_object_mut().unwrap().remove("evaluation");
        assert!(
            serde_json::from_value::<ConstructionRiskRecord>(legacy)
                .unwrap()
                .evaluation
                .is_none()
        );
        let mut unsupported = evaluation;
        unsupported.escape_model = "unregistered-model".into();
        assert!(unsupported.reprice().is_none());
    }

    #[test]
    fn anonymous_outside_envelope_is_unknown_but_static_source_can_stay_clear() {
        let (h, mut s) = pressure_fixture();
        s.contacts[0].position = Point2::new(1200., 768.);
        let discs = [super::super::super::ThreatDisc {
            center: s.contacts[0].position,
            radius: 180.,
        }];
        s.contacts[0].identity = None;
        assert_eq!(
            h.risk_escape(&s, UnitId(1), &discs).unwrap(),
            RiskEscape::Unknown
        );
        s.contacts[0].identity = Some("armllt".into());
        assert_eq!(
            h.risk_escape(&s, UnitId(1), &discs).unwrap(),
            RiskEscape::Clear {
                exposed_seconds: 0.
            }
        );
    }

    #[test]
    fn frame_damage_is_not_inferred_from_a_replaced_frame() {
        let mut window = WorkWindow::default();
        window.observe(0, 0.5, Some(1000.));
        window.observe_frame(Some((UnitId(1), 100.)));
        window.observe(15, 0.6, Some(1000.));
        window.observe_frame(Some((UnitId(2), 10.)));
        assert!(!window.damaged);
        window.observe(30, 0.7, Some(1000.));
        window.observe_frame(Some((UnitId(2), 9.)));
        assert!(window.damaged);
    }

    #[test]
    fn owned_frame_damage_requires_review_when_constructor_is_untouched() {
        let (mut h, mut s) = pressure_fixture();
        s.contacts.clear();
        let constructor_health = s.units[0].health;
        s.tick = Tick(45);
        s.units[1].health -= 100.;
        h.sample_construction_risk(&s);
        assert_eq!(s.units[0].health, constructor_health);
        assert!(h.construction_risk_requires_review(&s, JobId(1)));
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(
            h.risk
                .events
                .last()
                .unwrap()
                .action
                .contains("observed damage without modeled pressure")
        );
    }
    #[test]
    fn finish_uses_realized_rate_and_stall_expires_instead_of_nominal_build_speed() {
        let mut w = WorkWindow::default();
        w.observe(0, 0.5, Some(1000.));
        assert_eq!(w.remaining(), None);
        w.observe(30, 0.6, Some(1000.));
        assert!((w.remaining().unwrap() - 4.).abs() < 1e-6);
        for t in (45..=165).step_by(15) {
            w.observe(t, 0.6, Some(1000.));
        }
        assert_eq!(w.remaining(), None);
        assert_eq!(w.last_progress, 30);
        w.observe(180, 0.7, Some(990.));
        assert!(w.damaged);
        assert_eq!(w.last_progress, 180);
    }
    #[test]
    fn legacy_economy_configs_leave_continuation_disabled() {
        let c: super::super::super::AdaptiveEconomyConfig = serde_json::from_str("{}").unwrap();
        assert!(!c.risk_priced_continuation);
    }
    fn pressure_fixture() -> (OpeningHost, ActorSnapshot) {
        pressure_fixture_with(1., false)
    }
    /// `commander_health` scales the armcom's current health before the first
    /// sample (so it is not a fresh-damage event); `bound` applies the
    /// configured-commander authority from `OpeningConfig.starts[0]`.
    fn pressure_fixture_with(commander_health: f32, bound: bool) -> (OpeningHost, ActorSnapshot) {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
        let mut cfg: OpeningConfig =
            serde_json::from_slice(&std::fs::read(root.join("open-protected.json")).unwrap())
                .unwrap();
        cfg.resolve_paths(&root);
        cfg.adaptive_economy
            .as_mut()
            .unwrap()
            .risk_priced_continuation = true;
        let (source, _) = minibar::MapSource::from_json(
            &std::fs::read_to_string(&cfg.map_path).unwrap(),
            Default::default(),
        )
        .unwrap();
        let map = Arc::new(minibar::CompiledMap::compile(source).unwrap());
        let catalog = Arc::new(
            WorldCatalog::new(
                minibar::catalog::load_catalog(&cfg.catalog_path)
                    .unwrap()
                    .units
                    .into_values()
                    .collect(),
            )
            .unwrap(),
        );
        let siting = Arc::new(super::super::super::DefenseSiting::new(map, catalog));
        let mut host = OpeningHost::new(0, &cfg, Arc::new(BTreeMap::new()), siting).unwrap();
        host.plans.clear();
        host.sites.clear();
        if bound {
            host.risk.bind_commander(&cfg.starts[0].definition);
        }
        let mut s = ActorSnapshot::empty(0, Tick(0), cfg.map_size);
        for (id, name, position, active) in [
            (1, "armcom", Point2::new(640., 768.), true),
            (2, "armllt", Point2::new(768., 768.), false),
        ] {
            let d = host.siting.catalog.get_by_name(name).unwrap().1;
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: name.into(),
                position,
                health: if id == 1 {
                    d.health * commander_health
                } else {
                    d.health
                },
                max_health: d.health,
                active,
                role: crate::observation::role(d),
                range: d.weapons.iter().map(|w| w.range).fold(0., f32::max),
                speed: d.movement.max_speed,
            });
            if let Some(class) = &d.strategic.movement_class {
                s.own_movement_classes.insert(UnitId(id), class.clone());
            }
        }
        for d in host.siting.catalog.definitions() {
            s.profiles
                .insert(d.name.clone(), crate::observation::profile(d));
        }
        s.known_terrain =
            Some(crate::terrain_knowledge::from_compiled_map(&host.siting.map).unwrap());
        s.contacts.push(Contact {
            id: UnitId(99),
            position: Point2::new(800., 768.),
            identity: Some("armflea".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        let project = ach_core::opening::ConstructionId(10);
        host.bridge
            .register(ConstructionSubmission {
                job: JobId(1),
                builder: UnitId(1),
                definition: "armllt".into(),
                deadline: Tick(3000),
                proposal: ProposalId(1),
                sequence: 1,
                tick: Tick(0),
            })
            .unwrap();
        host.bridge
            .record(JobId(1), Tick(0), E::Ordered { project })
            .unwrap();
        host.bridge
            .record(
                JobId(1),
                Tick(0),
                E::Placed {
                    project,
                    frame: UnitId(2),
                },
            )
            .unwrap();
        host.current_projects.insert(UnitId(1), project);
        host.sites
            .insert(JobId(1), (Point2::new(768., 768.), BuildFacing::East, None));
        host.bridge
            .record(
                JobId(1),
                Tick(0),
                E::Progress {
                    project,
                    progress: 0.8,
                    spent: ResourceAmount::new(68., 544.),
                },
            )
            .unwrap();
        host.sample_construction_risk(&s);
        s.tick = Tick(30);
        host.bridge
            .record(
                JobId(1),
                s.tick,
                E::Progress {
                    project,
                    progress: 0.9,
                    spent: ResourceAmount::new(76.5, 612.),
                },
            )
            .unwrap();
        host.sample_construction_risk(&s);
        (host, s)
    }
    #[test]
    fn real_owned_project_can_finish_under_scout_pressure_but_authority_is_required() {
        let (mut h, s) = pressure_fixture();
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(h.risk.approved.contains(&JobId(1)));
        assert_eq!(h.risk.leases[&JobId(1)].started_tick, 30);
        h.current_projects.clear();
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(
            h.risk
                .events
                .last()
                .unwrap()
                .action
                .contains("missing current owned project")
        );
    }
    #[test]
    fn continuation_stops_for_stall_and_cannot_refresh_lease_after_radar_flicker() {
        let (mut h, mut s) = pressure_fixture();
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        let original = s.contacts.clone();
        s.contacts.clear();
        s.tick = Tick(60);
        let project = ach_core::opening::ConstructionId(10);
        h.bridge
            .record(
                JobId(1),
                s.tick,
                E::Progress {
                    project,
                    progress: 0.93,
                    spent: ResourceAmount::new(79.05, 632.4),
                },
            )
            .unwrap();
        h.sample_construction_risk(&s);
        s.contacts = original;
        s.tick = Tick(75);
        h.bridge
            .record(
                JobId(1),
                s.tick,
                E::Progress {
                    project,
                    progress: 0.94,
                    spent: ResourceAmount::new(79.9, 639.2),
                },
            )
            .unwrap();
        h.sample_construction_risk(&s);
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert_eq!(h.risk.leases[&JobId(1)].started_tick, 30);
        s.tick = Tick(165);
        h.sample_construction_risk(&s);
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(h.risk.events.last().unwrap().action.contains("90 ticks"));
    }
    #[test]
    fn fragile_constructor_does_not_spend_its_health_reserve_on_completion() {
        let (mut h, mut s) = pressure_fixture();
        s.units[0].health = 10.;
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
    }
    #[test]
    fn damage_without_a_current_contact_still_triggers_review_and_withdrawal() {
        let (mut h, mut s) = pressure_fixture();
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        s.tick = Tick(45);
        s.contacts.clear();
        s.units[0].health -= 1.;
        h.sample_construction_risk(&s);
        assert!(h.construction_risk_requires_review(&s, JobId(1)));
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(h.construction_risk_forced_retreat(&s, UnitId(1), JobId(1)));
    }
    #[test]
    fn mismatched_owned_frame_is_not_continuation_authority() {
        let (mut h, mut s) = pressure_fixture();
        s.units[1].position.x += 32.;
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(
            h.risk
                .events
                .last()
                .unwrap()
                .action
                .contains("source placement")
        );
    }
    #[test]
    fn pressure_uses_source_reach_when_a_nominal_profile_range_is_smaller() {
        let (h, mut s) = pressure_fixture();
        s.contacts[0].position = Point2::new(920., 768.);
        s.profiles.get_mut("armflea").unwrap().range = 0.;
        assert!(h.construction_risk_requires_review(&s, JobId(1)));
        let super::super::super::ThreatScan::Discs(d) =
            super::super::super::scan_threats(&s, 32., Some(1.)).unwrap()
        else {
            panic!()
        };
        assert!(super::super::super::segment_clear(
            &d,
            Point2::new(768., 768.),
            Point2::new(768., 768.)
        ));
    }
    #[test]
    fn expired_lease_cannot_be_renewed_by_new_realized_progress() {
        let (mut h, mut s) = pressure_fixture();
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        s.tick = Tick(930);
        // Pressure on the frame, outside builder reach, isolates lease expiry
        // from a separate health-reserve refusal on the long sampled horizon.
        s.contacts[0].position = Point2::new(920., 768.);
        let project = ach_core::opening::ConstructionId(10);
        h.bridge
            .record(
                JobId(1),
                s.tick,
                E::Progress {
                    project,
                    progress: 0.95,
                    spent: ResourceAmount::new(80.75, 646.),
                },
            )
            .unwrap();
        h.sample_construction_risk(&s);
        assert!(!h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert_eq!(h.risk.leases[&JobId(1)].started_tick, 30);
        assert!(
            h.risk
                .events
                .last()
                .unwrap()
                .action
                .contains("LeaseExpired")
        );
    }
    #[test]
    fn host_survival_bound_uses_anonymous_worst_case_without_suppression_credit() {
        let c = RiskConstructor {
            position: RiskPoint::new(0., 0.),
            radius: 10.,
            health: 1000.,
            max_health: 1000.,
            value: 100.,
            reserve_fraction: 0.5,
            self_dps: 1e9,
            self_range: 1000.,
            escape: RiskEscape::Blocked,
        };
        let threats = [RiskThreat::Anonymous {
            position: RiskPoint::new(50., 0.),
            position_error: 0.,
        }];
        let cfg = RiskConfig {
            anonymous_worst_dps: 200.,
            ..Default::default()
        };
        assert_eq!(hard_incoming_damage(&c, &threats, &cfg, 4.), 800.);
    }
    #[test]
    fn retreat_pays_one_initial_salvo_and_does_not_credit_builder_fire() {
        let c = RiskConstructor {
            position: RiskPoint::new(0., 0.),
            radius: 10.,
            health: 1000.,
            max_health: 1000.,
            value: 100.,
            reserve_fraction: 0.5,
            self_dps: 1e9,
            self_range: 1000.,
            escape: RiskEscape::Clear {
                exposed_seconds: 1.,
            },
        };
        let p = RiskProject {
            position: c.position,
            radius: 10.,
            remaining_seconds: 10.,
            spent_value: 50.,
            completion_value: 10.,
            health_now: 1000.,
            critical_defense: false,
        };
        // Ten DPS here is precisely one 100-damage initial salvo over 10seconds.
        let threats = [RiskThreat::Known {
            position: RiskPoint::new(50., 0.),
            position_error: 0.,
            range: 100.,
            dps: 10.,
            health: 10.,
        }];
        let cfg = RiskConfig {
            risk_free_fraction: 0.,
            ..Default::default()
        };
        let d = host_risk_decision(&c, &p, &threats, &[], &cfg, &[100.], 0., None, 0);
        assert!((d.withdraw_damage.unwrap() - 0.1).abs() < 1e-8);
        assert!((d.continue_damage - 0.1).abs() < 1e-8);
        assert!((d.project_loss_probability - 0.1).abs() < 1e-8);
        assert!(d.withdraw_loss.unwrap() >= 72.5);
        assert!(d.continue_loss > 0.); // HP damage has a price even below lethal risk.
    }
    #[test]
    fn priority_override_rechecks_current_health_threats_and_pending_cancellation() {
        let (mut h, mut s) = pressure_fixture();
        assert!(h.continue_construction_risk(&s, JobId(1)).unwrap());
        assert!(h.construction_risk_priority_safe(&s, JobId(1)));
        s.tick = Tick(31);
        s.units[0].health -= 1.;
        assert!(!h.construction_risk_priority_safe(&s, JobId(1)));
        s.units[0].health += 1.;
        h.canceled.insert(JobId(1));
        assert!(!h.construction_risk_priority_safe(&s, JobId(1)));
        h.canceled.clear();
        for id in 200..210 {
            s.contacts.push(Contact {
                id: UnitId(id),
                position: Point2::new(660., 768.),
                identity: Some("armwar".into()),
                health_fraction: Some(1.),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.,
                position_error: 0.,
            });
        }
        assert!(!h.construction_risk_priority_safe(&s, JobId(1)));
    }
    #[test]
    fn recent_stall_cannot_borrow_an_optimistic_old_work_rate() {
        let mut w = WorkWindow::default();
        w.observe(0, 0.5, Some(1000.));
        w.observe(15, 0.6, Some(1000.));
        assert!(w.remaining().is_some());
        w.observe(30, 0.6, Some(1000.));
        w.observe(45, 0.6, Some(1000.));
        assert_eq!(w.remaining(), None);
    }
    #[test]
    fn real_commander_guns_receive_no_cover_credit_without_turret_readiness() {
        let (h, mut s) = pressure_fixture();
        s.own_kinematics.insert(
            UnitId(1),
            OwnKinematics {
                heading: 0.,
                realized_velocity: None,
            },
        );
        let facts = h
            .risk
            .observer
            .as_ref()
            .unwrap()
            .observe(&s, UnitId(1), "armllt", Point2::new(768., 768.))
            .unwrap();
        let source = h.siting.catalog.get_by_name("armcom").unwrap().1;
        assert!(
            source
                .weapons
                .iter()
                .any(|w| w.turret_yaw_speed.is_some_and(|s| s > 0.))
        );
        assert_eq!(facts.self_dps, 0.);
        assert!(facts.cover.is_empty());
    }

    fn own(id: u64, definition: &str) -> OwnUnit {
        OwnUnit {
            id: UnitId(id),
            definition: definition.into(),
            position: Point2::new(0., 0.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Builder,
            range: 0.,
            speed: 1.,
        }
    }
    fn runtime() -> RiskRuntime {
        let (h, _) = pressure_fixture();
        RiskRuntime::new(true, &h.siting)
    }
    #[test]
    fn reserve_classification_protects_configured_commander_and_explicit_key_units_only() {
        assert_eq!(reserve_fraction(true), 0.65);
        assert_eq!(reserve_fraction(false), 0.5);
        // Unbound (legacy constructors): only an explicit catalog key flag protects.
        let r = runtime();
        assert_eq!(r.reserve_for(&own(1, "armcom"), false), 0.5);
        assert_eq!(r.reserve_for(&own(1, "armcom"), true), 0.65);
        // The configured commander is protected whatever the catalog flag says,
        // and a same-definition unit built later is not the commander.
        let mut r = runtime();
        r.bind_commander("armck");
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(100., 100.));
        s.units = vec![own(9, "armck"), own(5, "armck"), own(7, "armcom")];
        r.latch_commander(&s);
        assert_eq!(r.commander, Some(UnitId(5)));
        assert_eq!(r.reserve_for(&own(5, "armck"), false), 0.65);
        assert_eq!(r.reserve_for(&own(9, "armck"), false), 0.5);
        assert_eq!(r.reserve_for(&own(7, "armcom"), false), 0.5);
        assert_eq!(
            r.reserve_for(&own(9, "armck"), true),
            0.65,
            "key unit stays protected"
        );
        // The latch is permanent: a later lower id or a dead commander changes nothing.
        s.units = vec![own(2, "armck")];
        r.latch_commander(&s);
        assert_eq!(r.commander, Some(UnitId(5)));
        assert_eq!(r.reserve_for(&own(2, "armck"), false), 0.5);
        // Before latching, the configured definition is the (conservative) authority.
        let mut r = runtime();
        r.bind_commander("armcom");
        assert_eq!(r.reserve_for(&own(1, "armcom"), false), 0.65);
        assert_eq!(r.reserve_for(&own(2, "armck"), false), 0.5);
    }
    #[test]
    fn real_catalog_commander_is_protected_although_source_key_flag_is_false() {
        let (mut h, _) = pressure_fixture_with(1., true);
        let catalog = h.siting.catalog.clone();
        let com = catalog.get_by_name("armcom").unwrap().1;
        let ck = catalog.get_by_name("armck").unwrap().1;
        // Source/key-flag disagreement: the experiment-assigned flag is unset
        // for the ordinary commander (and construction kbot).
        assert!(!com.strategic.key_unit && !ck.strategic.key_unit);
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(100., 100.));
        s.units = vec![own(1, "armcom"), own(2, "armck")];
        h.risk.commander = None; // re-latch from this snapshot
        h.sample_construction_risk(&s);
        assert_eq!(h.risk.commander, Some(UnitId(1)));
        assert_eq!(
            h.risk.reserve_for(&s.units[0], com.strategic.key_unit),
            0.65
        );
        assert_eq!(h.risk.reserve_for(&s.units[1], ck.strategic.key_unit), 0.5);
    }
    /// Evaluate the hard continuation fence and the fresh priority check for a
    /// commander at `fraction` of its health, with or without the commander
    /// binding. Returns (continue approved, priority safe, kept health fraction
    /// of the recorded unsuppressed damage when the fence ran).
    fn commander_verdict(fraction: f32, bound: bool) -> (bool, bool, Option<f64>) {
        let (mut h, s) = pressure_fixture_with(fraction, true);
        if !bound {
            h.risk.commander_definition = None;
            h.risk.commander = None;
        }
        h.risk.events.clear();
        let approved = h.continue_construction_risk(&s, JobId(1)).unwrap();
        let priority = h.construction_risk_priority_safe(&s, JobId(1));
        let kept = h
            .risk
            .events
            .last()
            .and_then(|r| r.unsuppressed_damage_fraction)
            .map(|d| f64::from(s.units[0].health) * (1. - d) / f64::from(s.units[0].max_health));
        (approved, priority, kept)
    }
    #[test]
    fn damaged_commander_uses_the_65_percent_reserve_in_fence_and_priority_check() {
        assert!(commander_verdict(1., false).0, "fixture precondition");
        assert!(commander_verdict(1., true).0);
        assert!(commander_verdict(1., true).1);
        let mut disagreement = 0;
        let mut priority_disagreement = 0;
        for step in 0..=20 {
            let fraction = 1. - step as f32 * 0.025;
            let (old, old_priority, _) = commander_verdict(fraction, false);
            let (new, priority, kept) = commander_verdict(fraction, true);
            // Binding can only tighten.
            assert!(!new || old, "fraction {fraction}");
            assert!(!priority || old_priority, "fraction {fraction}");
            if new {
                // Whatever is approved leaves at least the commander reserve.
                assert!(
                    kept.unwrap() >= 0.65 - 1e-9,
                    "fraction {fraction}: {kept:?}"
                );
            }
            // Priority may never be granted where the continuation was refused.
            assert!(!priority || new, "fraction {fraction}");
            disagreement += usize::from(old && !new);
            priority_disagreement += usize::from(old_priority && !priority);
        }
        assert!(
            disagreement > 0,
            "no health band separates the 0.5 and 0.65 reserves"
        );
        assert!(
            priority_disagreement > 0,
            "temporary priority ignored the commander reserve"
        );
    }
}
