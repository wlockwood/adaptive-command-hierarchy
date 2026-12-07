//! Actor-legal investment selection; all placement/ownership gates stay downstream.
use super::*;
use ach_core::{opening_investment as policy, platoon_policy::PolicyBehavior, policy::DensePolicy};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningInvestmentConfig {
    pub behavior: PolicyBehavior,
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<DensePolicy>,
}
impl OpeningInvestmentConfig {
    pub fn validate(&self) -> Result<(), CoreError> {
        if let Some(model) = &self.model {
            policy::validate_model(model)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InvestmentOfferCensus {
    pub rows: Vec<crate::opening::EconomicOfferCensusRow>,
    pub truncated: bool,
    pub dropped_rows: u64,
}

pub(super) struct InvestmentRuntime {
    pub(super) census: Option<InvestmentOfferCensus>,
    pub(super) site_witnesses: Option<InvestmentSiteWitnesses>,
    pub(super) pending_site_witness: Option<investment_site_witness::PassSiteWitness>,
    config: Option<OpeningInvestmentConfig>,
    model: Option<DensePolicy>,
    rng: policy::InvestmentRng,
    multiwave: bool,
    probe: Option<(Tick, usize)>,
    commander_definition: String,
    pub(super) decisions: Vec<policy::InvestmentDecision>,
}
impl InvestmentRuntime {
    pub(super) fn new(
        config: Option<OpeningInvestmentConfig>,
        side: u8,
        commander: &str,
    ) -> Result<Self, AdapterError> {
        let model = if let Some(cfg) = &config {
            cfg.validate()?;
            Some(cfg.model.clone().map_or_else(policy::identity_model, Ok)?)
        } else {
            None
        };
        let seed = config.as_ref().map_or(0, |c| c.seed);
        Ok(Self {
            census: None,
            site_witnesses: None,
            pending_site_witness: None,
            config,
            model,
            rng: policy::InvestmentRng::for_side(seed, side),
            multiwave: false,
            probe: None,
            commander_definition: commander.into(),
            decisions: vec![],
        })
    }
    pub(super) fn with_multiwave(mut self, enabled: bool, probe: Option<(Tick, usize)>) -> Self {
        self.multiwave = enabled;
        self.probe = probe;
        self
    }
    pub(super) fn with_site_witnesses(mut self, enabled: bool) -> Self {
        self.site_witnesses = enabled.then(InvestmentSiteWitnesses::default);
        self
    }
    pub(super) fn with_census(mut self, enabled: bool) -> Self {
        self.census = enabled.then(|| InvestmentOfferCensus {
            rows: vec![],
            truncated: false,
            dropped_rows: 0,
        });
        self
    }
    pub(super) fn begin_census(
        &mut self,
        tick: Tick,
    ) -> Option<crate::opening::EconomicOfferCensusRow> {
        let census = self.census.as_mut()?;
        if census.rows.len() >= 16384 {
            census.truncated = true;
            census.dropped_rows += 1;
            return None;
        }
        Some(crate::opening::EconomicOfferCensusRow::new(tick))
    }
    pub(super) fn finish_census(
        &mut self,
        row: Option<crate::opening::EconomicOfferCensusRow>,
        status: &str,
    ) {
        if let Some(witness) = &mut self.site_witnesses { witness.status(status); }
        if let (Some(census), Some(mut row)) = (&mut self.census, row) {
            row.host_status = status.into();
            census.rows.push(row);
        }
    }
    pub(super) fn enabled(&self) -> bool {
        self.config.is_some()
    }
    pub(super) fn attach_job(&mut self, job: JobId) {
        if let Some(row) = self.decisions.last_mut()
            && row.action != policy::ACTION_DEFER {
                row.job = Some(job);
            }
    }
}

fn doctrine_offer_index(offers: &[crate::opening::EconomicConstructionOffer], action: usize) -> Option<usize> {
    let profile = ach_core::strategy_policy_v3::doctrine(action).ok()?;
    profile.construction_preference.iter().find_map(|definition|
        offers.iter().position(|offer| offer.definition == *definition))
        .or_else(|| (!offers.is_empty()).then_some(0))
}

impl OpeningHost {
    pub(super) fn choose_investment_offer(
        &mut self,
        s: &ActorSnapshot,
        forecast: &crate::opening::EconomicForecast,
        offers: &[crate::opening::EconomicConstructionOffer],
        busy: &BTreeSet<UnitId>,
    ) -> Result<Option<usize>, AdapterError> {
        let doctrine_choice = self.macro_planner.as_ref().and_then(|runtime| runtime.controller.active_doctrine())
            .and_then(|action| doctrine_offer_index(offers, action));
        let Some(config) = self.investment.config.as_ref() else {
            return Ok(doctrine_choice.or_else(|| (!offers.is_empty()).then_some(0)));
        };
        let decision_limit = if self.investment.multiwave {
            super::multiwave::INVESTMENT_RECORD_LIMIT
        } else {
            256
        };
        if self.investment.decisions.len() >= decision_limit {
            return Err(err("opening investment decision bound exhausted"));
        }
        let active = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.)
            .collect::<Vec<_>>();
        let assets = active
            .iter()
            .filter(|u| {
                u.role == UnitRole::Factory
                    || self
                        .siting
                        .catalog
                        .get_by_name(&u.definition)
                        .is_some_and(|(_, d)| d.strategic.extracts_metal > 0.)
            })
            .collect::<Vec<_>>();
        let current = s.current_contacts().collect::<Vec<_>>();
        let context = policy::InvestmentContext {
            side: s.side,
            tick: s.tick,
            horizon_ticks: self.limit.0,
            stocks: s.resources,
            capacity: forecast.capacity,
            income: forecast.income,
            upkeep: forecast.upkeep,
            committed: forecast.committed,
            remaining_authorization: forecast.remaining_authorization,
            expected_wind: forecast.expected_wind as f64,
            wind_allowed: forecast.wind_allowed,
            active_builders: active
                .iter()
                .filter(|u| u.role == UnitRole::Builder)
                .count() as u32,
            idle_builders: active
                .iter()
                .filter(|u| {
                    u.role == UnitRole::Builder
                        && !busy.contains(&u.id)
                        && !self.utility.contains_key(&u.id)
                })
                .count() as u32,
            mex_count: active
                .iter()
                .filter(|u| {
                    self.siting
                        .catalog
                        .get_by_name(&u.definition)
                        .is_some_and(|(_, d)| d.strategic.extracts_metal > 0.)
                })
                .count() as u32,
            power_count: active
                .iter()
                .filter(|u| matches!(u.definition.as_str(), "armsolar" | "armwin"))
                .count() as u32,
            llt_count: active.iter().filter(|u| u.definition == "armllt").count() as u32,
            factory_count: active
                .iter()
                .filter(|u| u.role == UnitRole::Factory)
                .count() as u32,
            combat_units: active.iter().filter(|u| u.role == UnitRole::Combat).count() as u32,
            current_contacts: current.len() as u32,
            contacts_near_assets: current
                .iter()
                .filter(|c| {
                    assets
                        .iter()
                        .any(|u| u.position.distance(c.position) <= 1000. + c.position_error)
                })
                .count() as u32,
            commander_health_fraction: active
                .iter()
                .find(|u| u.definition == self.investment.commander_definition)
                .map_or(0., |u| (u.health / u.max_health).clamp(0., 1.) as f64),
            offers: offers
                .iter()
                .map(|o| {
                    Ok(policy::LegalInvestmentOffer {
                        class: policy::InvestmentClass::from_definition(&o.definition)
                            .ok_or_else(|| err("unsupported investment offer class"))?,
                        source_cost: o.source_cost,
                        expected_return: o.expected_return,
                        travel_seconds: o.travel_seconds,
                        escort_value: o.site.escort_value,
                        site_status: match o.site.status {
                            crate::opening::ConstructionSiteStatus::HomeClear => {
                                policy::InvestmentSiteStatus::HomeClear
                            }
                            crate::opening::ConstructionSiteStatus::EscortedClear => {
                                policy::InvestmentSiteStatus::EscortedClear
                            }
                            crate::opening::ConstructionSiteStatus::NeedsEscort => {
                                policy::InvestmentSiteStatus::NeedsEscort
                            }
                            crate::opening::ConstructionSiteStatus::NeedsReposition => {
                                policy::InvestmentSiteStatus::NeedsReposition
                            }
                            _ => return Err(err("unsafe investment candidate")),
                        },
                    })
                })
                .collect::<Result<Vec<_>, AdapterError>>()?,
        };
        let mut row = policy::decide(
            self.investment
                .model
                .as_ref()
                .ok_or_else(|| err("missing investment model"))?,
            &context,
            config.behavior,
            &mut self.investment.rng,
        )?;
        if let Some((tick, action)) = self.investment.probe
            && tick <= s.tick
        {
            self.investment.probe = None;
            if tick == s.tick && row.mask[action] {
                let mut logits = [0.; policy::ACTION_COUNT];
                logits[action] = 1.;
                row = policy::decide_with_logits(&context, &logits, PolicyBehavior::Greedy,
                    &mut self.investment.rng)?;
            }
        }
        if let Some(index) = doctrine_choice {
            let action = policy::InvestmentClass::from_definition(&offers[index].definition)
                .ok_or_else(|| err("unsupported doctrine investment offer"))?.action();
            if row.mask[action] {
                let mut logits = [0.; policy::ACTION_COUNT];
                logits[action] = 1.;
                row = policy::decide_with_logits(&context, &logits, PolicyBehavior::Greedy,
                    &mut self.investment.rng)?;
            }
        }
        let index = if row.action == policy::ACTION_DEFER {
            None
        } else if doctrine_choice.is_some_and(|index| {
            policy::InvestmentClass::from_definition(&offers[index].definition)
                .is_some_and(|class| class.action() == row.action)
        }) {
            doctrine_choice
        } else {
            Some(
                offers
                    .iter()
                    .position(|o| {
                        policy::InvestmentClass::from_definition(&o.definition)
                            .is_some_and(|c| c.action() == row.action)
                    })
                    .ok_or_else(|| err("investment mask/offer mismatch"))?,
            )
        };
        if let Some(witness) = &mut self.investment.site_witnesses {
            witness.decision(s, self.investment.decisions.len(), offers, &current,
                self.investment.pending_site_witness.take());
        }
        self.investment.decisions.push(row);
        Ok(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn host(enabled: bool) -> OpeningHost {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
        let mut cfg: OpeningConfig =
            serde_json::from_slice(&std::fs::read(root.join("open-rolling.json")).unwrap())
                .unwrap();
        cfg.resolve_paths(&root);
        cfg.investment_policy = enabled.then_some(OpeningInvestmentConfig {
            behavior: PolicyBehavior::Teacher,
            seed: 17,
            model: None,
        });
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
        OpeningHost::new(
            0,
            &cfg,
            Arc::new(BTreeMap::new()),
            Arc::new(crate::opening::DefenseSiting::new(map, catalog)),
        )
        .unwrap()
    }
    fn forecast() -> crate::opening::EconomicForecast {
        crate::opening::EconomicForecast {
            stocks: ResourceAmount::new(100., 200.),
            capacity: ResourceAmount::new(1000., 1000.),
            income: ResourceAmount::new(2., 50.),
            upkeep: ResourceAmount::default(),
            committed: ResourceAmount::default(),
            remaining_authorization: ResourceAmount::new(1000., 10000.),
            expected_wind: 0.,
            wind_allowed: false,
        }
    }
    fn offer(def: &str) -> crate::opening::EconomicConstructionOffer {
        crate::opening::EconomicConstructionOffer {
            builder: UnitId(1),
            definition: def.into(),
            kind: OpeningStepKind::Build,
            position: Point2::new(800., 800.),
            facing: BuildFacing::South,
            source_cost: ResourceAmount::new(50., 200.),
            urgency: 1,
            expected_return: 100.,
            travel_seconds: 3.,
            reason: "test".into(),
            node_binding: None,
            site: crate::opening::ConstructionSiteAssessment {
                status: crate::opening::ConstructionSiteStatus::HomeClear,
                route: vec![Point2::new(800., 800.)],
                travel_seconds: 3.,
                escort_value: 0.,
            },
        }
    }
    #[test]
    fn doctrine_selects_among_existing_legal_construction_offers() {
        let offers = vec![offer("armllt"), offer("armmex"), offer("armsolar")];
        assert_eq!(doctrine_offer_index(&offers, 0), Some(1));
        assert_eq!(doctrine_offer_index(&offers, 1), Some(0));
        assert_eq!(doctrine_offer_index(&offers, 4), Some(2));
        assert_eq!(doctrine_offer_index(&offers[1..], 1), Some(0));
        assert_eq!(doctrine_offer_index(&[], 0), None);
    }
    #[test]
    fn doctrine_choice_reaches_the_real_teacher_hook_and_records_the_selected_job() {
        use ach_core::strategic_opening::{StrategicInput, StrategicOpeningConfig, CategoryAmounts};
        use ach_core::strategy_policy::StrategyActorObservationsV2;
        use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
        let mut host = host(true);
        let mut snapshot = ActorSnapshot::empty(0, Tick(2070), Point2::new(4096., 4096.));
        snapshot.resources = forecast().stocks;
        let mut model = ach_core::strategy_policy_v3::identity_model().unwrap();
        model.parameters[4 * (ach_core::strategy_policy_v3::INPUT_NAMES.len() + 1)] = 64.;
        let mut parent = super::super::strategic_runner::OpeningStrategicRuntime::new(StrategicOpeningConfig {
            doctrine_actuation: true, posture_policy: Some(model), ..Default::default()
        }).unwrap();
        parent.controller.set_actor_observations_v3(snapshot.tick, StrategyActorObservationsV3 {
            v2: StrategyActorObservationsV2 { net_metal_flow: 1., friendly_economy_count: 1,
                friendly_combat_value: 0., visible_hostile_combat_count: 0, visible_hostile_economy_count: 0,
                first_contact_tick: None, recent_casualty_metal: 0. },
            turrets: 0, mobile_combat: 0, commander_seen: false,
        }).unwrap();
        parent.controller.decide(StrategicInput {
            tick: snapshot.tick, horizon: Tick(9000), stocks: snapshot.resources, net_energy_flow: 1.,
            lifetime_limit: ResourceAmount::new(3000., 15000.), lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()), category_charges: Some(CategoryAmounts::default()),
            bootstrap_ready: true, bootstrap_economy: None, defense_shortfall: Some(0.), raid_shortfall: Some(0.),
            visible_opportunity: false, urgent_defense: false, anonymous_contacts: 0,
        }).unwrap();
        host.macro_planner = Some(parent);
        let offers = vec![offer("armmex"), offer("armwin"), offer("armsolar")];
        let selected = host.choose_investment_offer(&snapshot, &forecast(), &offers, &BTreeSet::new()).unwrap();
        assert_eq!(selected, Some(2));
        host.investment.attach_job(JobId(42));
        assert_eq!(host.investment.decisions.last().unwrap().job, Some(JobId(42)));
    }
    #[test]
    fn teacher_hook_preserves_actual_baseline_order_and_records_masks_and_job() {
        let mut host = host(true);
        let mut s = ActorSnapshot::empty(0, Tick(2070), Point2::new(4096., 4096.));
        s.resources = forecast().stocks;
        let offers = vec![offer("armmex"), offer("armsolar")];
        assert_eq!(
            host.choose_investment_offer(&s, &forecast(), &offers, &BTreeSet::new())
                .unwrap(),
            Some(0)
        );
        host.investment.attach_job(JobId(50));
        let row = &host.investment.decisions[0];
        assert_eq!(row.action, policy::ACTION_MEX);
        assert_eq!(row.teacher_action, row.action);
        assert_eq!(row.mask, [true, true, true, false]);
        assert_eq!(row.job, Some(JobId(50)));
        row.validate().unwrap();
    }
    #[test]
    fn disabled_hook_leaves_no_trace_and_empty_teacher_is_a_forced_defer() {
        let mut host = host(false);
        let s = ActorSnapshot::empty(0, Tick(2070), Point2::new(4096., 4096.));
        assert_eq!(
            host.choose_investment_offer(&s, &forecast(), &[offer("armmex")], &BTreeSet::new())
                .unwrap(),
            Some(0)
        );
        assert!(host.investment.decisions.is_empty());
        host.investment = InvestmentRuntime::new(
            Some(OpeningInvestmentConfig {
                behavior: PolicyBehavior::Teacher,
                seed: 17,
                model: None,
            }),
            0,
            "armcom",
        )
        .unwrap();
        assert_eq!(
            host.choose_investment_offer(&s, &forecast(), &[], &BTreeSet::new())
                .unwrap(),
            None
        );
        assert!(host.investment.decisions[0].forced());
        assert!(host.investment.decisions[0].job.is_none());
    }
    #[test]
    fn census_preserves_distinct_passes_at_same_tick_and_does_not_touch_actor_choices() {
        let mut a = host(true);
        let mut b = host(true);
        a.investment.config.as_mut().unwrap().behavior = PolicyBehavior::Sampled;
        b.investment.config.as_mut().unwrap().behavior = PolicyBehavior::Sampled;
        b.investment = b.investment.with_census(true);
        let mut snapshot = ActorSnapshot::empty(0, Tick(2070), Point2::new(4096., 4096.));
        for tick in [2070, 2070, 2160] {
            snapshot.tick = Tick(tick);
            let row = b.investment.begin_census(snapshot.tick);
            b.investment.finish_census(row, "off_cadence");
            let offers = vec![offer("armmex"), offer("armsolar")];
            assert_eq!(
                a.choose_investment_offer(&snapshot, &forecast(), &offers, &BTreeSet::new())
                    .unwrap(),
                b.choose_investment_offer(&snapshot, &forecast(), &offers, &BTreeSet::new())
                    .unwrap()
            );
        }
        assert_eq!(
            serde_json::to_value(&a.investment.decisions).unwrap(),
            serde_json::to_value(&b.investment.decisions).unwrap()
        );
        let census = b.investment.census.as_ref().unwrap();
        assert_eq!(census.rows.len(), 3);
        assert!(census.rows.iter().all(|row| row.stages.is_empty()));
        for tick in 0..16384 {
            let row = b.investment.begin_census(Tick(tick));
            b.investment.finish_census(row, "off_cadence");
        }
        assert!(b.investment.census.as_ref().unwrap().truncated);
        assert_eq!(b.investment.census.as_ref().unwrap().dropped_rows, 3);
        assert_eq!(b.investment.census.as_ref().unwrap().rows.len(), 16384);
    }
    #[test]
    fn host_early_return_is_not_a_failed_geometry_pass() {
        let mut host = host(true);
        host.investment = host.investment.with_census(true);
        let snapshot = ActorSnapshot::empty(0, Tick(2071), Point2::new(4096., 4096.));
        host.append_economic_work(&snapshot, false).unwrap();
        let row = &host.investment.census.as_ref().unwrap().rows[0];
        assert_eq!(row.host_status, "off_cadence");
        assert!(row.stages.is_empty());
        assert!(host.investment.decisions.is_empty());
    }
    include!("investment_scope_tests.rs");
    include!("investment_refill_budget_config_tests.rs");
}
