//! Deterministic idle-builder utility from actor facts and immutable public map.
//! No World, occupancy oracle, native stepping, command emission or lease writes.
use ach_core::{opening_policy::CashFlow, terrain::TerrainObstacle, *};
use minibar::{CompiledMap, UnitDef, WorldCatalog};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct ReclaimOpportunity {
    pub unit: UnitId,
    pub position: Point2,
    pub metal: f64,
    pub energy: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuilderWorkEconomy {
    pub capacity: ResourceAmount,
    pub income_per_second: ResourceAmount,
    pub upkeep_per_second: ResourceAmount,
    pub committed_per_second: ResourceAmount,
    /// Explicit native repair resource factor. BAR-derived opening baseline is
    /// zero metal / zero energy; legacy MiniBAR controls may declare one/one.
    pub repair_cost_factor: ResourceAmount,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuilderWorkChoice {
    pub work: BuilderWorkKind,
    /// Furthest visible safe route waypoint, never an unproved direct fallback. Reissue
    /// movement/reselect until None, then submit the owned BuilderWork command.
    pub destination: Option<Point2>,
    pub reason: String,
}

/// Opt-in builder scheduling. Every field defaults to the frozen ACH-1123
/// behavior, so existing scenarios and recorded results are unchanged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BuilderScheduling {
    /// Reconsider useful work immediately after validated job readiness or a
    /// newly active owned builder, retaining ordinary periodic retries.
    #[serde(skip_serializing_if = "refill_disabled")]
    pub event_driven_refill: bool,
    /// ACH-1306: finite count of EXTRA off-cadence economic passes a completion
    /// wake may start under the Teacher investment policy. Absent keeps the
    /// refill/investment combination refused; learned policies stay refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub investment_refill_allowance: Option<u64>,
    /// Record each builder's idle reason whenever it changes, and the realized
    /// construction work clock. Diagnostics only: neither feeds fitness.
    pub record_diagnostics: bool,
    /// Price an unidentified current echo by the largest mobile weapon range in
    /// the actor's own public profiles instead of failing closed everywhere.
    pub local_unidentified_bound: bool,
    pub trip_budget: Option<TripBudget>,
    /// DEPRECATED, keep off. Withholding forecast cash was rejected by the user
    /// in favor of temporary native builder priority (ACH-1127); root removes it
    /// during ACH-1126 integration.
    pub reserve_ready_steps: bool,
    pub incremental_extractors: Option<IncrementalExtractors>,
}
fn refill_disabled(enabled: &bool) -> bool {
    !*enabled
}
impl BuilderScheduling {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn selection(&self) -> SelectionOptions {
        SelectionOptions {
            local_unidentified_bound: self.local_unidentified_bound,
            trip_budget: self.trip_budget,
        }
    }
}

/// Declared before any run; never tuned from outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TripBudget {
    /// Longest one-way route a utility trip may take, at the builder's speed.
    pub max_one_way_seconds: f64,
    /// A reclaim must return at least this much of either resource per second
    /// of round trip plus one second of work. Zero disables that channel's floor.
    #[serde(default)]
    pub min_reclaim_metal_per_second: f64,
    #[serde(default)]
    pub min_reclaim_energy_per_second: f64,
}

/// Extra extractors at actual public resource sites, appended to the plan only
/// after the initial build steps are all submitted.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncrementalExtractors {
    pub max_additional: usize,
    pub max_one_way_seconds: f64,
    /// The extractor must finish at least this long before the horizon.
    pub min_seconds_after_completion: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SelectionOptions {
    pub local_unidentified_bound: bool,
    pub trip_budget: Option<TripBudget>,
}

/// Why a builder was given nothing. Diagnostic only; never a reward.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum IdleReason {
    BusyPrimary,
    NotActiveBuilder,
    UnknownDefinition,
    NotCapableBuilder,
    MissingTerrain,
    MissingMovementClass,
    MissingObstacles,
    /// An unidentified current echo and no declared bound to price it with.
    UnidentifiedContact,
    InsideThreat,
    NoCandidate {
        assist_seen: usize,
        repair_seen: usize,
        reclaim_seen: usize,
        unaffordable: usize,
        unreachable: usize,
        over_budget: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    pub choice: Option<BuilderWorkChoice>,
    /// Set exactly when `choice` is None.
    pub idle: Option<IdleReason>,
}
impl Selection {
    fn idle(reason: IdleReason) -> Self {
        Self {
            choice: None,
            idle: Some(reason),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreatDisc {
    pub center: Point2,
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ThreatScan {
    Discs(Vec<ThreatDisc>),
    /// An unidentified (or unprofiled) current echo exists and no bound was given.
    UnboundedUnknown,
}

/// Largest weapon range among mobile armed profiles the actor already holds.
/// Derived from public profiles only, never from a contact's identity. None when
/// no such profile exists, in which case callers must keep failing closed.
pub fn unidentified_reach(snapshot: &ActorSnapshot) -> Option<f32> {
    snapshot
        .profiles
        .values()
        .filter(|p| p.role == UnitRole::Combat && p.speed > 0. && p.range > 0.)
        .map(|p| p.range)
        .fold(None, |best: Option<f32>, r| {
            Some(best.map_or(r, |b| b.max(r)))
        })
        .filter(|r| r.is_finite())
}

/// Reach discs around every current contact. Known identities use their own
/// profile range; an unknown one uses `unknown_reach` when supplied. Shared by
/// utility selection and construction safety so the two cannot disagree.
pub fn scan_threats(
    snapshot: &ActorSnapshot,
    body_radius: f32,
    unknown_reach: Option<f32>,
) -> Result<ThreatScan, CoreError> {
    scan_threats_with_capture(snapshot, body_radius, unknown_reach, None)
}

pub(super) fn scan_threats_with_capture(
    snapshot: &ActorSnapshot,
    body_radius: f32,
    unknown_reach: Option<f32>,
    mut capture: Option<&mut super::construction_safety_capture::SafetyThreatScan>,
) -> Result<ThreatScan, CoreError> {
    #[cfg(test)]
    safety_test_count(true);
    let mut discs = vec![];
    for contact in snapshot.current_contacts() {
        // An unidentified current echo has unknown weapon reach. Do not price
        // it with a guessed catalog identity or pretend that unknown is safe.
        use super::construction_safety_capture::SafetyRangeProvenance as P;
        let (range, provenance) = match snapshot.profile_for_contact(contact) {
            Some(profile) => (profile.range, P::IdentifiedActorProfile),
            None => match unknown_reach {
                Some(range) => (range, P::ProvidedUnknownBound),
                None => {
                    if let Some(trace) = capture.as_deref_mut() {
                        trace.original_contact(contact, None, P::UnboundedUnknown, None);
                    }
                    return Ok(ThreatScan::UnboundedUnknown);
                }
            },
        };
        if range > 0. {
            let reach = range + contact.position_error + body_radius + 32.;
            if !reach.is_finite() {
                return Err(CoreError::InvalidInput);
            }
            let disc = ThreatDisc { center: contact.position, radius: reach };
            if let Some(trace) = capture.as_deref_mut() {
                trace.original_contact(contact, Some(range), provenance, Some(&disc));
            }
            discs.push(disc);
        } else if let Some(trace) = capture.as_deref_mut() {
            trace.original_contact(contact, Some(range), provenance, None);
        }
    }
    Ok(ThreatScan::Discs(discs))
}

/// True when the segment stays outside every disc.
pub fn segment_clear(discs: &[ThreatDisc], a: Point2, b: Point2) -> bool {
    #[cfg(test)]
    safety_test_count(false);
    discs
        .iter()
        .all(|d| segment_distance(d.center, a, b) > d.radius)
}

struct Candidate {
    priority: u8,
    urgency: f64,
    length: f64,
    target: UnitId,
    choice: BuilderWorkChoice,
}

/// Construction is scheduled by the host first. Busy primary builders are
/// unavailable here; the host retains persistent helper leases and evidence.
/// This function proposes no resources or refunds and never changes ownership.
#[allow(clippy::too_many_arguments)]
pub fn select_builder_work(
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    builder: UnitId,
    busy_primary_ids: &BTreeSet<UnitId>,
    disclosed_reclaim: &[ReclaimOpportunity],
    unfinished_projects: &BTreeSet<UnitId>,
    economy: &BuilderWorkEconomy,
) -> Result<Option<BuilderWorkChoice>, CoreError> {
    select_builder_work_explained(
        snapshot,
        map,
        catalog,
        builder,
        busy_primary_ids,
        disclosed_reclaim,
        unfinished_projects,
        economy,
        SelectionOptions::default(),
    )
    .map(|selection| selection.choice)
}

/// Same policy as `select_builder_work`, with every no-work exit named and the
/// opt-in options applied. Default options reproduce the frozen behavior.
#[allow(clippy::too_many_arguments)]
pub fn select_builder_work_explained(
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    builder: UnitId,
    busy_primary_ids: &BTreeSet<UnitId>,
    disclosed_reclaim: &[ReclaimOpportunity],
    unfinished_projects: &BTreeSet<UnitId>,
    economy: &BuilderWorkEconomy,
    options: SelectionOptions,
) -> Result<Selection, CoreError> {
    snapshot.validate()?;
    if map.width != snapshot.map_size.x
        || map.depth != snapshot.map_size.z
        || !economy.capacity.valid()
        || !economy.income_per_second.valid()
        || !economy.upkeep_per_second.valid()
        || !economy.committed_per_second.valid()
        || !economy.repair_cost_factor.valid()
    {
        return Err(CoreError::InvalidInput);
    }
    let mut opportunities = BTreeMap::new();
    for opportunity in disclosed_reclaim {
        if !opportunity.position.finite()
            || opportunity.position.x < 0.
            || opportunity.position.z < 0.
            || opportunity.position.x > map.width
            || opportunity.position.z > map.depth
            || !ResourceAmount::new(opportunity.metal, opportunity.energy).valid()
        {
            return Err(CoreError::InvalidInput);
        }
        if let Some(old) = opportunities.insert(opportunity.unit, opportunity)
            && old != opportunity {
                return Err(CoreError::ConflictingRevision);
            }
    }
    if busy_primary_ids.contains(&builder) {
        return Ok(Selection::idle(IdleReason::BusyPrimary));
    }
    let Some(own) = snapshot
        .own(builder)
        .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
    else {
        return Ok(Selection::idle(IdleReason::NotActiveBuilder));
    };
    let Some((_, definition)) = catalog.get_by_name(&own.definition) else {
        return Ok(Selection::idle(IdleReason::UnknownDefinition));
    };
    let power = definition.strategic.build_speed;
    let distance = definition.strategic.build_distance;
    let radius = definition.movement.radius;
    if !definition.strategic.is_builder
        || !power.is_finite()
        || power <= 0.
        || !distance.is_finite()
        || distance <= 1.
        || !radius.is_finite()
        || radius <= 0.
    {
        return Ok(Selection::idle(IdleReason::NotCapableBuilder));
    }
    let Some(known) = snapshot.known_terrain.as_ref() else {
        return Ok(Selection::idle(IdleReason::MissingTerrain));
    };
    let service = known.service().map_err(|_| CoreError::InvalidInput)?;
    let Some(class) = snapshot.own_movement_classes.get(&builder) else {
        return Ok(Selection::idle(IdleReason::MissingMovementClass));
    };
    let Some(obstacles) = obstacles(snapshot, map, catalog, builder) else {
        return Ok(Selection::idle(IdleReason::MissingObstacles));
    };
    let unknown_reach = options
        .local_unidentified_bound
        .then(|| unidentified_reach(snapshot))
        .flatten();
    let threats = match scan_threats(snapshot, radius, unknown_reach)? {
        ThreatScan::Discs(discs) => discs,
        ThreatScan::UnboundedUnknown => {
            return Ok(Selection::idle(IdleReason::UnidentifiedContact));
        }
    };
    let safe = |a: Point2, b: Point2| segment_clear(&threats, a, b);
    if !safe(own.position, own.position) {
        return Ok(Selection::idle(IdleReason::InsideThreat));
    }
    let speed = f64::from(own.speed.min(definition.movement.max_speed));
    let mut seen = (0usize, 0usize, 0usize);
    let (mut unaffordable, mut unreachable, mut over_budget) = (0usize, 0usize, 0usize);
    let route = |position: Point2| -> Option<(Option<Point2>, f64)> {
        if own.position.distance(position) <= distance {
            if service
                .segment_with_obstacles_passable(
                    class,
                    own.position,
                    own.position,
                    radius,
                    &obstacles,
                )
                .ok()?
                == Some(true)
            {
                return Some((None, 0.));
            }
            return None;
        }
        if own.speed <= 0. || definition.movement.max_speed <= 0. {
            return None;
        }
        let bearing = (own.position.z - position.z).atan2(own.position.x - position.x);
        for offset in [
            0.0f32, 22.5, -22.5, 45., -45., 67.5, -67.5, 90., -90., 112.5, -112.5, 135., -135.,
            157.5, -157.5, 180.,
        ] {
            let angle = bearing + offset.to_radians();
            let goal = Point2::new(
                position.x + angle.cos() * (distance - 1.),
                position.z + angle.sin() * (distance - 1.),
            );
            if goal.x < radius
                || goal.z < radius
                || goal.x > map.width - radius
                || goal.z > map.depth - radius
            {
                continue;
            }
            let Ok(path) = service.route_with_constraints(
                class,
                own.position,
                goal,
                radius,
                &[],
                &obstacles,
                safe,
            ) else {
                continue;
            };
            let Some(next) = path.waypoints.iter().rev().copied().find(|p| {
                p.distance(own.position) > 0.5
                    && safe(own.position, *p)
                    && service
                        .segment_with_obstacles_passable(
                            class,
                            own.position,
                            *p,
                            radius,
                            &obstacles,
                        )
                        .ok()
                        == Some(Some(true))
            }) else {
                continue;
            };
            // Route output can begin at a grid center behind the realized
            // position. Replanning toward that start center each half-second
            // creates ping-pong. Advance along a proved clear route prefix,
            // with fresh full-body and disclosed-threat segment checks.
            // Preferred near-side angle first; accept the first fully safe
            // approach rather than solving sixteen redundant routes each tick.
            return Some((Some(next), path.length));
        }
        None
    };
    let cash = CashFlow {
        stocks: snapshot.resources,
        income_per_second: economy.income_per_second,
        upkeep_per_second: economy.upkeep_per_second,
        committed_per_second: economy.committed_per_second,
    };
    let affordable = |amount: ResourceAmount| -> Result<bool, CoreError> {
        // Truly free source repair consumes builder time, not resources, even
        // when an unrelated funded project is stalled. Nonzero costs use the
        // same shared one-second marginal cash forecast as construction help.
        if amount == ResourceAmount::default() {
            Ok(true)
        } else {
            cash.can_start(amount, 1.)
        }
    };
    let over_trip_budget = |length: f64| {
        options
            .trip_budget
            .is_some_and(|b| length > 0. && length / speed > b.max_one_way_seconds)
    };
    let mut choices = vec![];
    for target in snapshot
        .units
        .iter()
        .filter(|u| u.id != builder && u.health > 0.)
    {
        let Some((_, target_definition)) = catalog.get_by_name(&target.definition) else {
            continue;
        };
        let build_time = target_definition.strategic.build_time;
        if !build_time.is_finite() || build_time <= 0. {
            continue;
        }
        let (kind, priority, urgency, cost, reason) = if !target.active
            && unfinished_projects.contains(&target.id)
            && definition.strategic.can_assist
            && target_definition.strategic.can_be_assisted
        {
            let cost = work_cost(
                target_definition,
                f64::from(power / build_time),
                ResourceAmount::new(1., 1.),
            )?;
            seen.0 += 1;
            (
                BuilderWorkKind::Assist { target: target.id },
                0,
                0.,
                cost,
                "assist an observed unfinished owned frame; source power adds work and the shared marginal resource forecast is funded",
            )
        } else if target.active && target.health < target.max_health {
            if target.role == UnitRole::Combat
                && target.position.distance(own.position) > 2. * distance
            {
                let approaching = snapshot
                    .own_kinematics
                    .get(&target.id)
                    .and_then(|motion| motion.realized_velocity)
                    .is_some_and(|velocity| {
                        let closing = velocity.x * (own.position.x - target.position.x)
                            + velocity.z * (own.position.z - target.position.z);
                        closing.is_finite() && closing > 0.
                    });
                if !approaching {
                    continue;
                }
            }
            let fraction = f64::from(power / build_time)
                .min(f64::from(1. - target.health / target.max_health));
            let cost = work_cost(target_definition, fraction, economy.repair_cost_factor)?;
            seen.1 += 1;
            (
                BuilderWorkKind::Repair { target: target.id },
                1,
                f64::from(target.health / target.max_health),
                cost,
                "repair an observed damaged owned unit; source work rate and explicit repair resource factor apply",
            )
        } else {
            continue;
        };
        if !affordable(cost)? {
            unaffordable += 1;
            continue;
        }
        if let Some((destination, length)) = route(target.position) {
            if over_trip_budget(length) {
                over_budget += 1;
                continue;
            }
            choices.push(Candidate {
                priority,
                urgency,
                length,
                target: target.id,
                choice: BuilderWorkChoice {
                    work: kind,
                    destination,
                    reason: reason.into(),
                },
            });
        } else {
            unreachable += 1;
        }
    }
    let spare = ResourceAmount::new(
        (economy.capacity.metal - snapshot.resources.metal).max(0.),
        (economy.capacity.energy - snapshot.resources.energy).max(0.),
    );
    for opportunity in opportunities.values() {
        if snapshot.own(opportunity.unit).is_some()
            || opportunity.unit == builder
            || (opportunity.metal == 0. && opportunity.energy == 0.)
            || opportunity.metal > spare.metal
            || opportunity.energy > spare.energy
        {
            continue;
        }
        seen.2 += 1;
        if let Some((destination, length)) = route(opportunity.position) {
            if over_trip_budget(length) {
                over_budget += 1;
                continue;
            }
            if let Some(b) = options.trip_budget {
                // Round trip plus one second of work; each resource channel has
                // its own declared floor and no exchange rate is implied.
                let seconds = if length > 0. {
                    2. * length / speed + 1.
                } else {
                    1.
                };
                let channel = |amount: f64, floor: f64| amount > 0. && amount / seconds >= floor;
                if (b.min_reclaim_metal_per_second > 0. || b.min_reclaim_energy_per_second > 0.)
                    && !(channel(opportunity.metal, b.min_reclaim_metal_per_second)
                        || channel(opportunity.energy, b.min_reclaim_energy_per_second))
                {
                    over_budget += 1;
                    continue;
                }
            }
            let window = if length > 0. {
                (length / speed).max(1.)
            } else {
                1.
            };
            // Forecast can only reduce usable headroom. Future spending never
            // creates room or native cash in this eligibility test. Existing
            // safe reclaim keeps the same target/action as its remainder falls.
            let positive_metal = (economy.income_per_second.metal
                - economy.upkeep_per_second.metal
                - economy.committed_per_second.metal)
                .max(0.);
            let positive_energy = (economy.income_per_second.energy
                - economy.upkeep_per_second.energy
                - economy.committed_per_second.energy)
                .max(0.);
            let metal_fill = positive_metal * window;
            let energy_fill = positive_energy * window;
            if !metal_fill.is_finite() || !energy_fill.is_finite() {
                return Err(CoreError::InvalidInput);
            }
            if opportunity.metal > (spare.metal - metal_fill).max(0.)
                || opportunity.energy > (spare.energy - energy_fill).max(0.)
            {
                unaffordable += 1;
                continue;
            }
            choices.push(Candidate {priority:2,urgency:0.,length,target:opportunity.unit,
                choice:BuilderWorkChoice {work:BuilderWorkKind::Reclaim{target:opportunity.unit},destination,
                    reason:"reclaim an explicitly disclosed opportunity whose full metal and energy yield fit observed headroom after conservative travel/one-second income fill; no forecast is credited as cash".into()}});
        } else {
            unreachable += 1;
        }
    }
    choices.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.urgency.total_cmp(&b.urgency))
            .then_with(|| a.length.total_cmp(&b.length))
            .then_with(|| a.target.cmp(&b.target))
    });
    Ok(match choices.into_iter().next() {
        Some(candidate) => Selection {
            choice: Some(candidate.choice),
            idle: None,
        },
        None => Selection::idle(IdleReason::NoCandidate {
            assist_seen: seen.0,
            repair_seen: seen.1,
            reclaim_seen: seen.2,
            unaffordable,
            unreachable,
            over_budget,
        }),
    })
}

/// Inputs for `choose_incremental_extractor`. Everything is actor-legal: the
/// snapshot, the actor's own profiles, public resource sites and own history.
pub struct ExtractorContext<'a> {
    pub snapshot: &'a ActorSnapshot,
    pub catalog: &'a WorldCatalog,
    pub config: IncrementalExtractors,
    pub local_unidentified_bound: bool,
    pub busy: &'a BTreeSet<UnitId>,
    /// Public node indexes already built on, lost or rejected: never retried.
    pub tried: &'a BTreeSet<usize>,
    /// Positions already claimed by planned extractors.
    pub claimed: &'a [Point2],
    pub horizon_tick: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtractorOffer {
    pub builder: UnitId,
    pub builder_definition: String,
    pub node: usize,
    pub position: Point2,
    pub travel_seconds: f64,
}

/// Pick the nearest safe, timely public resource site for one idle builder, or
/// None. Cash and the lifetime ledger are checked by the caller's ordinary gate.
/// The lowest-power capable builder is used so the commander stays home.
pub fn choose_incremental_extractor(
    ctx: &ExtractorContext,
) -> Result<Option<ExtractorOffer>, CoreError> {
    let s = ctx.snapshot;
    let (Some(known), Some(extractor)) = (s.known_terrain.as_ref(), s.profiles.get("armmex"))
    else {
        return Ok(None);
    };
    let Some((builder, profile)) = s
        .units
        .iter()
        .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
        .filter(|u| !ctx.busy.contains(&u.id))
        .filter_map(|u| s.profiles.get(&u.definition).map(|p| (u, p)))
        .filter(|(_, p)| {
            p.build_options.iter().any(|o| o == "armmex") && p.build_power > 0. && p.speed > 0.
        })
        .min_by(|a, b| {
            a.1.build_power
                .total_cmp(&b.1.build_power)
                .then(a.0.id.cmp(&b.0.id))
        })
    else {
        return Ok(None);
    };
    let body = ctx
        .catalog
        .get_by_name(&builder.definition)
        .map_or(0., |(_, d)| d.movement.radius);
    let unknown_reach = ctx
        .local_unidentified_bound
        .then(|| unidentified_reach(s))
        .flatten();
    let ThreatScan::Discs(discs) = scan_threats(s, body, unknown_reach)? else {
        return Ok(None);
    };
    if !segment_clear(&discs, builder.position, builder.position) {
        return Ok(None);
    }
    let remaining = ctx.horizon_tick.saturating_sub(s.tick.0) as f64 / 30.;
    let work = extractor.build_time / profile.build_power;
    let mut best: Option<ExtractorOffer> = None;
    for (node, site) in known.metal_nodes.iter().enumerate() {
        let position = Point2::new(site.x, site.z);
        if !position.finite()
            || ctx.tried.contains(&node)
            || site.yield_value <= 0.
            || ctx.claimed.iter().any(|c| c.distance(position) < 160.)
            || s.units.iter().any(|u| u.position.distance(position) < 160.)
            || s.contacts
                .iter()
                .any(|c| c.position.distance(position) < 160. + c.position_error)
        {
            continue;
        }
        // Straight line with a fixed route allowance; the native route is final.
        let travel =
            f64::from(builder.position.distance(position)) * 1.25 / f64::from(profile.speed);
        if travel > ctx.config.max_one_way_seconds
            || travel + work + ctx.config.min_seconds_after_completion > remaining
            || discs
                .iter()
                .any(|d| d.center.distance(position) <= d.radius)
            || !segment_clear(&discs, builder.position, position)
        {
            continue;
        }
        if best.as_ref().is_none_or(|b| travel < b.travel_seconds) {
            best = Some(ExtractorOffer {
                builder: builder.id,
                builder_definition: builder.definition.clone(),
                node,
                position,
                travel_seconds: travel,
            });
        }
    }
    Ok(best)
}

fn work_cost(
    definition: &UnitDef,
    fraction: f64,
    factor: ResourceAmount,
) -> Result<ResourceAmount, CoreError> {
    let cost = ResourceAmount::new(
        f64::from(definition.metal_cost) * fraction * factor.metal,
        f64::from(definition.energy_cost) * fraction * factor.energy,
    );
    if !cost.valid() {
        Err(CoreError::InvalidInput)
    } else {
        Ok(cost)
    }
}

fn body(definition: &UnitDef, frame: bool) -> Option<f32> {
    let mut radius = definition.movement.radius;
    if definition.strategic.is_building || frame {
        radius = radius.max(
            f32::from(definition.strategic.footprint[0])
                .hypot(f32::from(definition.strategic.footprint[1]))
                * 8.,
        );
    }
    (radius.is_finite() && radius > 0.).then_some(radius)
}

fn obstacles(
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    builder: UnitId,
) -> Option<Vec<TerrainObstacle>> {
    let mut result = vec![];
    for feature in map
        .static_blockers
        .iter()
        .filter(|feature| feature.blocks_movement)
    {
        result.push(TerrainObstacle {
            center: Point2::new(
                (feature.min_x + feature.max_x) * 0.5,
                (feature.min_z + feature.max_z) * 0.5,
            ),
            radius: (feature.max_x - feature.min_x).hypot(feature.max_z - feature.min_z) * 0.5,
        });
    }
    for unit in snapshot
        .units
        .iter()
        .filter(|u| u.id != builder && u.health > 0.)
    {
        let (_, definition) = catalog.get_by_name(&unit.definition)?;
        result.push(TerrainObstacle {
            center: unit.position,
            radius: body(definition, !unit.active)?,
        });
    }
    for contact in &snapshot.contacts {
        let Some((_, definition)) = contact
            .identity
            .as_deref()
            .and_then(|name| catalog.get_by_name(name))
        else {
            continue;
        };
        if contact.current() || definition.strategic.is_building {
            result.push(TerrainObstacle {
                center: contact.position,
                radius: body(definition, false)? + contact.position_error,
            });
        }
    }
    Some(result)
}

fn segment_distance(point: Point2, start: Point2, end: Point2) -> f32 {
    let dx = end.x - start.x;
    let dz = end.z - start.z;
    let length = dx * dx + dz * dz;
    let t = if length > 0. {
        ((point.x - start.x) * dx + (point.z - start.z) * dz) / length
    } else {
        0.
    }
    .clamp(0., 1.);
    point.distance(Point2::new(start.x + t * dx, start.z + t * dz))
}

#[cfg(test)]
std::thread_local! { static SAFETY_TEST_CALLS: std::cell::Cell<(u64, u64)> = const { std::cell::Cell::new((0, 0)) }; }
#[cfg(test)]
fn safety_test_count(scan: bool) {
    SAFETY_TEST_CALLS.with(|counts| { let (a,b) = counts.get(); counts.set((a + u64::from(scan), b + u64::from(!scan))); });
}
#[cfg(test)]
pub(super) fn safety_test_calls(reset: bool) -> (u64, u64) {
    SAFETY_TEST_CALLS.with(|counts| { let value = counts.get(); if reset { counts.set((0,0)); } value })
}
