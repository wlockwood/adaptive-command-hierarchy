//! Frozen selector for ordinary opening objectives. Existing mission and supply
//! executors retain authority over every allocation and dispatch.
use super::*;
use crate::opening::operations_candidates::{
    Feasibility, ObjectiveSource, ProductionFact, ShortfallClass,
};
use ach_core::capability_supply::{Capability, ProductRequirements};
use ach_core::operations_policy::{
    self as policy, OperationsPolicyContext, OperationsPolicyDecision, OperationsRng,
};
use ach_core::operations_ranking::{ObjectiveId, ObjectiveKind};
use ach_core::platoon_policy::PolicyBehavior;
use ach_core::policy::DensePolicy;

const POLL_TICKS: u64 = 30;

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct MultiwaveOperationsPoll {
    pub tick: Tick,
    pub inputs: Vec<f32>,
    pub mask: [bool; policy::ACTION_COUNT],
    pub baseline: usize,
    pub action: usize,
    pub selected_objective: Option<ObjectiveId>,
    /// The chosen objective changed the selector's authority for this poll.
    pub overrides_script: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe_action: Option<usize>,
    pub probe_applied: bool,
}

struct MultiwaveOperations {
    probe: Option<(Tick, usize)>,
    polls: Vec<MultiwaveOperationsPoll>,
}

impl MultiwaveOperations {
    fn new(probe: Option<(Tick, usize)>) -> Self {
        Self {
            probe,
            polls: Vec::new(),
        }
    }

    fn record(
        &mut self,
        context: &OperationsPolicyContext,
        mut decision: OperationsPolicyDecision,
        rng: &mut OperationsRng,
    ) -> Result<OperationsPolicyDecision, CoreError> {
        let probe_action = self
            .probe
            .filter(|(tick, _)| *tick == context.tick)
            .map(|(_, action)| action);
        let probe_applied = probe_action.is_some_and(|action| decision.mask[action]);
        if let Some(action) = probe_action.filter(|_| probe_applied) {
            // Evaluate using the normal slot resolution so the selected
            // objective, logits, and policy record all describe the same act.
            let mut probe = policy::zeroed_model(0)?;
            probe.parameters[action * (policy::FEATURE_COUNT + 1)] = policy::IDENTITY_MARGIN;
            decision =
                policy::decide_operations_action(&probe, context, PolicyBehavior::Greedy, rng)?;
        }
        if self.probe.is_some_and(|(tick, _)| tick <= context.tick) {
            self.probe = None;
        }
        self.polls.push(MultiwaveOperationsPoll {
            tick: decision.tick,
            inputs: decision.inputs.clone(),
            mask: decision.mask,
            baseline: decision.teacher_action,
            action: decision.action,
            selected_objective: decision.selected_objective,
            overrides_script: decision.action != decision.teacher_action,
            probe_action,
            probe_applied,
        });
        Ok(decision)
    }
}

#[cfg(test)]
mod multiwave_tests {
    use super::*;
    use ach_core::operations_ranking::ObjectiveCandidate;

    fn context(tick: u64) -> OperationsPolicyContext {
        OperationsPolicyContext {
            tick: Tick(tick),
            horizon_ticks: 18_000,
            available_force_value: 500.,
            defense_priority: 120,
            raid_priority: 180,
            active_defend_missions: 1,
            active_raid_present: false,
            pending_supply_requests: 0,
            recent_delivery_arrived: false,
            recent_report_at_risk: false,
            anonymous_or_stale_contacts: 0,
            producible_capabilities: BTreeSet::new(),
            candidates: vec![ObjectiveCandidate {
                id: ObjectiveId(20),
                kind: ObjectiveKind::Raid,
                strategic_value: 1000.,
                critical_defense_urgency: 0,
                protected_asset: None,
                deadline: Tick(18_000),
                required_force_value: 300.,
                required_capabilities: vec![Capability::GroundCombat],
                matched_capabilities: vec![Capability::GroundCombat],
                travel_eta_seconds: Some(10.),
                delivery_eta_seconds: Some(5.),
                route_known_feasible: Some(true),
                enemy_identity_known: true,
                known_threat_value: 100.,
                abandonment_cost: 0.,
            }],
            ranking_config: Default::default(),
        }
    }

    #[test]
    fn multiwave_probe_changes_only_the_requested_eligible_poll() {
        let model = policy::identity_model().unwrap();
        let mut rng = OperationsRng::new(7);
        let mut capture =
            MultiwaveOperations::new(Some((Tick(6_000), policy::ACTION_DEFEND_URGENT)));
        for tick in [5_970, 6_000, 6_000, 6_030] {
            let mut ctx = context(tick);
            ctx.candidates.push(ObjectiveCandidate {
                id: ObjectiveId(10),
                kind: ObjectiveKind::DefendAsset,
                protected_asset: Some(UnitId(10)),
                ..ctx.candidates[0].clone()
            });
            let baseline =
                policy::decide_operations_action(&model, &ctx, PolicyBehavior::Greedy, &mut rng)
                    .unwrap();
            assert_eq!(baseline.action, policy::ACTION_RAID_PRIMARY);
            let decision = capture.record(&ctx, baseline, &mut rng).unwrap();
            decision.validate().unwrap();
        }
        let polls = capture.polls;
        assert_eq!(
            polls.iter().map(|poll| poll.action).collect::<Vec<_>>(),
            [
                policy::ACTION_RAID_PRIMARY,
                policy::ACTION_DEFEND_URGENT,
                policy::ACTION_RAID_PRIMARY,
                policy::ACTION_RAID_PRIMARY,
            ]
        );
        assert_eq!(
            polls
                .iter()
                .map(|poll| poll.probe_applied)
                .collect::<Vec<_>>(),
            [false, true, false, false]
        );
        assert!(polls[1].overrides_script);
        assert_eq!(polls[1].selected_objective, Some(ObjectiveId(10)));
    }

    #[test]
    fn multiwave_probe_never_dispatches_a_masked_action() {
        let model = policy::identity_model().unwrap();
        let mut rng = OperationsRng::new(7);
        let mut capture =
            MultiwaveOperations::new(Some((Tick(6_000), policy::ACTION_DEFEND_SECONDARY)));
        let ctx = context(6_000);
        let baseline =
            policy::decide_operations_action(&model, &ctx, PolicyBehavior::Greedy, &mut rng)
                .unwrap();
        let decision = capture.record(&ctx, baseline.clone(), &mut rng).unwrap();
        assert_eq!(decision, baseline);
        assert_eq!(
            capture.polls[0].probe_action,
            Some(policy::ACTION_DEFEND_SECONDARY)
        );
        assert!(!capture.polls[0].probe_applied);
    }

    #[test]
    fn multiwave_probe_does_not_move_a_missed_tick_to_the_next_poll() {
        let mut capture = MultiwaveOperations::new(Some((Tick(6_000), policy::ACTION_DEFER)));
        let ctx = context(6_001);
        let baseline = policy::baseline_decision(&ctx).unwrap();
        let decision = capture
            .record(&ctx, baseline.clone(), &mut OperationsRng::new(7))
            .unwrap();
        assert_eq!(decision, baseline);
        assert_eq!(capture.polls[0].probe_action, None);
        assert!(!capture.polls[0].probe_applied);
        assert_eq!(capture.probe, None);
    }
}

pub(super) struct LearnedOperations {
    model: DensePolicy,
    rng: OperationsRng,
    multiwave: Option<MultiwaveOperations>,
    last_poll: Option<Tick>,
    surplus_poll: Option<Tick>,
    selected: Option<(ObjectiveKind, ObjectiveSource)>,
    overrides_script: bool,
    pub(super) production: BTreeMap<Capability, ProductionFact>,
    pub(super) pending_by_platoon: BTreeMap<PlatoonId, f64>,
    supply_funded: bool,
    pending: u32,
    arrived: bool,
    at_risk: bool,
}

impl LearnedOperations {
    fn regular_poll_due(&self, tick: Tick) -> bool {
        self.last_poll
            .is_none_or(|last| tick.0.saturating_sub(last.0) >= POLL_TICKS)
    }

    pub(super) fn selects(&self, kind: MissionKind, target: Option<UnitId>) -> bool {
        matches!((self.selected, kind, target),
            (Some((ObjectiveKind::DefendAsset, ObjectiveSource::OwnAsset(id))), MissionKind::Defend, Some(target))
            | (Some((ObjectiveKind::Raid, ObjectiveSource::Contact(id))), MissionKind::Raid, Some(target))
            if id == target)
    }

    pub(super) fn recon_selected(&self) -> bool {
        matches!(self.selected, Some((ObjectiveKind::Recon, _)))
    }
}

impl OpeningOperations {
    pub(crate) fn set_learned_policy(&mut self, model: DensePolicy) -> Result<(), CoreError> {
        policy::validate_model(&model)?;
        self.learned = Some(LearnedOperations {
            model,
            rng: OperationsRng::new(self.config.seed),
            multiwave: None,
            last_poll: None,
            surplus_poll: None,
            selected: None,
            overrides_script: false,
            production: BTreeMap::new(),
            pending_by_platoon: BTreeMap::new(),
            supply_funded: false,
            pending: 0,
            arrived: false,
            at_risk: false,
        });
        Ok(())
    }

    pub(crate) fn configure_multiwave_probe(
        &mut self,
        probe: Option<(Tick, usize)>,
    ) -> Result<(), CoreError> {
        if probe.is_some_and(|(tick, action)| {
            tick >= self.config.deadline || action >= policy::ACTION_COUNT
        }) {
            return Err(CoreError::InvalidInput);
        }
        let learned = self.learned.as_mut().ok_or(CoreError::Missing)?;
        if learned.last_poll.is_some() || learned.multiwave.is_some() {
            return Err(CoreError::ConflictingRevision);
        }
        learned.multiwave = Some(MultiwaveOperations::new(probe));
        Ok(())
    }

    pub(crate) fn multiwave_polls(&self) -> &[MultiwaveOperationsPoll] {
        self.learned
            .as_ref()
            .and_then(|learned| learned.multiwave.as_ref())
            .map_or(&[], |multiwave| multiwave.polls.as_slice())
    }

    pub(crate) fn learned_poll_due(&self, tick: Tick) -> bool {
        self.learned.as_ref().is_some_and(|p| {
            tick < self.config.deadline
                && (p.regular_poll_due(tick) || p.surplus_poll == Some(tick))
        })
    }

    pub(crate) fn request_surplus_poll(&mut self, tick: Tick) {
        if let Some(learned) = &mut self.learned {
            learned.surplus_poll = Some(tick);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "Capture the current supply and delivery observations together.")]
    pub(crate) fn observe_learned_supply(
        &mut self,
        s: &ActorSnapshot,
        products: &[ProductRequirements],
        supply_funded: bool,
        pending: u32,
        arrived: bool,
        at_risk: bool,
        pending_by_platoon: BTreeMap<PlatoonId, f64>,
    ) {
        let Some(learned) = &mut self.learned else {
            return;
        };
        learned.supply_funded = supply_funded;
        learned.pending = pending;
        learned.arrived = arrived;
        learned.at_risk = at_risk;
        learned.pending_by_platoon = pending_by_platoon;
        learned.production.clear();
        let active: BTreeSet<_> = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.)
            .map(|u| u.definition.as_str())
            .collect();
        for factory in s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
        {
            let Some(profile) = s
                .profiles
                .get(&factory.definition)
                .filter(|p| p.build_power > 0.)
            else {
                continue;
            };
            for product in products
                .iter()
                .filter(|p| profile.build_options.contains(&p.definition))
            {
                let Some(required) = &product.required_active_definitions else {
                    continue;
                };
                if required.iter().any(|name| !active.contains(name.as_str())) {
                    continue;
                }
                let Some(unit) = s.profiles.get(&product.definition) else {
                    continue;
                };
                let seconds = unit.build_time / profile.build_power;
                if !seconds.is_finite() || seconds <= 0. {
                    continue;
                }
                for &capability in product
                    .capabilities
                    .iter()
                    .flatten()
                    .filter(|&&capability| capability == Capability::GroundCombat)
                {
                    let fact = learned
                        .production
                        .entry(capability)
                        .or_insert(ProductionFact {
                            eta_seconds: Some(seconds),
                        });
                    fact.eta_seconds =
                        Some(fact.eta_seconds.map_or(seconds, |old| old.min(seconds)));
                }
            }
        }
    }

    pub(crate) fn allows_new_supply(&self, order: &MissionOrder, s: &ActorSnapshot) -> bool {
        if order.kind == MissionKind::Raid {
            return self.learned_override().is_none_or(|p| {
                p.selects(order.kind, order.target)
                    && s.contacts.iter().any(|c| {
                        Some(c.id) == order.target
                            && c.identity.is_some()
                            && c.health_fraction.is_none_or(|health| health > 0.)
                            && self.config.authority.contains(c.position)
                    })
            });
        }
        self.learned_selects(order.kind, order.target, s)
    }

    pub(super) fn learned_selects(
        &self,
        kind: MissionKind,
        target: Option<UnitId>,
        s: &ActorSnapshot,
    ) -> bool {
        self.learned_override().is_none_or(|p| {
            p.selects(kind, target)
                && (kind != MissionKind::Raid
                    || s.current_contacts().any(|c| {
                        Some(c.id) == target
                            && self.config.authority.contains(c.position)
                            && crate::opening::operations_candidates::current_raid_evidence(s, c)
                    }))
        })
    }

    pub(super) fn learned_override(&self) -> Option<&LearnedOperations> {
        self.learned.as_ref().filter(|p| p.overrides_script)
    }

    pub(crate) fn learned_policy_overrides_script(&self) -> bool {
        self.learned_override().is_some()
    }

    pub(super) fn poll_learned_policy(
        &mut self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        if !self.learned_poll_due(s.tick) {
            return Ok(());
        }
        let report = self.project_candidates(team, s)?;
        let missions = team.missions();
        let live: Vec<_> = missions
            .iter()
            .filter(|(id, order, status, _)| {
                !self.is_construction_guard(*id)
                    && !status.terminal()
                    && s.tick < order.deadline.min(order.expires)
            })
            .collect();
        let raid = live
            .iter()
            .find(|(_, order, ..)| order.kind == MissionKind::Raid)
            .map(|(_, order, ..)| order.key());
        let guard = self.protected_sites.values().any(|site| !site.stopped);
        let defense_priority = self.strategic_allocation(MissionKind::Defend, s.tick).0;
        let raid_priority = self.strategic_allocation(MissionKind::Raid, s.tick).0;
        let active_raid_info = live
            .iter()
            .filter(|_| !guard && raid_priority >= defense_priority)
            .find(|(_, order, ..)| order.kind == MissionKind::Raid)
            .and_then(|(platoon, order, ..)| {
                let target = order.target?;
                if self.closed_raids.contains(&target) {
                    return None;
                }
                let present = s.contacts.iter().any(|c| {
                    c.id == target
                        && c.identity.is_some()
                        && c.health_fraction.is_none_or(|health| health > 0.)
                        && self.config.authority.contains(c.position)
                });
                if !present {
                    return None;
                }
                let spec = self.specs.get(platoon)?;
                let mut ready = 0.0;
                for unit in team.assignments().members(Some(*platoon)) {
                    ready += self.ready_source_value(team, s, unit).unwrap_or(0.0);
                }
                let shortfall = (spec.desired_combat_value - ready).max(0.0);
                let deadline = order.deadline.min(order.expires);
                Some((*platoon, order.key(), target, shortfall, deadline))
            });
        let learned = self.learned.as_mut().ok_or(CoreError::Missing)?;
        let mut candidates: Vec<_> = report
            .ranking_input
            .candidates
            .into_iter()
            .filter(|candidate| {
                let Some(ranked) = report
                    .candidates
                    .iter()
                    .find(|c| c.source.objective == candidate.id)
                else {
                    return false;
                };
                if candidate.kind == ObjectiveKind::Raid
                    && (guard || raid.is_some() && ranked.source.mission != raid)
                {
                    return false;
                }
                if candidate.kind != ObjectiveKind::Recon
                    && ranked.source.mission.is_some()
                    && candidate.required_force_value <= 1e-6
                {
                    return false;
                }
                match &ranked.feasibility {
                    Feasibility::Shortfall(gap)
                        if matches!(
                            gap.class,
                            ShortfallClass::ForceGap | ShortfallClass::ProducibleCapability
                        ) =>
                    {
                        let lead = candidate
                            .required_capabilities
                            .iter()
                            .filter_map(|cap| learned.production.get(cap)?.eta_seconds)
                            .fold(0.0, f64::max);
                        ranked.ranked.effective_eta_seconds + lead < gap.seconds_remaining
                    }
                    Feasibility::Shortfall(_)
                    | Feasibility::RouteBlocked
                    | Feasibility::ImpossibleDeadline { .. } => false,
                    _ => true,
                }
            })
            .collect();
        if raid.is_none()
            && !guard
            && !learned.supply_funded
            && report.ranking_input.available_force_value <= 1e-6
            && candidates.iter().any(|c| c.kind == ObjectiveKind::Raid)
        {
            candidates.retain(|c| {
                c.kind != ObjectiveKind::DefendAsset
                    || report
                        .candidates
                        .iter()
                        .find(|r| r.source.objective == c.id)
                        .is_none_or(|r| r.source.mission.is_none())
            });
        }
        let mut active_raid_continuation = None;
        if let Some((raid_platoon, raid_key, target, shortfall, deadline)) = active_raid_info
            && !candidates.iter().any(|c| c.kind == ObjectiveKind::Raid)
        {
            let pending = learned
                .pending_by_platoon
                .get(&raid_platoon)
                .copied()
                .unwrap_or(0.0);
            if pending <= 0.0 && shortfall > 1e-6 {
                let lead = learned
                    .production
                    .get(&Capability::GroundCombat)
                    .and_then(|p| p.eta_seconds)
                    .unwrap_or(12.0);
                let seconds_remaining = deadline.0.saturating_sub(s.tick.0) as f64 / 30.0;
                if 3.0 + lead < seconds_remaining {
                    let source = ObjectiveSource::Contact(target);
                    let obj_id =
                        crate::opening::operations_candidates::objective_id(ObjectiveKind::Raid, &source);
                    let has_ready = report.ranking_input.available_force_value > 0.0;
                    candidates.push(ach_core::operations_ranking::ObjectiveCandidate {
                        id: obj_id,
                        kind: ObjectiveKind::Raid,
                        strategic_value: 1000.0 * f64::from(raid_priority) / 100.0,
                        critical_defense_urgency: 0,
                        protected_asset: None,
                        deadline,
                        required_force_value: shortfall,
                        required_capabilities: vec![Capability::GroundCombat],
                        matched_capabilities: if has_ready {
                            vec![Capability::GroundCombat]
                        } else {
                            vec![]
                        },
                        travel_eta_seconds: Some(3.0),
                        delivery_eta_seconds: Some(if has_ready { 1.0 } else { lead }),
                        route_known_feasible: Some(true),
                        enemy_identity_known: true,
                        known_threat_value: 0.0,
                        abandonment_cost: 0.0,
                    });
                    active_raid_continuation = Some((obj_id, raid_key, source));
                }
            }
        }
        let ctx = OperationsPolicyContext {
            tick: s.tick,
            horizon_ticks: self.config.deadline.0,
            available_force_value: report.ranking_input.available_force_value,
            defense_priority,
            raid_priority,
            active_defend_missions: live
                .iter()
                .filter(|(_, order, ..)| order.kind == MissionKind::Defend)
                .count() as u32,
            active_raid_present: raid.is_some(),
            pending_supply_requests: learned.pending,
            recent_delivery_arrived: learned.arrived,
            recent_report_at_risk: learned.at_risk,
            anonymous_or_stale_contacts: s
                .contacts
                .iter()
                .filter(|c| !c.current() || s.profile_for_contact(c).is_none())
                .count()
                .min(u32::MAX as usize) as u32,
            producible_capabilities: learned.production.keys().copied().collect(),
            candidates,
            ranking_config: Default::default(),
        };
        let decision = policy::decide_operations_action(
            &learned.model,
            &ctx,
            PolicyBehavior::Greedy,
            &mut learned.rng,
        )?;
        let decision = if let Some(multiwave) = &mut learned.multiwave {
            multiwave.record(&ctx, decision, &mut learned.rng)?
        } else {
            decision
        };
        // Agreement preserves the scripted executor, including its authority
        // to serve several missions during the same policy polling interval.
        learned.overrides_script = decision.action != decision.teacher_action;
        // Overlap with a regular poll uses a single decision. An extra poll
        // leaves the regular cadence anchored to its previous regular tick.
        if learned.regular_poll_due(s.tick) {
            learned.last_poll = Some(s.tick);
        }
        learned.surplus_poll = None;
        let selected = report
            .candidates
            .iter()
            .find(|c| Some(c.source.objective) == decision.selected_objective);
        if let Some(c) = selected {
            learned.selected = Some((c.source.kind, c.source.source));
            events.push(event(
                "opening_learned_operations",
                c.source.mission,
                learned.selected.and_then(|(_, source)| source.entity()),
                serde_json::to_string(&decision).map_err(|_| CoreError::InvalidInput)?,
            ));
        } else if let Some((obj_id, raid_key, source)) = active_raid_continuation
            && Some(obj_id) == decision.selected_objective
        {
            learned.selected = Some((ObjectiveKind::Raid, source));
            events.push(event(
                "opening_learned_operations",
                Some(raid_key),
                source.entity(),
                serde_json::to_string(&decision).map_err(|_| CoreError::InvalidInput)?,
            ));
        } else {
            learned.selected = None;
            events.push(event(
                "opening_learned_operations",
                None,
                None,
                serde_json::to_string(&decision).map_err(|_| CoreError::InvalidInput)?,
            ));
        }
        Ok(())
    }
}
