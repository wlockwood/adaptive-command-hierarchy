//! Host integration for optional economic decisions and bounded urgency leases.
use super::*;
use ach_core::build_priority::*;

fn doctrine_power_override(doctrine: Option<usize>, existing: Option<bool>) -> Option<bool> {
    if doctrine == Some(4) { Some(true) } else { existing }
}

pub(super) struct PreparedEconomicPrefix {
    pub(super) cfg: super::super::AdaptiveEconomyConfig,
    census: Option<crate::opening::EconomicOfferCensusRow>,
    capture_census: bool,
}
impl PreparedEconomicPrefix {
    pub(super) fn work_due(&self, s: &ActorSnapshot, refill: bool) -> bool {
        refill || s.tick.0.is_multiple_of(self.cfg.interval_ticks)
    }
}

impl OpeningHost {
    fn economic_offer_counts_toward_quota(&self, index: usize) -> bool {
        if self.retired_offers.contains(&index) {
            return false;
        }
        if !self.multiwave_economic_quota {
            return true;
        }
        let job = JobId(1 + index as u64 + self.side as u64 * 1_000_000);
        !self.bridge.job(job).is_some_and(|job| {
            matches!(job.state(), S::Canceled | S::Rejected)
                && job.spent() == ResourceAmount::default()
        })
    }
    pub(super) fn clear_idle_factory_exits(
        &mut self,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<(), AdapterError> {
        let previous = std::mem::take(&mut self.clearing_exits);
        if self.economic.is_none() {
            return Ok(());
        }
        for own in s.units.iter().filter(|u| {
            u.active
                && u.role == UnitRole::Builder
                && u.definition != "armcom"
                && !self.bridge.builder_busy(u.id)
                && !self.retreating.contains(&u.id)
        }) {
            let Some(destination) = super::super::factory_exit_clearance_goal(
                s,
                &self.siting.map,
                &self.siting.catalog,
                own.id,
            )?
            else {
                continue;
            };
            self.clearing_exits.insert(own.id);
            if previous.contains(&own.id) && !s.tick.0.is_multiple_of(15) {
                continue;
            }
            let epoch = self
                .team
                .roster()
                .token(own.id)
                .ok_or_else(|| err("unowned exit actor"))?
                .epoch;
            if self.utility.remove(&own.id).is_some() {
                let cancel = self.team.quartermaster_proposal(
                    CoreCommand::CancelOrders { unit: own.id },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&cancel, s, emitter)?;
                issued.push(cancel);
            }
            let p = self.team.quartermaster_proposal(
                CoreCommand::CombatIntent {
                    unit: own.id,
                    destination: Some(destination),
                    target: None,
                    pursuit: false,
                },
                epoch,
                self.limit,
            )?;
            self.pending.emit(&p, s, emitter)?;
            issued.push(p);
            if !previous.contains(&own.id) {
                self.economic_decisions.push(EconomicDecisionRecord {
                    tick: s.tick,
                    job: None,
                    builder: Some(own.id),
                    definition: own.definition.clone(),
                    position: destination,
                    decision: "clearing factory release lane before accepting more work".into(),
                });
            }
        }
        Ok(())
    }
    pub(super) fn reservations_for(
        &self,
        exclude: Option<usize>,
    ) -> Vec<super::super::ProposedFootprint> {
        self.plans
            .iter()
            .enumerate()
            .filter(|(i, p)| {
                Some(*i) != exclude
                    && p.kind == OpeningStepKind::Build
                    && (!self.submitted.contains(i)
                        || self
                            .bridge
                            .job(JobId(1 + *i as u64 + self.side as u64 * 1_000_000))
                            .is_some_and(|job| {
                                !matches!(
                                    job.state(),
                                    S::Completed | S::Canceled | S::Lost | S::Rejected
                                )
                            }))
            })
            .map(|(index, p)| super::super::ProposedFootprint {
                definition: p.definition.clone(),
                position: self.safe_power_siting.as_ref().and_then(|r|r.position(index)).unwrap_or(p.position),
                facing: p.facing,
            })
            .collect()
    }
    pub(super) fn prepare_economic_prefix(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<Option<PreparedEconomicPrefix>, AdapterError> {
        self.observe_expansion_sites(s)?;
        let mut census = self.investment.begin_census(s.tick);
        let capture_census = census.is_some();
        if census.is_none() && self.whole_job_enabled() {
            census = Some(crate::opening::EconomicOfferCensusRow::new(s.tick));
        }
        let Some(cfg) = self.economic.clone() else {
            self.investment.finish_census(
                if capture_census { census } else { None },
                "economy_disabled",
            );
            return Ok(None);
        };
        // Offers are bounded even when their producer disappears or their site
        // becomes unsafe/unreachable. No admission callback is needed to retire
        // them: a blocked expansion must not starve all later safe work.
        let expired = self
            .economic_steps
            .iter()
            .filter_map(|(index, offer)| {
                if self.submitted.contains(index) {
                    return None;
                }
                let job = JobId(1 + *index as u64 + self.side as u64 * 1_000_000);
                let offered = self
                    .economic_decisions
                    .iter()
                    .find(|r| r.job == Some(job) && r.decision.starts_with("offered:"))?
                    .tick;
                let knowledge_lapsed = offer.definition == "armmex"
                    && !self.extractor_offer_knowledge_allowed(s,offer);
                (knowledge_lapsed
                    || s.tick.0.saturating_sub(offered.0)
                        >= (cfg.max_one_way_seconds * 30.).ceil() as u64 + 300)
                    .then_some((*index, job, offer.clone(), knowledge_lapsed))
            })
            .collect::<Vec<_>>();
        for (index, job, offer, knowledge_lapsed) in expired {
            self.submitted.insert(index);
            self.retired_offers.insert(index);
            if let Some(request) = self.security_requests.get_mut(&job) {
                request.finished = true;
            }
            if !knowledge_lapsed {
                self.lost_sites
                    .entry(job)
                    .or_insert(super::super::LostConstructionSite {
                        position: offer.position,
                        tick: s.tick,
                    });
            }
            self.economic_decisions.push(EconomicDecisionRecord {
                tick: s.tick,
                job: Some(job),
                builder: Some(offer.builder),
                definition: offer.definition,
                position: offer.position,
                decision: if knowledge_lapsed {"economic offer retired: site knowledge no longer fresh; no construction ordered"}
                    else {"economic offer expired before dispatch; no construction ordered"}.into(),
            });
        }
        Ok(Some(PreparedEconomicPrefix {
            cfg,
            census,
            capture_census,
        }))
    }
    pub(super) fn append_economic_work(
        &mut self,
        s: &ActorSnapshot,
        refill: bool,
    ) -> Result<(), AdapterError> {
        let whole_job = self.whole_job_enabled();
        let prefix = if whole_job {
            // The actual every-pass prefix ran before the accounting frame.
            self.whole_job.economic_prefix.take()
        } else {
            self.prepare_economic_prefix(s)?
        };
        let Some(prefix) = prefix else {
            return Ok(());
        };
        let economic_due = prefix.work_due(s, refill);
        let PreparedEconomicPrefix {
            cfg,
            mut census,
            capture_census,
        } = prefix;
        // Preserve short-circuit order; later branches are not evaluated after a skip.
        if !(economic_due || whole_job && self.whole_job.military_due) {
            self.investment
                .finish_census(if capture_census { census } else { None }, "off_cadence");
            return Ok(());
        }
        if self.plans.len() >= 64 {
            self.investment
                .finish_census(if capture_census { census } else { None }, "plan_bound");
            return Ok(());
        }
        if !s.units.iter().any(|u| u.active && u.definition == "armck")
            && !self.bootstrap_commander_economy_ready()
        {
            self.investment.finish_census(
                if capture_census { census } else { None },
                "bootstrap_not_ready",
            );
            return Ok(());
        }
        if self
            .economic_steps
            .keys()
            .any(|i| !self.submitted.contains(i))
        {
            self.investment.finish_census(
                if capture_census { census } else { None },
                "unsubmitted_economic_work",
            );
            return Ok(());
        }
        if whole_job {
            if !economic_due {
                let allowed = self.try_counterpart_economic_query(s.tick);
                if let Some(row) = census.as_mut() {
                    row.count(
                        "publication",
                        if allowed {
                            "counterpart_attempt"
                        } else {
                            "counterpart_budget_wait"
                        },
                    );
                }
                if !allowed {
                    self.investment.finish_census(
                        if capture_census { census } else { None },
                        "counterpart_quote_budget_wait",
                    );
                    return Ok(());
                }
            } else if let Some(row) = census.as_mut() {
                row.count("publication", "economic_work_due");
            }
            if let Some(row) = census.as_mut() {
                row.count(
                    "publication",
                    if self.whole_job.military_due {
                        "military_work_due"
                    } else if self.whole_job.capability.is_some() {
                        "military_counterpart_existing_request"
                    } else {
                        "military_counterpart_unknown"
                    },
                );
            }
        }
        let busy = s
            .units
            .iter()
            .filter(|u| {
                self.bridge.builder_busy(u.id)
                    || self.retreating.contains(&u.id)
                    || self.clearing_exits.contains(&u.id)
            })
            .map(|u| u.id)
            .collect::<BTreeSet<_>>();
        let claimed = self
            .plans
            .iter()
            .enumerate()
            .filter(|(i, p)| p.definition == "armmex" && !self.retired_offers.contains(i))
            .map(|(_, p)| p.position)
            .collect::<Vec<_>>();
        let mut committed_known = true;
        let mut power_recipes = Vec::new();
        let mut power_recipes_bounded = true;
        let mut counted_assistants = BTreeSet::new();
        let committed = self
            .bridge
            .jobs()
            .filter(|j| {
                self.bridge.builder_busy(j.builder())
                    && !matches!(
                        j.state(),
                        S::Completed | S::Canceled | S::Lost | S::Rejected
                    )
            })
            .filter_map(|j| {
                let Some(own) = s.own(j.builder()) else {
                    committed_known = false;
                    return None;
                };
                let Some(producer) = s.profiles.get(&own.definition) else {
                    committed_known = false;
                    return None;
                };
                let Some(product) = s.profiles.get(j.definition()) else {
                    committed_known = false;
                    return None;
                };
                if j.progress() >= 1. || product.build_time <= 0. {
                    if j.progress() < 1. {
                        committed_known = false;
                    }
                    return None;
                }
                if !j.progress().is_finite()
                    || !producer.build_power.is_finite()
                    || producer.build_power <= 0.
                    || !product.build_time.is_finite()
                    || !product.cost.metal.is_finite()
                    || product.cost.metal < 0.
                    || !product.cost.energy.is_finite()
                    || product.cost.energy < 0.
                {
                    committed_known = false;
                }
                let helpers = j.frame().map_or(0., |frame| {
                    self.utility
                        .iter()
                        .filter(|(_, (choice, _))| {
                            choice.destination.is_none()
                                && choice.work == BuilderWorkKind::Assist { target: frame }
                        })
                        .filter_map(|(id, _)| {
                            let profile = s.own(*id).and_then(|u| s.profiles.get(&u.definition));
                            counted_assistants.insert(*id);
                            if profile
                                .is_none_or(|p| !p.build_power.is_finite() || p.build_power <= 0.)
                            {
                                committed_known = false;
                            }
                            profile.map(|p| p.build_power)
                        })
                        .sum::<f64>()
                });
                if cfg.resource_coupled_power {
                    if power_recipes.len() < resource_coupled_power::MAX_RECIPES {
                        power_recipes.push(resource_coupled_power::PowerRecipe {
                            job: j.job().0, producer: j.builder().0, cost: product.cost,
                            remaining: (1. - j.progress()).max(0.),
                            fraction_per_second: (producer.build_power + helpers) / product.build_time,
                        });
                    } else { power_recipes_bounded = false; }
                }
                Some(
                    product
                        .cost
                        .scale((producer.build_power + helpers) / product.build_time),
                )
            })
            .fold(ResourceAmount::default(), |a, b| a.plus(b));
        // Active repair or assistance outside this owned bridge is not a known
        // zero demand. No second profile/site/route query is needed to say so.
        if self.utility.iter().any(|(id, (choice, _))| {
            choice.destination.is_none()
                && (matches!(choice.work, BuilderWorkKind::Repair { .. })
                    || (matches!(choice.work, BuilderWorkKind::Assist { .. })
                        && !counted_assistants.contains(id)))
        }) {
            committed_known = false;
        }
        let forecast = super::super::EconomicForecast {
            stocks: s.resources,
            capacity: self.capacity,
            income: self.income,
            upkeep: self.upkeep,
            committed,
            remaining_authorization: self
                .ledger_limit
                .minus(self.ledger.used(AuthorizationId(1))),
            expected_wind: self.expected_wind,
            wind_allowed: self.wind_allowed,
        };
        let power_override = if cfg.resource_coupled_power {
            use resource_coupled_power::{PowerForecastBasis,PowerForecastOutcome,PowerForecastReason};
            // Current source consumer coverage only, not a future event theorem.
            // Resource-priced weapon/shield state is absent from ActorSnapshot;
            // do not infer its current draw is zero from a missing breakdown.
            let mut consumer_operations=0;
            let mut current_own_consumers=Vec::new();
            let mut current_reclaim=false;
            let current_consumer_capture_tick=self.current_own_power_consumers.as_ref().map(|c|c.tick);
            let capture=self.current_own_power_consumers.as_ref().filter(|c|c.known && c.tick==s.tick.0 && self.physical_tick==s.tick.0);
            let consumer_known = !self.pending.has_unsettled_actions() && s.units.len() <= 256 && s.units.iter().all(|u| {
                consumer_operations+=1;
                if !u.active || u.health <= 0. { return true; }
                consumer_operations+=256; // upper charge for bounded 256-entry lookup
                let Some(fact)=capture.and_then(|c|c.units.get(&u.id.0)) else {return false;};
                current_own_consumers.push(fact.clone());
                let Some(work)=fact.work.as_ref().filter(|w|w.tick==s.tick.0 && w.side==self.side
                    && w.unit==u.id.0 && w.definition==fact.definition) else {return false;};
                if work.repair_target.is_some() || work.unsupported_reclaim {return false;}
                if let Some(project)=work.construction_project {
                    // Current Native construction must be covered by the exact
                    // bridge recipe or its already-counted Assist contribution.
                    consumer_operations+=256; // bounded bridge prefix; absence remains Unknown
                    if work.reclaim_target.is_some() || !self.bridge.jobs().take(256).any(|j| {
                        j.project().is_some_and(|p|p.0==project) && j.progress()<1.
                            && (j.builder()==u.id || (counted_assistants.contains(&u.id)
                                && self.utility.get(&u.id).is_some_and(|(c,_)|c.destination.is_none()
                                    && j.frame().is_some_and(|f|c.work==BuilderWorkKind::Assist{target:f}))))
                    }) {return false;}
                }
                let desired=self.utility.get(&u.id);
                match work.reclaim_target {
                    Some(target)=>{
                        if work.construction_project.is_some() || !desired.is_some_and(|(c,_)|
                            c.destination.is_none() && c.work==BuilderWorkKind::Reclaim{target:UnitId(target)}) {return false;}
                        current_reclaim=true;
                    },
                    None=>if desired.is_some_and(|(c,_)|matches!(c.work,BuilderWorkKind::Reclaim{..})) {return false;},
                }
                self.siting.catalog.get_by_name(&u.definition).is_some_and(|(id,d)| {
                    fact.definition==id.0 && !fact.paid_cloak_active
                        && d.weapons.len() <= 64 && d.weapons.iter().all(|w| {
                            consumer_operations+=1;
                            w.energy_cost == 0. && w.metal_cost == 0. && w.shield_power_regen_energy == 0.
                        })
                })
            });
            let net = forecast.income.energy - forecast.upkeep.energy - forecast.committed.energy;
            let row = resource_coupled_power::forecast(PowerForecastRecord {
                tick:s.tick, physical_tick:self.physical_tick,
                basis:PowerForecastBasis::ConstantObservedRates,
                energy_demand_basis:if current_reclaim {resource_coupled_power::PowerEnergyDemandBasis::NominalCurrentRecipes}
                    else {resource_coupled_power::PowerEnergyDemandBasis::MetalConstrainedCurrentRates},
                workset_condition:current_reclaim.then_some(resource_coupled_power::PowerWorksetCondition::CurrentRecipesHeldConstant),
                outcome:PowerForecastOutcome::Unavailable, reason:PowerForecastReason::None,
                legacy_power_needed:net < 0. && forecast.stocks.energy < -net*cfg.energy_buffer_seconds,
                horizon_seconds:cfg.energy_buffer_seconds.min(self.limit.0.saturating_sub(s.tick.0) as f64 / 30.),
                stocks:forecast.stocks,income:forecast.income,upkeep:forecast.upkeep,capacity:forecast.capacity,
                current_recipe_facts_known:committed_known && power_recipes_bounded,
                current_rate_facts_known:self.duration_rates_known && self.physical_tick == s.tick.0,
                current_consumer_facts_known:consumer_known,
                current_consumer_capture_tick,current_own_consumers,
                storage_basis:None,metal_budget_intercept:None,metal_budget_slope:None,starting_energy_floor:None,
                minimum_margin:None, minimum_at_seconds:None,numerical_allowance:None,
                endpoints:0,operations:consumer_operations,recipes:power_recipes,
            });
            let suppress = row.suppresses_power();
            let fits = self.resource_coupled_power_forecasts.len() < resource_coupled_power::MAX_RECORDS
                && serde_json::to_vec(&row).is_ok_and(|bytes| bytes.len() <= resource_coupled_power::MAX_RECORD_BYTES);
            if fits {self.resource_coupled_power_forecasts.push(row);}
            else {self.resource_coupled_power_forecasts_omitted = self.resource_coupled_power_forecasts_omitted.saturating_add(1);}
            suppress.then_some(false)
        } else { None };
        let power_override = doctrine_power_override(self.macro_planner.as_ref()
            .and_then(|runtime| runtime.controller.active_doctrine()), power_override);
        let losses = self.lost_sites.values().cloned().collect::<Vec<_>>();
        let eligible_nodes = cfg.observed_expansion_sites.then(|| {
            self.siting
                .map
                .metal_nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| {
                    if census.is_some() {
                        self.expansion_offer_allowed_with_census(
                            s,
                            Point2::new(n.x, n.z),
                            census.as_mut(),
                        )
                    } else {
                        self.expansion_offer_allowed(s, Point2::new(n.x, n.z))
                    }
                })
                .map(|(index, _)| index)
                .collect::<BTreeSet<_>>()
        });
        let whole_job = self.whole_job_enabled();
        let categories = if whole_job {
            self.prepare_economic_categories(s)
        } else {
            BTreeMap::new()
        };
        let ranker = if whole_job {
            super::super::prepare_economic_construction_with_census
        } else {
            super::super::rank_economic_construction_with_census
        };
        let mut site_witness=self.investment.site_witnesses.as_ref()
            .map(|_|investment_site_witness::PassSiteWitness::default());
        let offers=if site_witness.is_some() {
            let facts=cfg.node_bound_extractor_sites.then(||self.extractor_node_facts(s,None));
            let mut sites=vec![];
            let offers=crate::opening::economy::economic_construction_for_host_with_site_witness(
                s,&self.siting.map,&self.siting.catalog,&cfg,&forecast,self.home,self.limit.0,
                &busy,&claimed,&losses,&self.reservations_for(None),eligible_nodes.as_ref(),
                census.as_mut(),whole_job,facts.as_ref(),power_override,&mut sites,site_witness.as_mut())?;
            if cfg.node_bound_extractor_sites {self.install_extractor_sites(sites);}
            offers
        } else if cfg.node_bound_extractor_sites {
            let facts=self.extractor_node_facts(s,None);
            let mut sites=vec![];
            let offers=if power_override.is_some() {
                crate::opening::economy::economic_construction_for_host_with_power_override(
                    s,&self.siting.map,&self.siting.catalog,&cfg,&forecast,self.home,self.limit.0,
                    &busy,&claimed,&losses,&self.reservations_for(None),eligible_nodes.as_ref(),
                    census.as_mut(),whole_job,Some(&facts),power_override,&mut sites)?
            } else {
                crate::opening::economy::economic_construction_for_host(
                    s,&self.siting.map,&self.siting.catalog,&cfg,&forecast,self.home,self.limit.0,
                    &busy,&claimed,&losses,&self.reservations_for(None),eligible_nodes.as_ref(),
                    census.as_mut(),whole_job,&facts,&mut sites)?
            };
            self.install_extractor_sites(sites);
            offers
        } else if power_override.is_some() {
            crate::opening::economy::economic_construction_for_host_with_power_override(
                s,&self.siting.map,&self.siting.catalog,&cfg,&forecast,self.home,self.limit.0,
                &busy,&claimed,&losses,&self.reservations_for(None),eligible_nodes.as_ref(),
                census.as_mut(),whole_job,None,power_override,&mut vec![])?
        } else {
            ranker(s,&self.siting.map,&self.siting.catalog,&cfg,&forecast,self.home,self.limit.0,
                &busy,&claimed,&losses,&self.reservations_for(None),eligible_nodes.as_ref(),census.as_mut())?
        };
        let mut legal = vec![];
        let mut ordinary_parent = vec![];
        let reserved = self.reservations_for(None);
        for offer in offers {
            let (parent_allowed, ordinary_allowed) = if whole_job {
                self.strategic_offer_preparation(s, &offer, &categories, census.as_mut())
            } else if census.is_some() {
                let allowed = self.strategic_offer_allowed_with_census(s, &offer, census.as_mut());
                (allowed, allowed)
            } else {
                let allowed = self.strategic_offer_allowed(s, &offer);
                (allowed, allowed)
            };
            if !parent_allowed {
                continue;
            }
            if offer.definition == "armmex"
                && !whole_job
                && !(if cfg.node_bound_extractor_sites {
                    self.bound_extractor_offer_allowed(s,&offer)?
                } else if census.is_some() {
                    self.expansion_offer_allowed_with_census(s, offer.position, census.as_mut())
                } else {
                    self.expansion_offer_allowed(s, offer.position)
                })
            {
                if let Some(row) = census.as_mut() {
                    row.count(&offer.definition, "host_vacancy_not_eligible");
                }
                continue;
            }
            let built = self
                .economic_steps
                .iter()
                .filter(|(i, old)| {
                    self.economic_offer_counts_toward_quota(**i) && old.definition == offer.definition
                })
                .count();
            let within_quota = if offer.definition == "armmex" {
                built < cfg.max_expansions
            } else if offer.definition == "armllt" {
                built < cfg.max_defenses
            } else {
                self.economic_steps
                    .iter()
                    .filter(|(i, old)| {
                        self.economic_offer_counts_toward_quota(**i)
                            && matches!(old.definition.as_str(), "armwin" | "armsolar")
                    })
                    .count()
                    < cfg.max_power_topups
            };
            if !within_quota {
                if let Some(row) = census.as_mut() {
                    row.count(&offer.definition, "host_quota");
                }
                continue;
            }
            let candidate = super::super::ProposedFootprint {
                definition: offer.definition.clone(),
                position: offer.position,
                facing: offer.facing,
            };
            let egress = self.siting.factory_egress_check(s, &candidate, &reserved)?;
            // The existing egress receipt has no typed known/unknown field;
            // conservatively refuse donation after any failed egress proof.
            if !egress.allowed
                && let Some(row) = census.as_mut() {
                    row.mark_quote_unknown_for_definition(
                        &offer.definition,
                        crate::opening::EconomicScanUnknown::UntypedEgress,
                    );
                }
            if let Some(row) = census.as_mut() {
                row.count(
                    &offer.definition,
                    if egress.allowed {
                        "host_egress_allowed"
                    } else {
                        "host_egress_rejected"
                    },
                );
            }
            if egress.allowed {
                legal.push(offer);
                ordinary_parent.push(ordinary_allowed);
                let doctrine_active = self.macro_planner.as_ref()
                    .is_some_and(|runtime| runtime.controller.active_doctrine().is_some());
                if !whole_job && !self.investment.enabled() && !doctrine_active {
                    break;
                }
            }
        }
        if whole_job {
            // Missing catalog/site knowledge is not a known-empty donor. The
            // original-pass census carries typed unknown branches; source bounds
            // are checked by the quote book and make incomplete scans unknown.
            let complete = [
                ach_core::strategic_opening::MacroCategory::Economy,
                ach_core::strategic_opening::MacroCategory::Military,
            ]
            .map(|category| {
                census
                    .as_ref()
                    .is_some_and(|row| row.quote_scan_complete_for(category, &categories))
            });
            self.whole_job.positions_omitted = self.whole_job.positions_omitted.saturating_add(
                census
                    .as_ref()
                    .map_or(0, |row| row.quote_positions_omitted()),
            );
            self.whole_job.economic_unknown = census.as_ref().map(|row| {
                [
                    ach_core::strategic_opening::MacroCategory::Economy,
                    ach_core::strategic_opening::MacroCategory::Military,
                ]
                .map(|category| row.quote_scan_unknowns_for(category, &categories))
            });
            self.whole_job_economic_pool(s, &legal, complete, &categories)?;
            if !economic_due {
                self.investment.finish_census(
                    if capture_census { census } else { None },
                    "quote_only_pass_evaluated",
                );
                return Ok(());
            }
            legal = legal
                .into_iter()
                .zip(ordinary_parent)
                .filter_map(|(offer, ordinary)| {
                    let supply = (offer.source_cost.metal == 0.
                        || forecast.stocks.metal > 0.
                        || forecast.income.metal > forecast.upkeep.metal)
                        && (offer.source_cost.energy == 0.
                            || forecast.stocks.energy > 0.
                            || forecast.income.energy > forecast.upkeep.energy);
                    let allowed = if offer.site.dispatchable() {
                        self.whole_job_economic_allowed(s, &offer)
                    } else {
                        ordinary
                    };
                    (allowed
                        && supply
                        && forecast.remaining_authorization.covers(offer.source_cost))
                    .then_some(offer)
                })
                .collect();
        }
        self.investment.finish_census(
            if capture_census { census } else { None },
            "offer_pass_evaluated",
        );
        self.investment.pending_site_witness=site_witness;
        let Some(choice) = self.choose_investment_offer(s, &forecast, &legal, &busy)? else {
            return Ok(());
        };
        let offer = legal.swap_remove(choice);
        let index = self.plans.len();
        let job = JobId(1 + index as u64 + self.side as u64 * 1_000_000);
        let producer = s
            .own(offer.builder)
            .ok_or_else(|| err("economic producer unavailable"))?
            .definition
            .clone();
        let product_profile = s.profiles.get(&offer.definition);
        let builder_profile = s.profiles.get(&producer);
        let work = product_profile.map_or(0., |p| p.build_time)
            / builder_profile.map_or(1., |p| p.build_power.max(1.));
        // This remains the exact legacy fallback. The new model never invents
        // missing source build power, cost or rate provenance.
        let nominal_deadline = ((offer.travel_seconds + work + 20.) * 30.)
            .ceil()
            .clamp(900., 9000.) as u64;
        let deadline_ticks = if cfg.streaming_construction_deadlines {
            let source_work =
                product_profile
                    .zip(builder_profile)
                    .and_then(|(product, builder)| {
                        (product.build_time.is_finite()
                            && product.build_time > 0.
                            && builder.build_power.is_finite()
                            && builder.build_power > 0.
                            && product.cost == offer.source_cost)
                            .then(|| product.build_time / builder.build_power)
                    });
            let mut record = super::construction_duration::new_plan_record(
                s.tick,
                job,
                nominal_deadline,
                &offer,
                &forecast,
                source_work,
                committed_known && self.duration_rates_known && self.physical_tick == s.tick.0,
            );
            record.forecast_provenance = Some(ConstructionForecastProvenance {
                physical_tick: Tick(self.physical_tick),
                snapshot_tick: s.tick,
                capture_tick_matches_snapshot: self.physical_tick == s.tick.0,
                native_rates_known: self.duration_rates_known,
                committed_demand_known: committed_known,
            });
            let ticks = record.applied_deadline_ticks;
            if self.construction_duration_estimates.len() < 64 {
                self.construction_duration_estimates.push(record);
            } else {
                self.construction_duration_estimates_omitted = self
                    .construction_duration_estimates_omitted
                    .saturating_add(1);
            }
            ticks
        } else {
            nominal_deadline
        };
        self.plans.push(OpeningBuildStep {
            kind: offer.kind,
            definition: offer.definition.clone(),
            position: offer.position,
            facing: offer.facing,
            deadline_ticks,
            producer_definition: Some(producer),
            require_previous_productive: false,
            after: Some(vec![]),
            siting: None,
            not_before_tick: None,
        });
        self.economic_decisions.push(EconomicDecisionRecord {
            tick: s.tick,
            job: Some(job),
            builder: Some(offer.builder),
            definition: offer.definition.clone(),
            position: offer.position,
            decision: format!("offered: {}", offer.reason),
        });
        if whole_job {
            self.bind_whole_job_economic(index, &offer);
        }
        self.economic_steps.insert(index, offer);
        self.investment.attach_job(job);
        Ok(())
    }
    pub(super) fn admit_construction(
        &mut self,
        s: &ActorSnapshot,
        index: usize,
        builder: UnitId,
        step: &OpeningBuildStep,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<bool, AdapterError> {
        if self.node_bound_extractors() && step.definition=="armmex" && self.economic_steps.contains_key(&index)
            && !self.bound_extractor_step_allowed(s,index,builder,step)? {return Ok(false);}
        if self.whole_job_has_selected(index) {
            return Ok(self.whole_job_cached_selected(s, index, builder, step));
        }
        if !self.node_bound_extractors() && step.definition == "armmex"
            && self.economic_steps.contains_key(&index)
            && !self.expansion_offer_allowed(s, step.position)
        {
            return Ok(false);
        }
        // All Build paths, including scripted non-economic openings, pass this
        // guard before authorization/spending. Reservations constrain placement
        // only; ordinary unit movement remains free to cross the corridor.
        let candidate = super::super::ProposedFootprint {
            definition: step.definition.clone(),
            position: step.position,
            facing: step.facing,
        };
        let egress =
            self.siting
                .factory_egress_check(s, &candidate, &self.reservations_for(Some(index)))?;
        if !egress.allowed {
            if self.last_egress_block.get(&index) != Some(&egress.reason) {
                self.last_egress_block.insert(index, egress.reason.clone());
                self.economic_decisions.push(EconomicDecisionRecord {
                    tick: s.tick,
                    job: Some(JobId(1 + index as u64 + self.side as u64 * 1_000_000)),
                    builder: Some(builder),
                    definition: step.definition.clone(),
                    position: step.position,
                    decision: format!("factory egress deferred: {}", egress.reason),
                });
            }
            return Ok(false);
        }
        self.last_egress_block.remove(&index);
        let Some(cfg) = &self.economic else {
            return Ok(true);
        };
        let losses = self.lost_sites.values().cloned().collect::<Vec<_>>();
        let mut safety_trace = (self.construction_safety.is_some() && index < self.initial_plan_len)
            .then(super::super::ConstructionSafetyTrace::default);
        let result = super::super::security::assess_construction_site_with_capture(
            s,
            &self.siting.map,
            &self.siting.catalog,
            builder,
            &step.definition,
            step.position,
            step.facing,
            self.home,
            &cfg.safety,
            &losses,
            &self.reservations_for(Some(index)),
            safety_trace.as_mut(),
        )?;
        let job = JobId(1 + index as u64 + self.side as u64 * 1_000_000);
        let status_changed =
            self.last_site_status.insert(index, result.status) != Some(result.status);
        if !result.dispatchable()
            && let (Some(capture), Some(trace)) = (&mut self.construction_safety, safety_trace)
        {
            // Several nominations can share the same refusal status. Keep the
            // preferred footprint evidence even if a different site got there first.
            let preferred_footprint = trace.refusal_branch == super::super::SafetyRefusalBranch::SiteFootprint
                && self.plans.get(index).is_some_and(|original| {
                    original.siting.is_some() && original.position == step.position
                });
            if status_changed || (preferred_footprint && !capture.records.iter().any(|row| {
                row.job == Some(job) && row.builder == builder
                    && row.trace.requested_site == Some(step.position)
                    && row.trace.refusal_branch == trace.refusal_branch
            })) {
                capture.record_mandatory_refusal(s.tick, job, builder, &step.definition, result.status, trace);
            }
        }
        if status_changed {
            self.economic_decisions.push(EconomicDecisionRecord {
                tick: s.tick,
                job: Some(job),
                builder: Some(builder),
                definition: step.definition.clone(),
                position: step.position,
                decision: format!("site admission: {:?}", result.status),
            });
        }
        if result.status == super::super::ConstructionSiteStatus::NeedsEscort {
            self.security_requests
                .entry(job)
                .or_insert(super::super::ProtectedSiteRequest {
                    job,
                    builder,
                    definition: step.definition.clone(),
                    position: step.position,
                    frame: None,
                    finished: false,
                    completed: false,
                });
        }
        if self.scheduling.event_driven_refill
            && result.status == super::super::ConstructionSiteStatus::NeedsReposition
        {
            // Keep a validated approach reserved on every update, including
            // ticks where its unchanged movement does not need reissuing.
            self.primary_approaches.insert(builder);
        }
        if result.status == super::super::ConstructionSiteStatus::NeedsReposition
            && (status_changed || s.tick.0.is_multiple_of(15))
            && let Some(destination) = result.route.iter().copied().find(|p| {
                s.own(builder)
                    .is_some_and(|u| u.position.distance(*p) > 0.5)
            }) {
                let epoch = self
                    .team
                    .roster()
                    .token(builder)
                    .ok_or_else(|| err("unowned reposition actor"))?
                    .epoch;
                if self.utility.remove(&builder).is_some() {
                    let cancel = self.team.quartermaster_proposal(
                        CoreCommand::CancelOrders { unit: builder },
                        epoch,
                        self.limit,
                    )?;
                    self.pending.emit(&cancel, s, emitter)?;
                    issued.push(cancel);
                }
                let p = self.team.quartermaster_proposal(
                    CoreCommand::CombatIntent {
                        unit: builder,
                        destination: Some(destination),
                        target: None,
                        pursuit: false,
                    },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&p, s, emitter)?;
                issued.push(p);
            }
        Ok(result.dispatchable())
    }
    pub(super) fn update_site_security(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<Vec<DecisionEvent>, AdapterError> {
        let Some(cfg) = &self.economic else {
            return Ok(vec![]);
        };
        for job in self.bridge.jobs() {
            let Some((position, _, _)) = self.sites.get(&job.job()) else {
                continue;
            };
            if position.distance(self.home) <= cfg.safety.home_radius {
                continue;
            }
            let finished = matches!(
                job.state(),
                S::Completed | S::Canceled | S::Lost | S::Rejected
            );
            self.security_requests.insert(
                job.job(),
                super::super::ProtectedSiteRequest {
                    job: job.job(),
                    builder: job.builder(),
                    definition: job.definition().into(),
                    position: *position,
                    frame: job.frame(),
                    finished,
                    completed: job.state() == S::Completed,
                },
            );
        }
        let requests = self.security_requests.values().cloned().collect::<Vec<_>>();
        let security = super::super::ConstructionSecurityConfig {
            home_center: self.home,
            home_radius: cfg.safety.home_radius,
            escort_radius: cfg.safety.escort_radius,
            min_escort_value: cfg.safety.min_escort_value,
            deadline_ticks: ((2. * cfg.max_one_way_seconds + 80.) * 30.).ceil() as u64,
        };
        if let Some(ops) = &mut self.operations {
            Ok(ops.update_construction_security(&mut self.team, s, &requests, &security)?)
        } else {
            Ok(vec![])
        }
    }
    pub(super) fn monitor_construction_safety(
        &mut self,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<(), AdapterError> {
        if self.economic.is_none() || !s.tick.0.is_multiple_of(15) {
            return Ok(());
        }
        if let Some(runtime) = &mut self.bounded_builder_escape {
            let current = super::super::bounded_builder_escape::input_capacity(
                s.map_size, s.units.len(), s.contacts.len(), self.siting.map.static_blockers.len(),
            ) && self.team.validate_opening_observation(s).is_ok();
            runtime.reconcile(s.tick, |builder, epoch| {
                current && s.own(builder).is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
                    && self.team.opening_member_ready(builder)
                    && self.team.roster().token(builder).is_some_and(|t| t.owner == ControllerId(3) && t.epoch == epoch)
            });
        }
        let monitor_capture_scope = self.construction_safety.is_some() && self.submitted.len() < self.initial_plan_len;
        if monitor_capture_scope
            && let Some(capture) = &mut self.construction_safety {
                capture.monitor_unsubmitted_prefix_passes = capture.monitor_unsubmitted_prefix_passes.saturating_add(1);
            }
        self.sample_construction_risk(s);
        let unknown = self
            .siting
            .catalog
            .definitions()
            .iter()
            .flat_map(|d| d.weapons.iter())
            .filter(|w| w.damage > 0.)
            .map(|w| w.range)
            .fold(0., f32::max);
        let mut unsafe_builders = BTreeSet::new();
        let mut abort = vec![];
        for builder in s
            .units
            .iter()
            .filter(|u| u.active && u.role == UnitRole::Builder)
        {
            let radius = s
                .profiles
                .get(&builder.definition)
                .map_or(16., |p| p.combat.radius);
            if let super::super::ThreatScan::Discs(discs) =
                super::super::scan_threats(s, radius, Some(unknown))?
                && !super::super::segment_clear(&discs, builder.position, builder.position) {
                    unsafe_builders.insert(builder.id);
                }
        }
        for job in self.bridge.jobs().filter(|j| {
            !matches!(
                j.state(),
                S::Completed | S::Canceled | S::Lost | S::Rejected
            ) && !self.canceled.contains(&j.job())
        }) {
            let Some((position, _, _)) = self.sites.get(&job.job()) else {
                continue;
            };
            let radius = self.capabilities.get(job.definition()).map_or(32., |c| {
                (c.footprint[0] as f32).hypot(c.footprint[1] as f32) * 8.
            });
            let unsafe_site = match super::super::scan_threats(s, radius, Some(unknown))? {
                super::super::ThreatScan::Discs(discs) => {
                    !super::super::segment_clear(&discs, *position, *position)
                }
                _ => true,
            };
            if (unsafe_site
                || unsafe_builders.contains(&job.builder())
                || self.construction_risk_requires_review(s, job.job()))
                && let Some(project) = job.project() {
                    abort.push((
                        job.job(),
                        job.builder(),
                        project,
                        *position,
                        job.definition().to_string(),
                    ));
                }
        }
        for (job, builder, project, position, definition) in abort {
            if self.continue_construction_risk(s, job)? {
                unsafe_builders.remove(&builder);
                continue;
            }
            if self.construction_risk_forced_retreat(s, builder, job) {
                unsafe_builders.insert(builder);
            }
            let epoch = self.epochs[&job];
            self.team.register_opening_project(project, job, epoch)?;
            let p = self.team.quartermaster_proposal(
                CoreCommand::CancelConstruction {
                    builder,
                    project,
                    job,
                },
                epoch,
                self.limit,
            )?;
            self.pending.emit(&p, s, emitter)?;
            issued.push(p);
            self.canceled.insert(job);
            self.lost_sites
                .entry(job)
                .or_insert(super::super::LostConstructionSite {
                    position,
                    tick: s.tick,
                });
            self.economic_decisions.push(EconomicDecisionRecord {
                tick: s.tick,
                job: Some(job),
                builder: Some(builder),
                definition,
                position,
                decision:
                    "aborted: current observed weapon envelope threatens construction or builder"
                        .into(),
            });
        }
        self.retreating = unsafe_builders;
        for builder in self.retreating.clone() {
            if monitor_capture_scope
                && let Some(capture) = &mut self.construction_safety {
                    capture.monitor_unsubmitted_prefix_attempts = capture.monitor_unsubmitted_prefix_attempts.saturating_add(1);
                }
            let own = s.own(builder).expect("active retreat actor");
            let radius = s
                .profiles
                .get(&own.definition)
                .map_or(16., |p| p.combat.radius);
            // A still-unsubmitted mandatory prefix is necessarily pre-bootstrap.
            // This diagnostic gate only reads existing queue/capture state.
            let mut monitor_trace = (monitor_capture_scope
                && self.construction_safety.as_ref().is_some_and(|c| c.wants_monitor(builder)))
                .then(|| {
                    let mut trace = super::super::ConstructionSafetyTrace { goals_not_evaluated: 5, ..Default::default() };
                    trace.builder(own, radius);
                    trace
                });
            let discs = if let Some(discs) = self.risk.discs.get(&builder) {
                if let Some(trace) = &mut monitor_trace {
                    trace.copy_escape_discs(discs, super::super::SafetyDiscProvenance::RiskRuntimeCopy);
                }
                discs.clone()
            } else {
                let scan_capture = monitor_trace.as_mut().map(|trace| {
                    trace.disc_provenance = Some(super::super::SafetyDiscProvenance::ActorScan);
                    trace.body_scan.insert(super::super::SafetyThreatScan::new(Some(unknown),
                        super::super::SafetyBoundProvenance::ClosedCatalogDamagingMaximum))
                });
                let super::super::ThreatScan::Discs(discs) =
                    super::super::builder_work::scan_threats_with_capture(s, radius, Some(unknown), scan_capture)?
                else {
                    if let (Some(capture), Some(mut trace)) = (&mut self.construction_safety, monitor_trace) {
                        trace.monitor_outcome = Some("scan_unbounded".into());
                        capture.record_monitor(s.tick, builder, trace);
                    }
                    continue;
                };
                if let Some(trace) = &mut monitor_trace {
                    trace.copy_escape_discs(&discs, super::super::SafetyDiscProvenance::ActorScan);
                }
                discs
            };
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
            let mut destination = None;
            for (goal_index, offset) in [
                Point2::new(0., 0.),
                Point2::new(-160., 0.),
                Point2::new(160., 0.),
                Point2::new(0., -160.),
                Point2::new(0., 160.),
            ].into_iter().enumerate() {
                let goal = Point2::new(self.home.x + offset.x, self.home.z + offset.z);
                let endpoint_clear = super::super::segment_clear(&discs, goal, goal);
                if let Some(trace) = &mut monitor_trace { trace.goal(goal_index, goal, endpoint_clear); }
                if !endpoint_clear {
                    continue;
                }
                let original_path = super::super::security::body_route(
                    s,
                    &self.siting.map,
                    &self.siting.catalog,
                    builder,
                    goal,
                    escaping,
                )?;
                if let Some(path) = original_path {
                    destination = path
                        .into_iter()
                        .skip(1)
                        .find(|p| own.position.distance(*p) > 0.5);
                    if let Some(trace) = &mut monitor_trace { trace.route_result(true, destination); }
                    if destination.is_some() {
                        break;
                    }
                } else if let Some(trace) = &mut monitor_trace { trace.route_result(false, None); }
            }
            if let Some(trace) = &mut monitor_trace {
                // This records the unchanged original five-goal producer only.
                trace.monitor_outcome = Some(if destination.is_some() { "selected_destination" } else { "goals_exhausted" }.into());
            }
            if destination.is_none() && self.bounded_builder_escape.is_some() {
                destination = self.bounded_escape_destination(s, builder, radius, unknown, &discs);
            }
            if let Some(destination) = destination {
                let epoch = self
                    .team
                    .roster()
                    .token(builder)
                    .ok_or_else(|| err("unowned retreat actor"))?
                    .epoch;
                let cancel = self.team.quartermaster_proposal(
                    CoreCommand::CancelOrders { unit: builder },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&cancel, s, emitter)?;
                issued.push(cancel);
                self.utility.remove(&builder);
                let p = self.team.quartermaster_proposal(
                    CoreCommand::CombatIntent {
                        unit: builder,
                        destination: Some(destination),
                        target: None,
                        pursuit: false,
                    },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&p, s, emitter)?;
                issued.push(p);
                self.economic_decisions.push(EconomicDecisionRecord {
                    tick: s.tick,
                    job: None,
                    builder: Some(builder),
                    definition: own.definition.clone(),
                    position: destination,
                    decision:
                        "retreat: public body-clear route increases separation from observed threat"
                            .into(),
                });
            }
            if let (Some(capture), Some(trace)) = (&mut self.construction_safety, monitor_trace) {
                capture.record_monitor(s.tick, builder, trace);
            }
        }
        Ok(())
    }
    /// Additional proposals only; original actual-pose/site admission retains Build authority.
    fn bounded_escape_destination(
        &mut self,
        s: &ActorSnapshot,
        builder: UnitId,
        radius: f32,
        unknown: f32,
        original_discs: &[super::super::ThreatDisc],
    ) -> Option<Point2> {
        use super::super::bounded_builder_escape as extra;
        if s.tick >= self.limit || original_discs.len() > extra::MAX_DISCS
            || !extra::input_capacity(s.map_size, s.units.len(), s.contacts.len(), self.siting.map.static_blockers.len())
            || self.team.validate_opening_observation(s).is_err()
            || !self.team.opening_member_ready(builder)
        { return None; }
        let token = self.team.roster().token(builder)?;
        if token.owner != ControllerId(3) { return None; }
        let own = s.own(builder).filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)?;
        if !self.bounded_builder_escape.as_mut()?.begin(builder, token.epoch, s.tick, own.position) {
            return None;
        }
        let mut full_discs = original_discs.to_vec();
        if self.risk.discs.contains_key(&builder) {
            // Preserve risk restrictions AND the unchanged full catalog-bound actor union.
            let Ok(super::super::ThreatScan::Discs(actor_discs)) =
                super::super::scan_threats(s, radius, Some(unknown)) else { return None; };
            if full_discs.len().saturating_add(actor_discs.len()) > extra::MAX_DISCS { return None; }
            full_discs.extend(actor_discs);
        }
        for goal in extra::nominate(&full_discs, own.position, s.map_size, radius)
            .into_iter().take(extra::MAX_ROUTES_PER_PASS)
        {
            // Unknown/failed routes spend work and never acquire movement permission.
            if !self.bounded_builder_escape.as_mut()?.route(builder) { break; }
            let Ok(Some(path)) = super::super::security::body_route(
                s, &self.siting.map, &self.siting.catalog, builder, goal,
                |a,b| extra::escapes(&full_discs,a,b),
            ) else { continue; };
            let Some(destination) = path.into_iter().skip(1).find(|p| own.position.distance(*p) > 0.5)
                else { continue; };
            if self.bounded_builder_escape.as_mut()?.moved(builder) { return Some(destination); }
            break;
        }
        None
    }
    pub(super) fn update_build_priorities(
        &mut self,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<(), AdapterError> {
        if !self
            .economic
            .as_ref()
            .is_some_and(|cfg| cfg.temporary_priority)
        {
            return Ok(());
        }
        let mut candidates = vec![];
        let mut assignments = BTreeMap::new();
        let replacing = issued
            .iter()
            .filter(|p| {
                matches!(
                    p.command,
                    CoreCommand::Build { .. }
                        | CoreCommand::BuilderWork { .. }
                        | CoreCommand::CancelOrders { .. }
                        | CoreCommand::CancelConstruction { .. }
                        | CoreCommand::CombatIntent {
                            destination: Some(_),
                            ..
                        }
                )
            })
            .map(|p| p.command.unit())
            .collect::<BTreeSet<_>>();
        let ids = self
            .current_projects
            .keys()
            .chain(self.priority_seen.keys())
            .copied()
            .collect::<BTreeSet<_>>();
        for builder in ids {
            let project = self
                .current_projects
                .get(&builder)
                .or_else(|| self.priority_seen.get(&builder))
                .copied()
                .expect("candidate project");
            let Some(job) = self.bridge.jobs().find(|j| j.project() == Some(project)) else {
                continue;
            };
            let current = self.current_projects.get(&builder) == Some(&project)
                && !self.canceled.contains(&job.job())
                && !replacing.contains(&builder)
                && !matches!(
                    job.state(),
                    S::Completed | S::Canceled | S::Lost | S::Rejected
                );
            let owned = s
                .own(builder)
                .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Builder);
            if current && owned {
                let epoch = self
                    .team
                    .roster()
                    .token(builder)
                    .ok_or_else(|| err("unowned priority actor"))?
                    .epoch;
                self.team
                    .register_opening_build_priority_assignment(builder, project, epoch)?;
                assignments.insert(builder, (project, epoch));
            } else {
                self.team.forget_opening_build_priority_assignment(builder);
            }
            let status = match job.state() {
                S::Completed => BuildPriorityProjectStatus::Complete,
                S::Canceled => BuildPriorityProjectStatus::Canceled,
                S::Lost | S::Rejected => BuildPriorityProjectStatus::Lost,
                _ => BuildPriorityProjectStatus::Active,
            };
            let safe = if let Some((site, _, _)) = self.sites.get(&job.job()) {
                let radius = s
                    .profiles
                    .get(
                        &s.own(builder)
                            .map(|u| u.definition.clone())
                            .unwrap_or_default(),
                    )
                    .map_or(16., |p| p.combat.radius);
                match super::super::scan_threats(s, radius, super::super::unidentified_reach(s))? {
                    super::super::ThreatScan::Discs(discs) => s
                        .own(builder)
                        .is_some_and(|u| super::super::segment_clear(&discs, u.position, *site)),
                    _ => false,
                }
            } else {
                false
            };
            candidates.push(BuildPriorityCandidate {
                builder,
                project,
                urgency: if self.current_working.contains(&builder) {
                    *self.urgent_jobs.get(&job.job()).unwrap_or(&0)
                } else {
                    0
                },
                owned,
                live: owned,
                safe: safe
                    || (current && owned && self.construction_risk_priority_safe(s, job.job())),
                current_assignment: current,
                status,
                progress: job.progress(),
            });
        }
        self.pending.set_build_priority_assignments(assignments);
        let changes = self.priority.reconcile(s.tick, &candidates);
        for mut change in changes {
            if change.high {
                change.expires = change.expires.min(self.limit);
            }
            // A clear for an old project must not revoke a new assignment.
            let can_emit = s
                .own(change.builder)
                .is_some_and(|u| u.active && u.health > 0.)
                && (change.high
                    || self
                        .current_projects
                        .get(&change.builder)
                        .is_none_or(|p| *p == change.project));
            if can_emit {
                let epoch = self
                    .team
                    .roster()
                    .token(change.builder)
                    .ok_or_else(|| err("unowned priority actor"))?
                    .epoch;
                let p = self.team.quartermaster_proposal(
                    CoreCommand::SetBuildPriority {
                        builder: change.builder,
                        project: change.project,
                        high: change.high,
                        expires: change.expires,
                    },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&p, s, emitter)?;
                issued.push(p);
            }
            self.priority_events.push(BuildPriorityEvent {
                tick: s.tick,
                change,
            });
        }
        self.priority_seen = self.current_projects.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_doctrine_requests_power_even_when_normal_forecast_suppresses_it() {
        assert_eq!(doctrine_power_override(Some(4), Some(false)), Some(true));
        assert_eq!(doctrine_power_override(Some(1), Some(false)), Some(false));
        assert_eq!(doctrine_power_override(None, None), None);
    }
    fn host() -> OpeningHost {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
        let mut cfg: OpeningConfig =
            serde_json::from_slice(&std::fs::read(root.join("open-protected.json")).unwrap())
                .unwrap();
        cfg.resolve_paths(&root);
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
        OpeningHost::new(0, &cfg, Arc::new(BTreeMap::new()), siting).unwrap()
    }
    #[test]
    fn schema_two_releases_quota_for_canceled_zero_spend_economic_jobs() {
        let mut host = host();
        let index = host.plans.len();
        let job = JobId(1 + index as u64);
        let project = ach_core::opening::ConstructionId(36);
        host.bridge.register(ConstructionSubmission {
            job, builder: UnitId(1), definition: "armllt".into(), deadline: Tick(1000),
            proposal: ProposalId(1), sequence: 1, tick: Tick(0),
        }).unwrap();
        host.bridge.record(job, Tick(1), E::Ordered { project }).unwrap();
        host.bridge.record(job, Tick(2), E::Canceled { project, spent: ResourceAmount::default() }).unwrap();
        assert!(host.economic_offer_counts_toward_quota(index));
        host.multiwave_economic_quota = true;
        assert!(!host.economic_offer_counts_toward_quota(index));
        assert!(host.economic_offer_counts_toward_quota(index + 1), "pending offers reserve quota");
        host.retired_offers.insert(index + 1);
        assert!(!host.economic_offer_counts_toward_quota(index + 1), "retired offers release quota");

        let paid_index = index + 2;
        let paid_job = JobId(1 + paid_index as u64);
        let paid_project = ach_core::opening::ConstructionId(37);
        host.bridge.register(ConstructionSubmission {
            job: paid_job, builder: UnitId(1), definition: "armllt".into(), deadline: Tick(1000),
            proposal: ProposalId(2), sequence: 2, tick: Tick(3),
        }).unwrap();
        host.bridge.record(paid_job, Tick(4), E::Ordered { project: paid_project }).unwrap();
        host.bridge.record(paid_job, Tick(5), E::Canceled {
            project: paid_project, spent: ResourceAmount::new(1., 0.),
        }).unwrap();
        assert!(host.economic_offer_counts_toward_quota(paid_index), "paid work retains lifetime quota");
    }
    #[test]
    fn only_pending_builds_reserve_plots_after_submission_not_retired_factories() {
        let mut host = host();
        host.plans.truncate(1);
        host.plans[0].definition = "armlab".into();
        assert_eq!(host.reservations_for(None).len(), 1);
        host.bridge
            .register(ConstructionSubmission {
                job: JobId(1),
                builder: UnitId(1),
                definition: "armlab".into(),
                deadline: Tick(1000),
                proposal: ProposalId(1),
                sequence: 1,
                tick: Tick(0),
            })
            .unwrap();
        host.submitted.insert(0);
        assert_eq!(host.reservations_for(None).len(), 1);
        let project = ach_core::opening::ConstructionId(10);
        host.bridge
            .record(JobId(1), Tick(1), E::Ordered { project })
            .unwrap();
        host.bridge
            .record(
                JobId(1),
                Tick(2),
                E::Canceled {
                    project,
                    spent: ResourceAmount::default(),
                },
            )
            .unwrap();
        assert!(host.reservations_for(None).is_empty());
    }
    #[test]
    fn scripted_builds_without_adaptive_economy_cannot_block_factory_front() {
        let mut host = host();
        host.economic = None;
        let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(4096., 4096.));
        for (id, name, position) in [
            (1, "armcom", Point2::new(640., 768.)),
            (2, "armlab", Point2::new(1024., 1024.)),
        ] {
            let d = host.siting.catalog.get_by_name(name).unwrap().1;
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: name.into(),
                position,
                health: d.health,
                max_health: d.health,
                active: true,
                role: crate::observation::role(d),
                range: 0.,
                speed: d.movement.max_speed,
            });
            s.own_kinematics.insert(
                UnitId(id),
                OwnKinematics {
                    heading: 0.,
                    realized_velocity: None,
                },
            );
        }
        host.team.step(&s, &Default::default()).unwrap();
        let step = OpeningBuildStep {
            kind: OpeningStepKind::Build,
            definition: "armsolar".into(),
            position: Point2::new(1200., 1024.),
            facing: BuildFacing::East,
            deadline_ticks: 900,
            producer_definition: None,
            require_previous_productive: false,
            after: Some(vec![]),
            siting: None,
            not_before_tick: None,
        };
        // Remove unrelated template reservations; this is the actual static case.
        host.plans = vec![step.clone()];
        struct Probe {
            host: OpeningHost,
            s: ActorSnapshot,
            step: OpeningBuildStep,
            allowed: Option<bool>,
        }
        impl Strategy for Probe {
            fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
                self.allowed = Some(
                    self.host
                        .admit_construction(&self.s, 0, UnitId(1), &self.step, emitter, &mut vec![])
                        .unwrap(),
                );
            }
        }
        let mut controller = StrategyController::new(
            0,
            StrategyCadence::EVERY_TICK,
            Probe {
                host,
                s,
                step,
                allowed: None,
            },
        );
        let actions = controller.poll(&StrategyObservation {
            tick: 10,
            side: 0,
            map_size: Vec2::new(4096., 4096.),
            metal: Default::default(),
            energy: Default::default(),
            entities: vec![],
            fire_intents: vec![],
            resource_sites: vec![],
        });
        assert_eq!(controller.strategy().allowed, Some(false));
        assert!(actions.is_empty());
        assert!(
            controller
                .strategy()
                .host
                .economic_decisions
                .last()
                .unwrap()
                .decision
                .starts_with("factory egress deferred:")
        );
    }
    #[test]
    fn completed_project_with_a_lingering_native_assist_task_cannot_be_reenrolled() {
        let mut host = host();
        let builder = UnitId(999);
        let job = JobId(1);
        let project = ach_core::opening::ConstructionId(10);
        let mut s = ActorSnapshot::empty(0, Tick(100), Point2::new(4096., 4096.));
        s.units.push(OwnUnit {
            id: builder,
            definition: "armck".into(),
            position: Point2::new(1000., 1000.),
            health: 760.,
            max_health: 760.,
            active: true,
            role: UnitRole::Builder,
            range: 0.,
            speed: 33.,
        });
        host.team.step(&s, &Default::default()).unwrap();
        host.bridge
            .register(ConstructionSubmission {
                job,
                builder,
                definition: "armflea".into(),
                deadline: Tick(1000),
                proposal: ProposalId(1),
                sequence: 1,
                tick: Tick(0),
            })
            .unwrap();
        host.bridge
            .record(job, Tick(1), E::Ordered { project })
            .unwrap();
        host.bridge
            .record(
                job,
                Tick(2),
                E::Completed {
                    project,
                    frame: UnitId(1000),
                },
            )
            .unwrap();
        host.current_projects.insert(builder, project);
        host.current_working.insert(builder);
        struct Probe {
            host: OpeningHost,
            s: ActorSnapshot,
            error: Option<String>,
        }
        impl Strategy for Probe {
            fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
                self.error = self
                    .host
                    .update_build_priorities(&self.s, emitter, &mut vec![])
                    .err()
                    .map(|e| e.to_string());
            }
        }
        let mut controller = StrategyController::new(
            0,
            StrategyCadence::EVERY_TICK,
            Probe {
                host,
                s,
                error: None,
            },
        );
        let actions = controller.poll(&StrategyObservation {
            tick: 100,
            side: 0,
            map_size: Vec2::new(4096., 4096.),
            metal: Default::default(),
            energy: Default::default(),
            entities: vec![],
            fire_intents: vec![],
            resource_sites: vec![],
        });
        assert!(
            controller.strategy().error.is_none(),
            "{:?}",
            controller.strategy().error
        );
        assert!(actions.is_empty());
    }
    #[test]
    fn pending_economic_offer_expires_without_a_producer_or_admission_callback() {
        let mut host = host();
        let index = host.plans.len();
        let job = JobId(1 + index as u64);
        let position = Point2::new(1792., 1920.);
        host.economic_steps.insert(
            index,
            super::super::super::EconomicConstructionOffer {
                builder: UnitId(999),
                definition: "armmex".into(),
                kind: OpeningStepKind::Build,
                position,
                facing: BuildFacing::East,
                source_cost: ResourceAmount::new(50., 500.),
                urgency: 1,
                expected_return: 10.,
                travel_seconds: 10.,
                reason: "test".into(),
                node_binding: None,
                site: super::super::super::ConstructionSiteAssessment {
                    status: super::super::super::ConstructionSiteStatus::NeedsEscort,
                    route: vec![],
                    travel_seconds: 10.,
                    escort_value: 0.,
                },
            },
        );
        host.economic_decisions.push(EconomicDecisionRecord {
            tick: Tick(90),
            job: Some(job),
            builder: Some(UnitId(999)),
            definition: "armmex".into(),
            position,
            decision: "offered: test".into(),
        });
        host.security_requests.insert(
            job,
            super::super::super::ProtectedSiteRequest {
                job,
                builder: UnitId(999),
                definition: "armmex".into(),
                position,
                frame: None,
                finished: false,
                completed: false,
            },
        );
        let mut snapshot = ActorSnapshot::empty(0, Tick(1739), Point2::new(4096., 4096.));
        host.append_economic_work(&snapshot, false).unwrap();
        assert!(!host.submitted.contains(&index));
        snapshot.tick = Tick(1740);
        host.append_economic_work(&snapshot, false).unwrap();
        assert!(host.submitted.contains(&index));
        assert!(host.security_requests[&job].finished);
        assert!(host.bridge.job(job).is_none());
        assert_eq!(
            host.ledger.used(AuthorizationId(1)),
            ResourceAmount::default()
        );
        assert_eq!(host.lost_sites[&job].tick, snapshot.tick);
        assert!(
            host.economic_decisions
                .last()
                .unwrap()
                .decision
                .contains("no construction ordered")
        );
    }
    #[test]
    fn lost_vacancy_retires_an_unsubmitted_offer_without_a_false_site_loss() {
        let mut host = host();
        host.expansion =
            super::super::expansion_runner::ExpansionRuntime::new(true, &host.siting.map).unwrap();
        let n = &host.siting.map.metal_nodes[0];
        let p = Point2::new(n.x, n.z);
        let index = host.plans.len();
        let job = JobId(1 + index as u64);
        let offer=serde_json::from_value(serde_json::json!({"builder":999,"definition":"armmex","kind":"build",
            "position":p,"facing":"east","source_cost":{"metal":50.,"energy":500.},"urgency":1,
            "expected_return":10.,"travel_seconds":10.,"reason":"test","site":{"status":"needs_escort",
                "route":[],"travel_seconds":10.,"escort_value":0.}})).unwrap();
        host.economic_steps.insert(index, offer);
        host.economic_decisions.push(EconomicDecisionRecord {
            tick: Tick(90),
            job: Some(job),
            builder: Some(UnitId(999)),
            definition: "armmex".into(),
            position: p,
            decision: "offered: test".into(),
        });
        let s = ActorSnapshot::empty(0, Tick(1000), Point2::new(4096., 4096.));
        host.append_economic_work(&s, false).unwrap();
        assert!(host.retired_offers.contains(&index));
        assert!(host.bridge.job(job).is_none());
        assert!(!host.lost_sites.contains_key(&job));
        assert_eq!(
            host.ledger.used(AuthorizationId(1)),
            ResourceAmount::default()
        );
    }
    include!("reposition_wake_tests.rs");
    include!("refill_wake_tests.rs");
    include!("refill_budget_host_tests.rs");
}
