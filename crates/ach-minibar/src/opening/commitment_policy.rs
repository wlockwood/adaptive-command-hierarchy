//! Strategy-authorized ranking of NEW force only. No mission/lease mutations.
use super::*;
use crate::opening::{
    CommitmentAsset, CommitmentExposure, CommitmentExposureKind, ConstructionRiskObserver,
};
use ach_core::strategic_opening::StrategicPosture;
use minibar::{CompiledMap, WorldCatalog};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommitmentChoice {
    pub tick: Tick,
    pub parent_epoch: Option<u64>,
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub target: Option<UnitId>,
    pub primary_factory: Option<UnitId>,
    pub base_priority: u8,
    pub effective_new_allocation_priority: u8,
    pub desired_source_value: f64,
    pub raw_ready_shortfall: Option<f64>,
    pub ready_ground_source_value: Option<f64>,
    /// Positively known ground credit already leased, including reset pending.
    /// This is a nominal scheduling commitment, never reset-ready strength.
    pub nominal_ground_commitment: f64,
    pub reset_pending_nominal_ground_commitment: f64,
    /// Historical membership count; live/lost/unavailable are separate below.
    pub assigned_members: usize,
    pub live_assigned_members: usize,
    pub reset_pending_members: usize,
    pub certified_destroyed_members: usize,
    pub unavailable_members: usize,
    pub exposure: Option<CommitmentExposure>,
    pub evidence_expires: Tick,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningCommitmentReport {
    pub primary_factory: Option<UnitId>,
    pub current: Vec<CommitmentChoice>,
    pub history: Vec<CommitmentChoice>,
    pub history_truncated: bool,
    pub authority: String,
    pub bounded_input_fallback: Option<String>,
}
pub(super) struct CommitmentPolicy {
    observer: ConstructionRiskObserver,
    primary: Option<UnitId>,
    quiet_since: BTreeMap<(PlatoonId, MissionKey, Option<UnitId>), Tick>,
    current: BTreeMap<PlatoonId, CommitmentChoice>,
    pub(super) history: Vec<CommitmentChoice>,
    truncated: bool,
    last_tick: Option<Tick>,
    bounded_input_fallback: Option<String>,
}
#[derive(Clone)]
struct Objective {
    platoon: PlatoonId,
    mission: MissionKey,
    target: Option<UnitId>,
    kind: MissionKind,
    base_priority: u8,
    desired: f64,
    expires: Tick,
    gap: Option<f64>,
    ready: Option<f64>,
    nominal: f64,
    pending_nominal: f64,
    members: usize,
    live: usize,
    reset: usize,
    destroyed: usize,
    unavailable: usize,
    approach: f32,
    raid_eligible: bool,
}

impl CommitmentPolicy {
    fn new(map: Arc<CompiledMap>, catalog: Arc<WorldCatalog>) -> Self {
        Self {
            observer: ConstructionRiskObserver::new(map, catalog),
            primary: None,
            quiet_since: BTreeMap::new(),
            current: BTreeMap::new(),
            history: vec![],
            truncated: false,
            last_tick: None,
            bounded_input_fallback: None,
        }
    }
    fn report(&self) -> OpeningCommitmentReport {
        OpeningCommitmentReport{primary_factory:self.primary,current:self.current.values().cloned().collect(),history:self.history.clone(),
            history_truncated:self.truncated,bounded_input_fallback:self.bounded_input_fallback.clone(),authority:"explicit per-side Strategy selective_commitment config; existing valid intent; partial-observation exposure accepted".into()}
    }
    fn priority(&self, id: PlatoonId, mission: MissionKey, tick: Tick) -> Option<u8> {
        self.current
            .get(&id)
            .filter(|v| v.tick == tick && v.mission == mission)
            .map(|v| v.effective_new_allocation_priority)
    }
    fn evaluate(
        &mut self,
        s: &ActorSnapshot,
        objectives: Vec<Objective>,
        intent: Option<&StrategicIntent>,
        losses: Option<&ach_core::own_lifecycle::OwnLossLedger>,
    ) -> Result<(), CoreError> {
        s.validate()?;
        if self.last_tick.is_some_and(|last| s.tick < last) {
            return Err(CoreError::StaleRevision);
        }
        let consecutive = self
            .last_tick
            .is_none_or(|last| s.tick == last || s.tick.0 == last.0.saturating_add(1));
        if !consecutive {
            self.quiet_since.clear();
        }
        self.last_tick = Some(s.tick);
        if objectives.len() > 32 {
            self.current.clear();
            self.quiet_since.clear();
            self.bounded_input_fallback =
                Some("objective_bound; baseline allocation retained".into());
            return Ok(());
        }
        self.bounded_input_fallback = None;
        if self
            .primary
            .is_some_and(|id| losses.is_some_and(|l| l.is_destroyed(id)))
        {
            self.primary = None;
        }
        if self.primary.is_none() {
            self.primary = s
                .units
                .iter()
                .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
                .map(|u| u.id)
                .min();
        }
        let primary_known = self.primary.is_some_and(|id| {
            s.own(id)
                .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
        });
        let intent = intent.filter(|i| i.validate(s.tick).is_ok());
        let active = intent.is_some_and(|i| {
            matches!(
                i.posture,
                StrategicPosture::ReinforceDefense | StrategicPosture::ApplyPressure
            )
        });
        let bands = intent.and_then(|i| {
            let raid = i.raid_priority;
            if !(1..=218).contains(&raid) {
                return None;
            }
            let high = i.defense_priority.max(raid.checked_add(1)?);
            (high < 220).then_some((high, raid, i.defense_priority.min(raid - 1)))
        });
        let selected_raid = objectives
            .iter()
            .filter(|o| {
                o.kind == MissionKind::Raid && o.raid_eligible && o.gap.is_some_and(|g| g > 0.)
            })
            .map(|o| o.platoon)
            .min();
        // Reuse only exact-asset danger facts across duplicate obligations;
        // force demand and independent mission truth are never shared.
        let mut asset_radii = BTreeMap::<UnitId, f32>::new();
        for o in objectives.iter().filter(|o| o.kind == MissionKind::Defend) {
            if let Some(unit) = o.target {
                asset_radii
                    .entry(unit)
                    .and_modify(|r| *r = r.max(o.approach))
                    .or_insert(o.approach);
            }
        }
        let assets = asset_radii
            .into_iter()
            .map(|(unit, approach_radius)| CommitmentAsset {
                unit,
                approach_radius,
            })
            .collect::<Vec<_>>();
        let exposures = self.observer.commitment_exposure(s, &assets)?;
        let mut next = BTreeMap::new();
        let mut live = BTreeSet::new();
        for o in objectives {
            let key = (o.platoon, o.mission, o.target);
            live.insert(key);
            let quiet = o
                .target
                .and_then(|id| exposures.get(&id))
                .is_some_and(|e| e.kind == CommitmentExposureKind::ObservedQuiet);
            if quiet {
                self.quiet_since.entry(key).or_insert(s.tick);
            } else {
                self.quiet_since.remove(&key);
            }
            let mut priority = o.base_priority;
            let reason = if !active {
                "parent_mode_inactive"
            } else if bands.is_none() {
                "priority_bands_unavailable"
            } else if selected_raid.is_none() {
                "no_competing_legal_raid"
            } else if o.kind == MissionKind::Raid {
                if Some(o.platoon) == selected_raid {
                    priority = bands.unwrap().1;
                    "one_legal_raid"
                } else {
                    "raid_not_selected_or_unknown"
                }
            } else if o.kind != MissionKind::Defend {
                "ordinary_noncombat_objective"
            } else if o.target == self.primary {
                priority = bands.unwrap().0;
                "primary_factory"
            } else if !primary_known {
                priority = bands.unwrap().0;
                "primary_factory_uncertain"
            } else if o.gap.is_none() {
                priority = bands.unwrap().0;
                "readiness_unknown"
            } else if !quiet {
                priority = bands.unwrap().0;
                if o.target
                    .and_then(|id| exposures.get(&id))
                    .is_some_and(|e| e.kind == CommitmentExposureKind::Threatened)
                {
                    "currently_threatened"
                } else {
                    "threat_facts_uncertain"
                }
            } else if o.gap.is_some_and(|g| g <= 0.) {
                "ready_demand_satisfied"
            } else if self
                .quiet_since
                .get(&key)
                .is_some_and(|first| s.tick.0.saturating_sub(first.0) >= 30)
            {
                priority = bands.unwrap().2;
                "quiet_understrength_reinforcement_deferred"
            } else {
                "quiet_hysteresis"
            };
            let row = CommitmentChoice {
                tick: s.tick,
                parent_epoch: intent.map(|i| i.epoch),
                platoon: o.platoon,
                mission: o.mission,
                target: o.target,
                primary_factory: self.primary,
                base_priority: o.base_priority,
                effective_new_allocation_priority: priority,
                desired_source_value: o.desired,
                raw_ready_shortfall: o.gap,
                ready_ground_source_value: o.ready,
                nominal_ground_commitment: o.nominal,
                reset_pending_nominal_ground_commitment: o.pending_nominal,
                assigned_members: o.members,
                live_assigned_members: o.live,
                reset_pending_members: o.reset,
                certified_destroyed_members: o.destroyed,
                unavailable_members: o.unavailable,
                exposure: o.target.and_then(|id| exposures.get(&id)).cloned(),
                evidence_expires: Tick(s.tick.0.saturating_add(30))
                    .min(o.expires)
                    .min(intent.map_or(Tick(s.tick.0.saturating_add(30)), |i| i.valid_until)),
                reason: reason.into(),
            };
            let changed = self.current.get(&row.platoon).is_none_or(|old| {
                old.mission != row.mission
                    || old.reason != row.reason
                    || old.effective_new_allocation_priority
                        != row.effective_new_allocation_priority
                    || old.primary_factory != row.primary_factory
            });
            if changed {
                if self.history.len() < 256 {
                    self.history.push(row.clone())
                } else {
                    self.truncated = true
                }
            }
            next.insert(row.platoon, row);
        }
        self.quiet_since.retain(|key, _| live.contains(key));
        self.current = next;
        Ok(())
    }
}

impl OpeningOperations {
    pub(crate) fn configure_selective_commitment(
        &mut self,
        map: Arc<CompiledMap>,
        catalog: Arc<WorldCatalog>,
    ) {
        self.commitment = Some(CommitmentPolicy::new(map, catalog));
    }
    pub fn commitment_report(&self) -> Option<OpeningCommitmentReport> {
        self.commitment.as_ref().map(CommitmentPolicy::report)
    }
    pub(super) fn refresh_commitment(
        &mut self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
    ) -> Result<(), CoreError> {
        let Some(mut policy) = self.commitment.take() else {
            return Ok(());
        };
        let result = {
            let mut objectives = vec![];
            for (id, order, status, _) in team.missions() {
                if self.is_construction_guard(id)
                    || status.terminal()
                    || s.tick >= order.deadline.min(order.expires)
                {
                    continue;
                }
                let Some(spec) = self.specs.get(&id) else {
                    continue;
                };
                let members = team.assignments().members(Some(id));
                let ready = members
                    .iter()
                    .try_fold(0., |sum, u| {
                        Some(sum + self.ready_source_value(team, s, *u)?)
                    })
                    .filter(|v| v.is_finite() && *v >= 0.);
                let gap = ready.and_then(|v| {
                    let gap = (spec.desired_combat_value - v).max(0.);
                    gap.is_finite().then_some(gap)
                });
                let live = members
                    .iter()
                    .filter_map(|id| s.own(*id))
                    .filter(|u| u.active && u.health > 0.)
                    .count();
                let destroyed = members
                    .iter()
                    .filter(|id| {
                        s.own(**id).is_none()
                            && self
                                .supply_readiness
                                .as_ref()
                                .is_some_and(|f| f.losses.is_destroyed(**id))
                    })
                    .count();
                let nominal = members
                    .iter()
                    .filter_map(|id| s.own(*id))
                    .filter_map(|u| self.ordinary_ground_value(u, s))
                    .sum();
                let pending_nominal = members
                    .iter()
                    .filter(|id| !team.opening_member_ready(**id))
                    .filter_map(|id| s.own(*id))
                    .filter_map(|u| self.ordinary_ground_value(u, s))
                    .sum();
                let raid_eligible = order.kind == MissionKind::Raid
                    && order.target.is_some_and(|id| {
                        s.current_contacts()
                            .find(|c| {
                                c.id == id
                                    && c.visibility == Visibility::LineOfSight
                                    && c.age_seconds <= 1. / 30.
                            })
                            .and_then(|c| s.profile_for_contact(c))
                            .is_some_and(|p| {
                                p.combat.ground_movement
                                    || matches!(p.role, UnitRole::Factory | UnitRole::Structure)
                            })
                    });
                objectives.push(Objective {
                    platoon: id,
                    mission: order.key(),
                    target: order.target,
                    kind: order.kind,
                    base_priority: spec.priority,
                    desired: spec.desired_combat_value,
                    expires: order.deadline.min(order.expires),
                    gap,
                    ready,
                    nominal,
                    pending_nominal,
                    members: members.len(),
                    live,
                    reset: members
                        .iter()
                        .filter(|u| {
                            s.own(**u).is_some_and(|own| own.active && own.health > 0.)
                                && !team.opening_member_ready(**u)
                        })
                        .count(),
                    destroyed,
                    unavailable: members.len().saturating_sub(live + destroyed),
                    approach: spec.objective_region.radius,
                    raid_eligible,
                });
            }
            policy.evaluate(
                s,
                objectives,
                self.active_strategic_intent(s.tick),
                self.supply_readiness.as_ref().map(|f| &f.losses),
            )
        };
        self.commitment = Some(policy);
        result
    }
    pub(super) fn new_allocation_priority(
        &self,
        id: PlatoonId,
        mission: MissionKey,
        base: u8,
        tick: Tick,
    ) -> u8 {
        self.commitment
            .as_ref()
            .and_then(|p| p.priority(id, mission, tick))
            .unwrap_or(base)
    }
    pub(super) fn ordinary_allocation_specs(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
    ) -> Vec<PlatoonSpec> {
        let mut result = self
            .specs
            .values()
            .filter(|p| !self.is_construction_guard(p.id))
            .cloned()
            .collect::<Vec<_>>();
        if self.commitment.is_some() {
            let missions = team.missions();
            for spec in &mut result {
                if let Some((_, mission, _, _)) = missions.iter().find(|(id, ..)| *id == spec.id) {
                    spec.priority =
                        self.new_allocation_priority(spec.id, mission.key(), spec.priority, s.tick);
                }
            }
        }
        let learned = self.learned_override();
        if learned.is_some() {
            let missions = team.missions();
            let reserve = team.assignments().members(None);
            result.retain(|p| {
                p.settings.mission != MissionKind::Raid
                    || self.learned_selects(p.settings.mission, p.settings.target, s)
                    || missions
                        .iter()
                        .find(|(id, ..)| *id == p.id)
                        .is_some_and(|(_, m, ..)| {
                            reserve
                                .iter()
                                .any(|u| {
                                    self.bound_supply_missions
                                        .get(u)
                                        .is_some_and(|binding| binding.mission == m.key())
                                })
                        })
            });
        }
        result.sort_by_key(|p| (
            !learned.is_some_and(|learned| learned.selects(p.settings.mission, p.settings.target)),
            std::cmp::Reverse(p.priority),
            p.id,
        ));
        result
    }
}

#[cfg(test)]
mod commitment_policy_tests {
    use super::*;
    #[test]
    fn thirty_two_defenses_plus_raid_fall_back_without_aborting_the_episode() {
        let (map, catalog) = super::super::commitment_policy_tests::sources();
        let (ops, _, mut s) = super::super::commitment_policy_tests::fixture();
        let template = s.own(UnitId(2)).unwrap().clone();
        for i in 2..=32 {
            let mut asset = template.clone();
            asset.id = UnitId(1000 + i);
            asset.position = Point2::new(400. + i as f32 * 80., 1000.);
            s.units.push(asset);
        }
        let mut policy = CommitmentPolicy::new(map, catalog);
        let objectives = (1..=33)
            .map(|i| Objective {
                platoon: PlatoonId(i),
                mission: MissionKey {
                    id: MissionId(i),
                    revision: 1,
                },
                target: Some(if i == 33 {
                    UnitId(900)
                } else if i == 1 {
                    UnitId(1)
                } else {
                    UnitId(1000 + i)
                }),
                kind: if i == 33 {
                    MissionKind::Raid
                } else {
                    MissionKind::Defend
                },
                base_priority: 200,
                desired: 100.,
                expires: Tick(900),
                gap: Some(100.),
                ready: Some(0.),
                nominal: 0.,
                pending_nominal: 0.,
                members: 0,
                live: 0,
                reset: 0,
                destroyed: 0,
                unavailable: 0,
                approach: 350.,
                raid_eligible: true,
            })
            .collect();
        assert!(
            policy
                .evaluate(&s, objectives, ops.strategic_intent.as_ref(), None)
                .is_ok(),
            "bounded policy cannot abort a valid growing game"
        );
        assert!(policy.current.is_empty());
        assert!(policy.report().bounded_input_fallback.is_some());
    }

    #[test]
    fn changed_target_or_mission_key_restarts_the_quiet_window() {
        let (map, catalog) = super::super::commitment_policy_tests::sources();
        let (ops, _, mut s) = super::super::commitment_policy_tests::fixture();
        let mut other = s.own(UnitId(2)).unwrap().clone();
        other.id = UnitId(99);
        other.position = Point2::new(1800., 400.);
        s.units.push(other);
        let make = |target, revision| {
            vec![
                Objective {
                    platoon: PlatoonId(2),
                    mission: MissionKey {
                        id: MissionId(2),
                        revision,
                    },
                    target: Some(target),
                    kind: MissionKind::Defend,
                    base_priority: 200,
                    desired: 100.,
                    expires: Tick(900),
                    gap: Some(100.),
                    ready: Some(0.),
                    nominal: 0.,
                    pending_nominal: 0.,
                    members: 0,
                    live: 0,
                    reset: 0,
                    destroyed: 0,
                    unavailable: 0,
                    approach: 350.,
                    raid_eligible: false,
                },
                Objective {
                    platoon: PlatoonId(3),
                    mission: MissionKey {
                        id: MissionId(3),
                        revision: 1,
                    },
                    target: Some(UnitId(900)),
                    kind: MissionKind::Raid,
                    base_priority: 100,
                    desired: 200.,
                    expires: Tick(900),
                    gap: Some(200.),
                    ready: Some(0.),
                    nominal: 0.,
                    pending_nominal: 0.,
                    members: 0,
                    live: 0,
                    reset: 0,
                    destroyed: 0,
                    unavailable: 0,
                    approach: 350.,
                    raid_eligible: true,
                },
            ]
        };
        let mut policy = CommitmentPolicy::new(map, catalog);
        for tick in 0..=30 {
            s.tick = Tick(tick);
            policy
                .evaluate(&s, make(UnitId(2), 1), ops.strategic_intent.as_ref(), None)
                .unwrap();
        }
        assert_eq!(
            policy.current[&PlatoonId(2)].effective_new_allocation_priority,
            99
        );
        s.tick = Tick(31);
        policy
            .evaluate(&s, make(UnitId(99), 1), ops.strategic_intent.as_ref(), None)
            .unwrap();
        assert_eq!(
            policy.current[&PlatoonId(2)].effective_new_allocation_priority,
            200
        );
        for tick in 32..=61 {
            s.tick = Tick(tick);
            policy
                .evaluate(&s, make(UnitId(99), 1), ops.strategic_intent.as_ref(), None)
                .unwrap();
        }
        assert_eq!(
            policy.current[&PlatoonId(2)].effective_new_allocation_priority,
            99
        );
        s.tick = Tick(62);
        policy
            .evaluate(&s, make(UnitId(99), 2), ops.strategic_intent.as_ref(), None)
            .unwrap();
        assert_eq!(
            policy.current[&PlatoonId(2)].effective_new_allocation_priority,
            200
        );
    }
}
