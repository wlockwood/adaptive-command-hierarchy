//! Scripted strategic parent of the existing Operations and Quartermaster peers.
//! Admission below is wired into the actual Build and QueueProduction loop.
use super::*;
use ach_core::strategic_opening as macro_core;
#[cfg(test)]
#[path = "extractor_host_tests.rs"]
mod extractor_host_tests;
#[path = "funding_runner.rs"]
mod funding_runner;
#[path = "strategy_observation_v2.rs"]
mod strategy_observation_v2;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StrategicOpeningReport {
    pub decisions: Vec<macro_core::StrategicDecision>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub multiwave_operations_polls: Vec<crate::opening::MultiwaveOperationsPoll>,
    /// Exclusive end of an enabled Operations probe hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiwave_operations_hold_end: Option<Tick>,
    pub admissions: Vec<StrategicAdmissionRecord>,
    pub current_intent: Option<macro_core::StrategicIntent>,
    pub category_charges: macro_core::CategoryAmounts,
    pub bootstrap_ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bootstrap_economy: Option<macro_core::BootstrapEconomyInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cash_backed_authorization: Option<ach_core::budget_funding::FundingReport>,
    pub bootstrap_blocker: Option<String>,
    pub records_truncated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whole_job_allocations: Vec<WholeJobAdmissionRecord>,
    #[serde(default, skip_serializing_if = "allocation_count_zero")]
    pub whole_job_allocations_omitted: u64,
    #[serde(default, skip_serializing_if = "allocation_count_zero")]
    pub whole_job_quotes_omitted: u64,
    #[serde(default, skip_serializing_if = "allocation_count_zero")]
    pub whole_job_positions_omitted: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub whole_job_evaluations: Vec<super::whole_job_diagnostics::WholeJobEvaluation>,
    #[serde(default, skip_serializing_if = "allocation_count_zero")]
    pub whole_job_evaluations_omitted: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WholeJobAdmissionRecord {
    pub job: JobId,
    pub decision: ach_core::whole_job_allocation::AllocationDecision,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StrategicAdmissionRecord {
    pub tick: Tick,
    pub job: JobId,
    pub definition: String,
    pub category: macro_core::MacroCategory,
    pub source_cost: ResourceAmount,
    /// Eligible is a permission check; dispatched is not native acceptance.
    pub phase: String,
    pub outcome: macro_core::AdmissionOutcome,
}

#[derive(Clone)]
pub(super) struct StrategicJob {
    pub(super) index: usize,
    pub(super) definition: String,
    pub(super) category: macro_core::MacroCategory,
    pub(super) cost: ResourceAmount,
}

#[derive(Clone, Copy, PartialEq)]
struct StrategicAlarm {
    bootstrap_ready: bool,
    urgent_defense: bool,
    accounting_known: bool,
    feedback_known: bool,
    construction_ready: bool,
    protected_authorization: Option<ResourceAmount>,
    funded_limit: Option<ResourceAmount>,
}

pub(super) struct OpeningStrategicRuntime {
    pub(super) controller: macro_core::StrategicController,
    pub(super) config: macro_core::StrategicOpeningConfig,
    funding: Option<funding_runner::CashFundingRuntime>,
    pub(super) bootstrap_ready: bool,
    pub(super) reactive_opponent: Option<(super::super::reactive_opponent::Style, u64)>,
    pub(super) bootstrap_economy: Option<macro_core::BootstrapEconomyInput>,
    bootstrap_blocker: Option<String>,
    pub(super) jobs: BTreeMap<JobId, StrategicJob>,
    admissions: Vec<StrategicAdmissionRecord>,
    last_admission: BTreeMap<JobId, (macro_core::AdmissionOutcome, bool)>,
    last_refresh: Option<Tick>,
    last_decision: Option<Tick>,
    last_refresh_deferred: bool,
    last_alarm: Option<StrategicAlarm>,
    v2_losses: strategy_observation_v2::OwnLossTracker,
    v2_first_contact: Option<Tick>,
    admissions_truncated: bool,
    pub(super) whole_job_allocations: Vec<WholeJobAdmissionRecord>,
    pub(super) whole_job_allocations_omitted: u64,
    pub(super) whole_job_quotes_omitted: u64,
    pub(super) whole_job_positions_omitted: u64,
    pub(super) whole_job_evaluations: Vec<super::whole_job_diagnostics::WholeJobEvaluation>,
    pub(super) whole_job_evaluations_omitted: u64,
    pub(super) whole_job_evaluation_limit: usize,
}
impl OpeningStrategicRuntime {
    pub(super) fn new(config: macro_core::StrategicOpeningConfig) -> Result<Self, AdapterError> {
        Ok(Self {
            controller: macro_core::StrategicController::new(config.clone())?,
            funding: config
                .cash_backed_authorization
                .clone()
                .map(funding_runner::CashFundingRuntime::new)
                .transpose()?,
            config,
            bootstrap_ready: false,
            reactive_opponent: None,
            bootstrap_economy: None,
            bootstrap_blocker: None,
            jobs: BTreeMap::new(),
            admissions: vec![],
            last_admission: BTreeMap::new(),
            last_refresh: None,
            last_decision: None,
            last_refresh_deferred: false,
            last_alarm: None,
            v2_losses: strategy_observation_v2::OwnLossTracker::default(),
            v2_first_contact: None,
            admissions_truncated: false,
            whole_job_allocations: vec![],
            whole_job_allocations_omitted: 0,
            whole_job_quotes_omitted: 0,
            whole_job_positions_omitted: 0,
            whole_job_evaluations: vec![],
            whole_job_evaluations_omitted: 0,
            whole_job_evaluation_limit: super::whole_job_diagnostics::MAX_EVALUATIONS,
        })
    }
    pub(super) fn capture_v2_own_losses(&mut self, world: &World, side: u8) {
        if !self.config.posture_policy.as_ref().is_some_and(|model| matches!(model.feature_schema.as_str(),
            ach_core::strategy_policy::STRATEGY_POLICY_SCHEMA_V2 | ach_core::strategy_policy_v3::SCHEMA)) {
            return;
        }
        // The tracker sees only own-unit identities and costs; other sides'
        // destruction events cannot enter its previously-owned identity set.
        let own: Vec<_> = world.entities.iter().filter(|(_, unit)| unit.owner == side)
            .filter_map(|(id, unit)| world.catalog.get(unit.definition)
                .map(|definition| (UnitId(id.to_raw()), f64::from(definition.metal_cost))))
            .collect();
        let destroyed: Vec<_> = world.events.iter().filter_map(|event| match event {
            minibar::WorldEvent::EntityDestroyed { entity } => Some(UnitId(entity.to_raw())),
            _ => None,
        }).collect();
        self.v2_losses.capture(Tick(world.tick), &own, &destroyed);
        self.v2_losses.record_metal_spend(Tick(world.tick), world.teams[side as usize].economy.metal.stats.spent);
    }
    pub(super) fn report(&self) -> StrategicOpeningReport {
        StrategicOpeningReport {
            decisions: self.controller.records().to_vec(),
            multiwave_operations_polls: vec![],
            multiwave_operations_hold_end: None,
            admissions: self.admissions.clone(),
            current_intent: self.controller.intent().cloned(),
            category_charges: self.controller.current_charges(),
            bootstrap_ready: self.bootstrap_ready,
            bootstrap_economy: self.bootstrap_economy.clone(),
            cash_backed_authorization: self.funding.as_ref().map(|funding| {
                funding.report(
                    self.controller.current_lifetime_limit(),
                    self.controller.funding_revision(),
                )
            }),
            bootstrap_blocker: self.bootstrap_blocker.clone(),
            records_truncated: self.controller.records_truncated() || self.admissions_truncated,
            whole_job_allocations: self.whole_job_allocations.clone(),
            whole_job_allocations_omitted: self.whole_job_allocations_omitted,
            whole_job_quotes_omitted: self.whole_job_quotes_omitted,
            whole_job_positions_omitted: self.whole_job_positions_omitted,
            whole_job_evaluations: self.whole_job_evaluations.clone(),
            whole_job_evaluations_omitted: self.whole_job_evaluations_omitted,
        }
    }

    pub(super) fn record_admission(&mut self, row: StrategicAdmissionRecord, dispatched: bool) {
        let state = (row.outcome, dispatched);
        if self.last_admission.get(&row.job) == Some(&state) {
            return;
        }
        self.last_admission.insert(row.job, state);
        if self.admissions.len() < self.config.max_records {
            self.admissions.push(row);
        } else {
            self.admissions_truncated = true;
        }
    }
}

fn category(profile: &UnitProfile) -> macro_core::MacroCategory {
    if matches!(profile.role, UnitRole::Combat | UnitRole::Structure)
        && (profile.damage > 0. || profile.combat.nominal_dps > 0.)
    {
        macro_core::MacroCategory::Military
    } else {
        macro_core::MacroCategory::Economy
    }
}

impl OpeningHost {
    /// Actor-owned preparation facts only. Pending source costs protect lifetime
    /// authorization; they neither charge cash nor assert future native outcomes.
    fn bootstrap_economy_proof(
        &self,
        snapshot: &ActorSnapshot,
    ) -> Option<macro_core::BootstrapEconomyInput> {
        if snapshot.side != self.side {
            return None;
        }
        let mut construction_ready = true;
        let mut unreserved_cost = ResourceAmount::default();
        for index in 0..self.initial_plan_len {
            let step = self.plans.get(index)?;
            let cost = snapshot.profiles.get(&step.definition)?.cost;
            if !cost.valid() {
                return None;
            }
            let id = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
            let Some(job) = self.bridge.job(id) else {
                if self.submitted.contains(&index) {
                    return None;
                }
                unreserved_cost = unreserved_cost.plus(cost);
                construction_ready &= step.kind != OpeningStepKind::Build;
                continue;
            };
            if !self.submitted.contains(&index) || job.definition() != step.definition {
                return None;
            }
            let reservation = self.reservations.get(&id)?;
            let charge = self.ledger.reservation_charge(*reservation)?;
            if reservation.0 != id.0 || !charge.valid() || !cost.covers(charge) {
                return None;
            }
            // A paid, released and activated mobile product completed its
            // opening obligation even if combat destroyed it afterward.
            let completed_product_lost = step.kind == OpeningStepKind::Produce
                && job.state() == S::Lost
                && job.completed_tick().is_some()
                && job.activated()
                && job.frame().is_some()
                && job.progress() == 1.
                && job.spent().covers(cost);
            let failed = !completed_product_lost
                && matches!(
                    job.state(),
                    S::Canceled | S::Lost | S::Rejected | S::Unresolved
                );
            if !failed && !charge.covers(cost) {
                return None;
            }
            if failed {
                construction_ready = false;
            }
            if step.kind == OpeningStepKind::Build {
                construction_ready &= job.completed_tick().is_some()
                    && job.activated()
                    && job.frame().is_some_and(|frame| {
                        snapshot.own(frame).is_some_and(|unit| {
                            unit.active && unit.health > 0. && unit.definition == step.definition
                        })
                    });
            }
        }
        unreserved_cost
            .valid()
            .then_some(macro_core::BootstrapEconomyInput {
                construction_ready,
                unreserved_cost,
            })
    }

    pub(super) fn bootstrap_commander_economy_ready(&self) -> bool {
        self.macro_planner.as_ref().is_some_and(|runtime| {
            runtime.config.bootstrap_economy
                && runtime
                    .bootstrap_economy
                    .as_ref()
                    .is_some_and(|proof| proof.construction_ready)
        })
    }

    /// Read an already-fixed allowance against actual current ledger charges.
    /// Polling factories does not issue another strategic decision or grant.
    pub(super) fn capability_military_remaining(&self, now: Tick) -> Option<ResourceAmount> {
        let runtime = self.macro_planner.as_ref()?;
        if !runtime.bootstrap_ready {
            return None;
        }
        let permitted = runtime
            .controller
            .available_new_allowance(macro_core::MacroCategory::Military, now)?;
        let intent = runtime.controller.intent()?;
        intent.validate(now).ok()?;
        let mut military = ResourceAmount::default();
        for (job, record) in &runtime.jobs {
            if record.category != macro_core::MacroCategory::Military {
                continue;
            }
            let charge = self
                .ledger
                .reservation_charge(ReservationId(job.0))
                .unwrap_or(record.cost);
            if !charge.valid() || !record.cost.covers(charge) {
                return None;
            }
            military = military.plus(charge);
        }
        if !military.valid() || !intent.caps.military.covers(military) {
            return None;
        }
        let current = intent.caps.military.minus(military);
        let remaining = ResourceAmount::new(
            current.metal.min(permitted.metal),
            current.energy.min(permitted.energy),
        );
        remaining.valid().then_some(remaining)
    }

    pub(super) fn refresh_strategic(
        &mut self,
        snapshot: &ActorSnapshot,
    ) -> Result<Vec<DecisionEvent>, AdapterError> {
        let Some(mut runtime) = self.macro_planner.take() else {
            return Ok(vec![]);
        };
        let result = self.refresh_strategic_inner(snapshot, &mut runtime);
        self.macro_planner = Some(runtime);
        result
    }

    fn refresh_strategic_inner(
        &mut self,
        snapshot: &ActorSnapshot,
        runtime: &mut OpeningStrategicRuntime,
    ) -> Result<Vec<DecisionEvent>, AdapterError> {
        let v3_enabled = runtime.config.posture_policy.as_ref().is_some_and(|model|
            model.feature_schema == ach_core::strategy_policy_v3::SCHEMA);
        let v2_enabled = v3_enabled || runtime.config.posture_policy.as_ref().is_some_and(|model|
            model.feature_schema == ach_core::strategy_policy::STRATEGY_POLICY_SCHEMA_V2);
        if v2_enabled {
            let own: Vec<_> = snapshot.units.iter().filter_map(|unit|
                snapshot.profiles.get(&unit.definition).map(|profile| (unit.id, profile.cost.metal))).collect();
            runtime.v2_losses.observe_own(&own);
        }
        if v2_enabled && runtime.v2_first_contact.is_none() && snapshot.current_contacts().next().is_some() {
            runtime.v2_first_contact = Some(snapshot.tick);
        }
        runtime.bootstrap_economy = runtime
            .config
            .bootstrap_economy
            .then(|| self.bootstrap_economy_proof(snapshot))
            .flatten();
        if !runtime.bootstrap_ready {
            runtime.bootstrap_ready = (0..self.initial_plan_len).all(|index| {
                let id = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
                // The production bridge emits Completed only after the exact
                // engine FactoryReleased, then independently checks activation.
                self.bridge.job(id).is_some_and(|job| {
                    job.definition() == self.plans[index].definition
                        && job.completed_tick().is_some()
                        && job.activated()
                        && job.frame().is_some()
                })
            });
            runtime.bootstrap_blocker = (!runtime.bootstrap_ready).then(|| {
                (0..self.initial_plan_len)
                    .find_map(|index| {
                        let id = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
                        self.bridge.job(id).and_then(|job| {
                            (job.completed_tick().is_none()
                                && matches!(
                                    job.state(),
                                    S::Canceled | S::Lost | S::Rejected | S::Unresolved
                                ))
                            .then(|| format!("bootstrap job {}: {:?}", id.0, job.state()))
                        })
                    })
                    .unwrap_or_else(|| "mandatory prepared prefix incomplete".into())
            });
        }

        // This reads the original ledger's exact charge, never reconstructs a
        // cancellation refund from a predicted or unacknowledged job outcome.
        let mut accounting_known = true;
        for (id, record) in &runtime.jobs {
            let charge = self
                .reservations
                .get(id)
                .filter(|reservation| reservation.0 == id.0)
                .and_then(|reservation| self.ledger.reservation_charge(*reservation))
                .filter(|charge| record.cost.covers(*charge))
                .filter(|_| {
                    self.plans
                        .get(record.index)
                        .is_some_and(|p| p.definition == record.definition)
                        && self
                            .bridge
                            .job(*id)
                            .is_some_and(|job| job.definition() == record.definition)
                        && snapshot
                            .profiles
                            .get(&record.definition)
                            .is_some_and(|profile| {
                                profile.cost == record.cost && category(profile) == record.category
                            })
                });
            accounting_known &= charge.is_some();
            runtime.controller.reconcile_charge(*id, charge)?;
        }
        let charges = runtime.controller.current_charges();
        let used = self.ledger.used(AuthorizationId(1));
        accounting_known &= used.covers(charges.total());
        let baseline = accounting_known.then(|| used.minus(charges.total()));
        self.refresh_cash_funding(snapshot, runtime, accounting_known)?;
        let (defense_shortfall, raid_shortfall) = if let Some(operations) = &self.operations {
            operations.strategic_shortfalls(&self.team, snapshot)?
        } else {
            (None, None)
        };

        // Same public nominal streaming forecast as the existing scheduler;
        // these are planning rates, not a claim about realized native drain.
        let mut committed_energy = 0.;
        let mut flow_known = true;
        for job in self.bridge.jobs().filter(|job| {
            !matches!(
                job.state(),
                S::Completed | S::Canceled | S::Lost | S::Rejected
            )
        }) {
            let Some(product) = snapshot.profiles.get(job.definition()) else {
                flow_known = false;
                continue;
            };
            let Some(producer) = snapshot.own(job.builder()) else {
                flow_known = false;
                continue;
            };
            let Some(producer_profile) = snapshot.profiles.get(&producer.definition) else {
                flow_known = false;
                continue;
            };
            let mut power = producer_profile.build_power;
            if let Some(frame) = job.frame() {
                for (helper, (choice, _)) in &self.utility {
                    if choice.destination.is_none()
                        && choice.work == (BuilderWorkKind::Assist { target: frame })
                    {
                        if let Some(profile) = snapshot
                            .own(*helper)
                            .and_then(|unit| snapshot.profiles.get(&unit.definition))
                        {
                            power += profile.build_power;
                        } else {
                            flow_known = false;
                        }
                    }
                }
            }
            if producer.role == UnitRole::Builder {
                let Some((site, _, _)) = self.sites.get(&job.job()) else {
                    flow_known = false;
                    continue;
                };
                let Some(capability) = self.capabilities.get(&producer.definition) else {
                    flow_known = false;
                    continue;
                };
                let Some(target) = self.capabilities.get(job.definition()) else {
                    flow_known = false;
                    continue;
                };
                let reach = capability.build_distance
                    + target.footprint[0].max(target.footprint[1]) as f32 * 8.;
                if producer.position.distance(*site) > reach {
                    continue;
                }
            }
            let remaining = (1. - job.progress()).max(0.);
            if remaining <= 0. {
                continue;
            }
            if product.build_time <= 0. || power <= 0. {
                flow_known = false;
                continue;
            }
            let demand = ach_core::opening_policy::bounded_demand(
                product.cost.scale(remaining),
                product.build_time * remaining / power,
                8.,
            )?;
            committed_energy += demand.energy;
        }
        let net_energy = self.income.energy - self.upkeep.energy - committed_energy;
        let visible_opportunity = snapshot.current_contacts().any(|contact| {
            contact
                .identity
                .as_ref()
                .is_some_and(|name| snapshot.profiles.contains_key(name))
        }) || self.team.missions().iter().any(|(_, order, status, _)| {
            order.kind == MissionKind::Raid
                && !status.terminal()
                && snapshot.tick < order.deadline.min(order.expires)
                && order.target.is_some_and(|target| {
                    snapshot.contacts.iter().any(|contact| {
                        contact.id == target
                            && contact.health_fraction.is_none_or(|health| health > 0.)
                            && contact
                                .identity
                                .as_ref()
                                .is_some_and(|name| snapshot.profiles.contains_key(name))
                    })
                })
        });
        let urgent_defense = snapshot.current_contacts().any(|contact| {
            let damaging = contact
                .identity
                .as_ref()
                .and_then(|name| snapshot.profiles.get(name))
                .is_some_and(|profile| profile.damage > 0. || profile.combat.nominal_dps > 0.);
            // A coarse priority alarm only. Actual construction and tactical
            // weapon-envelope/terrain gates remain downstream and unchanged.
            damaging && contact.position.distance(self.home) <= 400. + contact.position_error
        });
        let anonymous_contacts = snapshot
            .current_contacts()
            .filter(|c| c.identity.is_none())
            .count() as u32;
        let feedback_known = flow_known && defense_shortfall.is_some() && raid_shortfall.is_some();
        // Compare the protected total, not each component: an ordinary prepared
        // dispatch transfers pending cost into the ledger without a new alarm.
        // An unexplained increase must reach Core before another admission.
        let protected_authorization = runtime
            .config
            .bootstrap_economy
            .then(|| {
                baseline.map(|base| {
                    base.plus(
                        runtime
                            .bootstrap_economy
                            .as_ref()
                            .map_or(ResourceAmount::default(), |proof| proof.unreserved_cost),
                    )
                })
            })
            .flatten();
        let alarm = StrategicAlarm {
            bootstrap_ready: runtime.bootstrap_ready,
            urgent_defense,
            accounting_known,
            feedback_known,
            construction_ready: runtime
                .bootstrap_economy
                .as_ref()
                .is_some_and(|proof| proof.construction_ready),
            protected_authorization,
            funded_limit: runtime
                .config
                .cash_backed_authorization
                .as_ref()
                .map(|_| self.ledger_limit),
        };
        let energy_emergency = runtime.bootstrap_ready
            && !urgent_defense
            && net_energy < 0.
            && snapshot.resources.energy + 2. * net_energy < 0.
            && runtime
                .controller
                .intent()
                .is_none_or(|intent| intent.posture != macro_core::StrategicPosture::RecoverEnergy);
        // Throttle repeated deferrals while the observed reason stays the same.
        // A maintained intent must still refresh on its original decision cadence.
        let retry_anchor = if runtime.last_refresh_deferred {
            runtime.last_refresh
        } else {
            runtime.last_decision.or(runtime.last_refresh)
        };
        let due = retry_anchor.is_none_or(|last| {
            snapshot.tick.0.saturating_sub(last.0) >= runtime.config.decision_interval_ticks
        });
        if !due && runtime.last_alarm == Some(alarm) && !energy_emergency {
            if runtime.config.whole_job_allocation
                && runtime.config.bootstrap_economy
                && accounting_known
                && runtime.controller.intent().is_some()
            {
                let pending = if runtime.config.bootstrap_economy {
                    runtime
                        .bootstrap_economy
                        .as_ref()
                        .map(|proof| proof.unreserved_cost)
                } else {
                    Some(ResourceAmount::default())
                };
                if let (Some(paid_baseline), Some(pending)) = (baseline, pending) {
                    runtime
                        .controller
                        .reconcile_mandatory_partition(Some(paid_baseline), Some(pending))?;
                }
            }
            return if let Some(operations) = &mut self.operations {
                Ok(operations.set_multiwave_demand(&mut self.team, snapshot,
                    runtime.controller.multiwave_demand(snapshot.tick))?)
            } else {
                Ok(vec![])
            };
        }
        runtime.last_refresh = Some(snapshot.tick);
        runtime.last_alarm = Some(alarm);
        if v2_enabled {
            let spend_rate = runtime.v2_losses.metal_spend_rate(snapshot.tick).ok_or(CoreError::Missing)?;
            let (friendly_economy_count, friendly_combat_value,
                 visible_hostile_combat_count, visible_hostile_economy_count) =
                strategy_observation_v2::actor_counts(snapshot, &self.siting.catalog);
            let mut observations = ach_core::strategy_policy::StrategyActorObservationsV2 {
                net_metal_flow: self.income.metal - spend_rate,
                friendly_economy_count,
                friendly_combat_value,
                visible_hostile_combat_count,
                visible_hostile_economy_count,
                first_contact_tick: runtime.v2_first_contact,
                recent_casualty_metal: runtime.v2_losses.recent_metal(snapshot.tick),
            };
            if v3_enabled {
                let typed = strategy_observation_v2::hostile_counts_v3(snapshot, &self.siting.catalog);
                observations.visible_hostile_economy_count = typed.economy;
                runtime.controller.set_actor_observations_v3(snapshot.tick,
                    ach_core::strategy_policy_v3::StrategyActorObservationsV3 {
                        v2: observations, turrets: typed.turrets, mobile_combat: typed.mobile_combat,
                        commander_seen: typed.commander_seen,
                    })?;
            } else {
                runtime.controller.set_actor_observations_v2(snapshot.tick, observations)?;
            }
        }
        if runtime.bootstrap_ready && let Some((style, seed)) = runtime.reactive_opponent {
            let action = super::super::reactive_opponent::choose(style, seed, snapshot);
            runtime.controller.set_reactive_selection(snapshot.tick, action)?;
        }
        let decision = runtime.controller.decide(macro_core::StrategicInput {
            tick: snapshot.tick,
            horizon: self.limit,
            stocks: snapshot.resources,
            net_energy_flow: net_energy,
            lifetime_limit: self.ledger_limit,
            lifetime_used: used,
            baseline_charge: baseline,
            category_charges: accounting_known.then_some(charges),
            bootstrap_ready: runtime.bootstrap_ready,
            bootstrap_economy: runtime.bootstrap_economy.clone(),
            defense_shortfall: flow_known.then_some(defense_shortfall).flatten(),
            raid_shortfall: flow_known.then_some(raid_shortfall).flatten(),
            visible_opportunity,
            urgent_defense,
            anonymous_contacts,
        })?;
        runtime.last_refresh_deferred = decision.outcome == macro_core::DecisionOutcome::Deferred;
        if decision.outcome == macro_core::DecisionOutcome::Decided {
            runtime.last_decision = Some(snapshot.tick);
        }
        let mut events = vec![DecisionEvent {
            tier: Tier::Strategy,
            event: "opening_strategic_decision".into(),
            mission: None,
            unit: None,
            detail: format!(
                "{:?}: {:?}; intent {:?}",
                decision.outcome,
                decision.reason,
                decision.intent.as_ref().map(|i| (i.epoch, i.posture))
            ),
        }];
        if let Some(operations) = &mut self.operations {
            let demand = runtime.controller.multiwave_demand(snapshot.tick);
            if decision.outcome != macro_core::DecisionOutcome::Deferred
                && runtime.bootstrap_ready
                && let Some(intent) = decision.intent
            {
                events.extend(operations.set_strategic_intent_with_multiwave_demand(
                    &mut self.team, snapshot, &intent, demand)?);
            } else {
                events.extend(operations.set_multiwave_demand(&mut self.team, snapshot, demand)?);
            }
        }
        Ok(events)
    }
    pub(super) fn strategic_job_allowed(
        &mut self,
        snapshot: &ActorSnapshot,
        index: usize,
        step: &OpeningBuildStep,
    ) -> Result<bool, AdapterError> {
        if self.whole_job_selected_transfer(snapshot, index) {
            return Ok(true);
        }
        if index < self.initial_plan_len || self.macro_planner.is_none() {
            return Ok(true);
        }
        let profile = snapshot
            .profiles
            .get(&step.definition)
            .ok_or_else(|| err("missing strategic product profile"))?;
        let job = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
        let runtime = self.macro_planner.as_mut().expect("enabled above");
        let category = category(profile);
        let outcome =
            runtime
                .controller
                .check_admission(job, category, profile.cost, snapshot.tick);
        runtime.record_admission(
            StrategicAdmissionRecord {
                tick: snapshot.tick,
                job,
                definition: step.definition.clone(),
                category,
                source_cost: profile.cost,
                phase: if outcome.allowed() {
                    "eligible"
                } else {
                    "deferred"
                }
                .into(),
                outcome,
            },
            false,
        );
        Ok(outcome.allowed())
    }
    pub(super) fn record_strategic_dispatch(
        &mut self,
        snapshot: &ActorSnapshot,
        index: usize,
        job: JobId,
    ) -> Result<(), AdapterError> {
        if index < self.initial_plan_len || self.macro_planner.is_none() {
            return Ok(());
        }
        let definition = self.plans[index].definition.clone();
        let profile = snapshot
            .profiles
            .get(&definition)
            .ok_or_else(|| err("missing dispatched strategic profile"))?;
        let runtime = self.macro_planner.as_mut().expect("enabled above");
        let category = category(profile);
        let outcome = runtime
            .controller
            .admit(job, category, profile.cost, snapshot.tick);
        if !outcome.allowed() {
            return Err(err(format!(
                "strategic admission changed before dispatch: {outcome:?}"
            )));
        }
        runtime.jobs.entry(job).or_insert(StrategicJob {
            index,
            definition: definition.clone(),
            category,
            cost: profile.cost,
        });
        runtime.record_admission(
            StrategicAdmissionRecord {
                tick: snapshot.tick,
                job,
                definition,
                category,
                source_cost: profile.cost,
                phase: "dispatched".into(),
                outcome,
            },
            true,
        );
        Ok(())
    }

    /// Copy the ORIGINAL classifier once per current source definition. This
    /// parent result is reused by construction admission and quote completeness.
    pub(super) fn prepare_economic_categories(
        &self,
        s: &ActorSnapshot,
    ) -> BTreeMap<String, macro_core::MacroCategory> {
        ["armmex", "armwin", "armsolar", "armllt"]
            .into_iter()
            .filter_map(|name| {
                s.profiles
                    .get(name)
                    .map(|profile| (name.into(), category(profile)))
            })
            .collect()
    }
    pub(super) fn strategic_offer_preparation(
        &self,
        snapshot: &ActorSnapshot,
        offer: &super::super::EconomicConstructionOffer,
        categories: &BTreeMap<String, macro_core::MacroCategory>,
        mut census: Option<&mut crate::opening::EconomicOfferCensusRow>,
    ) -> (bool, bool) {
        let Some(runtime) = &self.macro_planner else {
            return (true, true);
        };
        let Some(profile) = snapshot.profiles.get(&offer.definition) else {
            if let Some(row) = census.as_mut() {
                row.mark_quote_unknown_for_definition(
                    &offer.definition,
                    crate::opening::EconomicScanUnknown::Catalog,
                );
                row.count(&offer.definition, "parent_unknown_profile");
            }
            return (false, false);
        };
        if profile.cost != offer.source_cost {
            if let Some(row) = census.as_mut() {
                row.mark_quote_unknown_for_definition(
                    &offer.definition,
                    crate::opening::EconomicScanUnknown::SourcePrice,
                );
                row.count(&offer.definition, "parent_unknown_source_price");
            }
            return (false, false);
        }
        let Some(actual_category) = categories.get(&offer.definition).copied() else {
            return (false, false);
        };
        let job = JobId(1 + self.plans.len() as u64 + u64::from(self.side) * 1_000_000);
        let outcome =
            runtime
                .controller
                .check_admission(job, actual_category, profile.cost, snapshot.tick);
        if let Some(row) = census.as_mut() {
            row.count(&offer.definition, &format!("parent_{outcome:?}"));
        }
        let qualified = outcome.allowed()
            || matches!(
                outcome,
                macro_core::AdmissionOutcome::Deferred {
                    reason: macro_core::AdmissionReason::CategoryCap
                        | macro_core::AdmissionReason::LifetimeLimit
                }
            );
        (qualified, outcome.allowed())
    }
    pub(super) fn strategic_offer_allowed(
        &self,
        snapshot: &ActorSnapshot,
        offer: &super::super::EconomicConstructionOffer,
    ) -> bool {
        self.strategic_offer_allowed_with_census(snapshot, offer, None)
    }

    pub(super) fn strategic_offer_allowed_with_census(
        &self,
        snapshot: &ActorSnapshot,
        offer: &super::super::EconomicConstructionOffer,
        mut census: Option<&mut crate::opening::EconomicOfferCensusRow>,
    ) -> bool {
        let Some(runtime) = &self.macro_planner else {
            if let Some(row) = census.as_mut() {
                row.count(&offer.definition, "parent_disabled");
            }
            return true;
        };
        let Some(profile) = snapshot.profiles.get(&offer.definition) else {
            if let Some(row) = census.as_mut() {
                row.count(&offer.definition, "parent_unknown_profile");
            }
            return false;
        };
        if profile.cost != offer.source_cost {
            if let Some(row) = census.as_mut() {
                row.count(&offer.definition, "parent_source_cost_mismatch");
            }
            return false;
        }
        let job = JobId(1 + self.plans.len() as u64 + u64::from(self.side) * 1_000_000);
        let admission =
            runtime
                .controller
                .check_admission(job, category(profile), profile.cost, snapshot.tick);
        if let Some(row) = census.as_mut() {
            row.count(&offer.definition, &format!("parent_{admission:?}"));
        }
        admission.allowed()
    }
}


fn allocation_count_zero(value: &u64) -> bool {
    *value == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    include!("bootstrap_economy_tests.rs");
    include!("protected_finance_readiness_tests.rs");
    include!("whole_job_partition_host_tests.rs");
    include!("funding_tests.rs");
    include!("whole_job_host_tests.rs");
    include!("whole_job_cofresh_off_parity_tests.rs");
    include!("whole_job_cofresh_host_tests.rs");
    include!("construction_duration_host_tests.rs");
    include!("resource_coupled_power_host_tests.rs");
    include!("construction_duration_capture_tests.rs");
    include!("refill_budget_whole_job_tests.rs");

    fn host(enabled: bool) -> (OpeningHost, ActorSnapshot) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/bar-opening/expansion/open-rolling.json");
        let mut config: OpeningConfig =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        config.resolve_paths(path.parent().unwrap());
        if enabled {
            config.macro_strategy_per_side =
                Some([Some(macro_core::StrategicOpeningConfig::default()), None]);
        }
        let prepared = crate::opening::prepare_opening(&config).unwrap();
        let siting = Arc::new(crate::opening::DefenseSiting::new(
            prepared.map.clone(),
            prepared.catalog.clone(),
        ));
        let mut host = OpeningHost::from_prepared(
            0,
            &prepared.effective,
            Arc::new(
                prepared
                    .catalog
                    .definitions()
                    .iter()
                    .map(|definition| {
                        (
                            definition.name.clone(),
                            ach_core::opening::ConstructionCapability {
                                build_distance: definition.strategic.build_distance,
                                footprint: [
                                    definition.strategic.footprint[0] as u32,
                                    definition.strategic.footprint[1] as u32,
                                ],
                                extracts_metal: definition.strategic.extracts_metal,
                                extract_range: definition.strategic.extract_range,
                                upkeep: ResourceAmount::new(
                                    definition.strategic.metal_upkeep as f64,
                                    definition.strategic.energy_upkeep as f64,
                                ),
                            },
                        )
                    })
                    .collect(),
            ),
            siting,
            &prepared.preview().sides[0],
            prepared.host_wind(),
        )
        .unwrap();
        let mut snapshot = ActorSnapshot::empty(
            0,
            Tick(0),
            Point2::new(prepared.map.width, prepared.map.depth),
        );
        snapshot.resources = ResourceAmount::new(1000., 1000.);
        for definition in prepared.catalog.definitions() {
            snapshot.profiles.insert(
                definition.name.clone(),
                crate::observation::profile(definition),
            );
        }
        let commander = &snapshot.profiles["armcom"];
        snapshot.units.push(OwnUnit {
            id: UnitId(1),
            definition: "armcom".into(),
            position: config.starts[0].position,
            health: commander.health,
            max_health: commander.health,
            active: true,
            role: UnitRole::Builder,
            range: commander.range,
            speed: commander.speed,
        });
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        (host, snapshot)
    }

    fn ready_host(assignment: macro_core::StrategicAssignment) -> (OpeningHost, ActorSnapshot) {
        let (mut host, snapshot) = host(true);
        host.initial_plan_len = 0;
        host.ledger_limit = ResourceAmount::new(400., 10000.);
        host.ledger = BudgetLedger::default();
        host.ledger
            .grant(Authorization {
                id: AuthorizationId(1),
                limit: host.ledger_limit,
                expires: host.limit,
            })
            .unwrap();
        host.macro_planner = Some(
            OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
                assignment,
                ..Default::default()
            })
            .unwrap(),
        );
        host.refresh_strategic(&snapshot).unwrap();
        (host, snapshot)
    }

    #[test]
    fn v2_hostile_counts_only_use_current_identified_actor_contacts() {
        let (host, mut snapshot) = host(true);
        let before = strategy_observation_v2::actor_counts(&snapshot, &host.siting.catalog);
        snapshot.contacts.push(ach_core::Contact {
            id: UnitId(900), position: Point2::new(100., 100.), identity: Some("armwar".into()),
            health_fraction: Some(1.), visibility: ach_core::Visibility::Remembered,
            age_seconds: 10., position_error: 0.,
        });
        snapshot.contacts.push(ach_core::Contact {
            id: UnitId(901), position: Point2::new(100., 100.), identity: None,
            health_fraction: None, visibility: ach_core::Visibility::Radar,
            age_seconds: 0., position_error: 10.,
        });
        assert_eq!(before, strategy_observation_v2::actor_counts(&snapshot, &host.siting.catalog));
        snapshot.contacts[0].visibility = ach_core::Visibility::LineOfSight;
        snapshot.contacts[0].age_seconds = 0.;
        let after = strategy_observation_v2::actor_counts(&snapshot, &host.siting.catalog);
        assert_eq!(after.2, before.2 + 1);
    }

    #[test]
    fn actual_discretionary_build_and_factory_queue_are_deferred_before_bootstrap() {
        let (mut host, snapshot) = host(true);
        host.refresh_strategic(&snapshot).unwrap();
        let index = host.initial_plan_len;
        let mut step = host.plans[0].clone();
        assert!(!host.strategic_job_allowed(&snapshot, index, &step).unwrap());
        step.kind = OpeningStepKind::Produce;
        step.definition = "armpw".into();
        assert!(
            !host
                .strategic_job_allowed(&snapshot, index + 1, &step)
                .unwrap()
        );
    }

    #[test]
    fn only_exact_prepared_prefix_is_grandfathered() {
        let (mut host, snapshot) = host(true);
        let step = host.plans[0].clone();
        assert!(host.strategic_job_allowed(&snapshot, 0, &step).unwrap());
        assert!(
            !host
                .strategic_job_allowed(&snapshot, host.initial_plan_len, &step)
                .unwrap()
        );
    }

    #[test]
    fn disabled_mode_keeps_the_old_admission_path() {
        let (mut host, snapshot) = host(false);
        let step = host.plans[0].clone();
        assert!(host.macro_planner.is_none());
        assert!(
            host.strategic_job_allowed(&snapshot, host.initial_plan_len, &step)
                .unwrap()
        );
    }

    #[test]
    fn two_assignments_change_real_build_and_authored_factory_admission() {
        let (mut economy, snapshot) = ready_host(macro_core::StrategicAssignment::EconomyFirst);
        let (mut military, _) = ready_host(macro_core::StrategicAssignment::MilitaryFirst);
        let mut build = economy.plans[0].clone();
        build.definition = "armsolar".into();
        let mut produce = build.clone();
        produce.kind = OpeningStepKind::Produce;
        produce.definition = "armwar".into();
        let index = economy.plans.len();
        assert!(
            economy
                .strategic_job_allowed(&snapshot, index, &build)
                .unwrap()
        );
        assert!(
            !military
                .strategic_job_allowed(&snapshot, index, &build)
                .unwrap()
        );
        assert!(
            !economy
                .strategic_job_allowed(&snapshot, index + 1, &produce)
                .unwrap()
        );
        assert!(
            military
                .strategic_job_allowed(&snapshot, index + 1, &produce)
                .unwrap()
        );
        assert_ne!(
            economy
                .macro_planner
                .as_ref()
                .unwrap()
                .report()
                .current_intent
                .unwrap()
                .posture,
            military
                .macro_planner
                .as_ref()
                .unwrap()
                .report()
                .current_intent
                .unwrap()
                .posture
        );
    }

    fn dispatched_job(
        host: &mut OpeningHost,
        snapshot: &ActorSnapshot,
    ) -> (usize, JobId, ResourceAmount) {
        let mut step = host.plans[0].clone();
        step.definition = "armsolar".into();
        let index = host.plans.len();
        let job = JobId(1 + index as u64);
        let cost = snapshot.profiles["armsolar"].cost;
        assert!(host.strategic_job_allowed(snapshot, index, &step).unwrap());
        host.plans.push(step);
        let reservation = ReservationId(job.0);
        host.ledger
            .reserve(
                ReservationRequest {
                    id: reservation,
                    authorization: AuthorizationId(1),
                    owner: ControllerId(3),
                    amount: cost,
                },
                snapshot.tick,
            )
            .unwrap();
        host.ledger.commit(reservation, snapshot.tick).unwrap();
        host.reservations.insert(job, reservation);
        host.bridge
            .register(ConstructionSubmission {
                job,
                builder: UnitId(1),
                definition: "armsolar".into(),
                deadline: host.limit,
                proposal: ProposalId(1),
                sequence: 1,
                tick: snapshot.tick,
            })
            .unwrap();
        host.submitted.insert(index);
        host.record_strategic_dispatch(snapshot, index, job)
            .unwrap();
        (index, job, cost)
    }

    #[test]
    fn host_reconciles_actual_cancellation_charge_and_unknown_keeps_full_hold() {
        let (mut host, mut snapshot) = ready_host(macro_core::StrategicAssignment::EconomyFirst);
        let (_, job, cost) = dispatched_job(&mut host, &snapshot);
        let spent = cost.scale(0.5);
        host.ledger
            .record_spend(ReservationId(job.0), spent)
            .unwrap();
        host.ledger.cancel(ReservationId(job.0)).unwrap();
        snapshot.tick = Tick(1);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert_eq!(host.ledger.used(AuthorizationId(1)), spent);
        assert_eq!(
            host.macro_planner
                .as_ref()
                .unwrap()
                .report()
                .category_charges
                .economy,
            spent
        );
        host.reservations.remove(&job);
        snapshot.tick = Tick(2);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        let runtime = host.macro_planner.as_ref().unwrap();
        assert_eq!(runtime.report().category_charges.economy, cost);
        assert!(
            !runtime
                .controller
                .check_admission(
                    JobId(999),
                    macro_core::MacroCategory::Economy,
                    ResourceAmount::new(1., 0.),
                    snapshot.tick
                )
                .allowed()
        );
    }

    #[test]
    fn established_strategy_throttles_identical_deferrals_and_wakes_when_accounting_returns() {
        let (mut host, mut snapshot) = ready_host(macro_core::StrategicAssignment::EconomyFirst);
        let (_, job, _) = dispatched_job(&mut host, &snapshot);
        let reservation = host.reservations.remove(&job).unwrap();
        let interval = host.macro_planner.as_ref().unwrap().config.decision_interval_ticks;
        snapshot.tick = Tick(interval + 1);
        host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
        assert!(!host.refresh_strategic(&snapshot).unwrap().is_empty());
        let decisions = host.macro_planner.as_ref().unwrap().controller.records().len();
        snapshot.tick = Tick(interval + 2);
        host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
        assert!(host.refresh_strategic(&snapshot).unwrap().is_empty());
        assert_eq!(host.macro_planner.as_ref().unwrap().controller.records().len(), decisions);
        host.reservations.insert(job, reservation);
        snapshot.tick = Tick(interval + 3);
        host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
        assert!(!host.refresh_strategic(&snapshot).unwrap().is_empty());
        assert_eq!(host.macro_planner.as_ref().unwrap().controller.records().len(), decisions + 1);
    }

    #[test]
    fn bootstrap_latches_after_completion_and_activation_not_a_progress_claim() {
        use ach_core::opening::ConstructionId;
        let (mut host, mut snapshot) = host(true);
        host.initial_plan_len = 1;
        let job = JobId(1);
        host.bridge
            .register(ConstructionSubmission {
                job,
                builder: UnitId(1),
                definition: host.plans[0].definition.clone(),
                deadline: host.limit,
                proposal: ProposalId(1),
                sequence: 1,
                tick: Tick(0),
            })
            .unwrap();
        for (tick, kind) in [
            (1, E::Accepted),
            (
                2,
                E::Ordered {
                    project: ConstructionId(1),
                },
            ),
            (
                3,
                E::Placed {
                    project: ConstructionId(1),
                    frame: UnitId(2),
                },
            ),
            (
                4,
                E::Progress {
                    project: ConstructionId(1),
                    progress: 1.,
                    spent: ResourceAmount::new(50., 500.),
                },
            ),
            (
                5,
                E::Completed {
                    project: ConstructionId(1),
                    frame: UnitId(2),
                },
            ),
        ] {
            host.bridge.record(job, Tick(tick), kind).unwrap();
        }
        snapshot.tick = Tick(5);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert!(!host.macro_planner.as_ref().unwrap().bootstrap_ready);
        host.bridge
            .record(job, Tick(6), E::Activated { frame: UnitId(2) })
            .unwrap();
        snapshot.tick = Tick(6);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert!(host.macro_planner.as_ref().unwrap().bootstrap_ready);
        host.bridge
            .record(
                job,
                Tick(7),
                E::Lost {
                    project: Some(ConstructionId(1)),
                    spent: ResourceAmount::new(50., 500.),
                },
            )
            .unwrap();
        snapshot.tick = Tick(7);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert!(host.macro_planner.as_ref().unwrap().bootstrap_ready);
    }

    #[test]
    fn alarm_maintain_poll_cannot_postpone_the_next_real_admission_epoch() {
        let (mut host, mut snapshot) = ready_host(macro_core::StrategicAssignment::MilitaryFirst);
        snapshot.contacts.push(Contact {
            id: UnitId(999),
            position: Point2::new(host.home.x + 200., host.home.z),
            identity: Some("armwar".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        snapshot.tick = Tick(50);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert_eq!(
            host.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .intent()
                .unwrap()
                .epoch,
            1
        );
        snapshot.tick = Tick(150);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        let mut step = host.plans[0].clone();
        step.kind = OpeningStepKind::Produce;
        step.definition = "armwar".into();
        assert!(
            host.strategic_job_allowed(&snapshot, host.plans.len(), &step)
                .unwrap(),
            "an alarm that maintained the same posture must not delay the actual epoch refresh"
        );
    }

    #[test]
    fn unarmed_mobile_support_is_economy_while_damaging_mobile_and_static_are_military() {
        let (_, snapshot) = host(true);
        let mut profile = snapshot.profiles["armwar"].clone();
        profile.damage = 0.;
        profile.combat.nominal_dps = 0.;
        assert_eq!(category(&profile), macro_core::MacroCategory::Economy);
        profile.damage = 1.;
        assert_eq!(category(&profile), macro_core::MacroCategory::Military);
        profile.role = UnitRole::Structure;
        assert_eq!(category(&profile), macro_core::MacroCategory::Military);
        profile.role = UnitRole::Builder;
        assert_eq!(category(&profile), macro_core::MacroCategory::Economy);
    }

    #[test]
    fn strategic_energy_forecast_counts_stationary_helpers_and_excludes_travel() {
        use ach_core::opening::ConstructionId;
        let (mut host, mut snapshot) = ready_host(macro_core::StrategicAssignment::EconomyFirst);
        // Synthetic public rates isolate forecast arithmetic, never native unit data.
        snapshot.profiles.get_mut("armsolar").unwrap().cost.energy = 400.;
        snapshot.profiles.get_mut("armsolar").unwrap().build_time = 40.;
        snapshot.profiles.get_mut("armcom").unwrap().build_power = 1.;
        snapshot.profiles.get_mut("armck").unwrap().build_power = 3.;
        snapshot.resources.energy = 100.;
        let (_, job, _) = dispatched_job(&mut host, &snapshot);
        for (tick, kind) in [
            (1, E::Accepted),
            (
                2,
                E::Ordered {
                    project: ConstructionId(50),
                },
            ),
            (
                3,
                E::Placed {
                    project: ConstructionId(50),
                    frame: UnitId(2),
                },
            ),
        ] {
            host.bridge.record(job, Tick(tick), kind).unwrap();
        }
        host.sites.insert(job, (host.home, BuildFacing::East, None));
        let helper = &snapshot.profiles["armck"];
        snapshot.units.push(OwnUnit {
            id: UnitId(4),
            definition: "armck".into(),
            position: Point2::new(host.home.x + 24., host.home.z),
            health: helper.health,
            max_health: helper.health,
            active: true,
            role: UnitRole::Builder,
            range: helper.range,
            speed: helper.speed,
        });
        host.utility.insert(
            UnitId(4),
            (
                super::super::super::BuilderWorkChoice {
                    work: BuilderWorkKind::Assist { target: UnitId(2) },
                    destination: None,
                    reason: "source-rate fixture".into(),
                },
                Tick(300),
            ),
        );
        host.income.energy = 20.;
        snapshot.tick = Tick(300);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        let decision = host
            .macro_planner
            .as_ref()
            .unwrap()
            .controller
            .records()
            .last()
            .unwrap();
        assert_eq!(
            decision.input.net_energy_flow, -20.,
            "four build power consumes40E/s"
        );
        assert_eq!(
            decision.intent.as_ref().unwrap().posture,
            macro_core::StrategicPosture::RecoverEnergy
        );
        snapshot
            .units
            .iter_mut()
            .find(|u| u.id == UnitId(1))
            .unwrap()
            .position
            .x += 1000.;
        snapshot.tick = Tick(600);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert_eq!(
            host.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .records()
                .last()
                .unwrap()
                .input
                .net_energy_flow,
            20.,
            "traveling primary producer is excluded by the existing cash forecast's reach rule"
        );
    }

    #[test]
    fn bootstrap_energy_alarm_does_not_bury_the_later_real_strategic_decisions() {
        let (mut host, mut snapshot) = host(true);
        host.income.energy = 0.;
        host.upkeep.energy = 10.;
        snapshot.resources.energy = 0.;
        for tick in 1..=450 {
            snapshot.tick = Tick(tick);
            host.team
                .step(&snapshot, &AdapterFeedback::default())
                .unwrap();
            host.refresh_strategic(&snapshot).unwrap();
        }
        let runtime = host.macro_planner.as_ref().unwrap();
        assert!(
            runtime.controller.records().len() < 10,
            "a non-actionable pre-bootstrap emergency must not produce one row per simulation tick"
        );
        assert!(!runtime.controller.records_truncated());
        host.initial_plan_len = 0;
        snapshot.tick = Tick(451);
        host.team
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        host.refresh_strategic(&snapshot).unwrap();
        assert!(
            host.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .records()
                .iter()
                .any(|record| {
                    record.intent.as_ref().is_some_and(|intent| {
                        intent.posture == macro_core::StrategicPosture::RecoverEnergy
                    })
                })
        );
    }
}
