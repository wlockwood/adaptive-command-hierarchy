//! Opt-in host binding of public node knowledge; no referee occupancy reads.
use super::*;
use crate::opening::{ExpansionConfig, ExpansionLedger, NodeKey, SiteEvidence, SiteKnowledge};

pub(super) struct ExpansionRuntime {
    ledger: Option<ExpansionLedger>,
    rejections: BTreeSet<JobId>,
    labels: BTreeMap<NodeKey, &'static str>,
    node_facts: crate::opening::economy::ExtractorNodeFacts,
    prepared_sites: Vec<crate::opening::economy::PreparedExtractorSite>,
    observed_tick: Option<Tick>,
    observed_context: Option<(std::sync::Arc<minibar::CompiledMap>, std::sync::Arc<minibar::WorldCatalog>)>,
}

impl ExpansionRuntime {
    #[cfg(test)]
    pub(super) fn knowledge_for_test(&self,node:NodeKey,now:Tick)->Option<SiteKnowledge> {
        self.ledger.as_ref()?.knowledge(node,now)
    }
    pub(super) fn new(enabled: bool, map: &minibar::CompiledMap) -> Result<Self, AdapterError> {
        let nodes = map
            .metal_nodes
            .iter()
            .map(|n| ach_core::terrain::PublicMetalNode {
                x: n.x,
                y: n.y,
                z: n.z,
                yield_value: n.yield_value,
            })
            .collect::<Vec<_>>();
        Ok(Self {
            ledger: if enabled {
                Some(
                    ExpansionLedger::new(&nodes, ExpansionConfig::default())
                        .map_err(|_| err("invalid bounded expansion knowledge inputs"))?,
                )
            } else {
                None
            },
            rejections: Default::default(),
            labels: Default::default(),
            node_facts: Default::default(),
            prepared_sites: vec![],
            observed_tick: None,
            observed_context: None,
        })
    }
}

impl OpeningHost {
    pub(super) fn node_bound_extractors(&self)->bool {
        self.economic.as_ref().is_some_and(|c|c.node_bound_extractor_sites)
    }

    fn extractor_context_current(&self, s: &ActorSnapshot) -> bool {
        s.side == self.side && self.expansion.observed_tick == Some(s.tick)
            && self.siting.map.metal_field.is_none()
            && self.expansion.observed_context.as_ref().is_some_and(|(map, catalog)|
                std::sync::Arc::ptr_eq(map, &self.siting.map)
                    && std::sync::Arc::ptr_eq(catalog, &self.siting.catalog))
    }

    /// Reconcile pending claims AFTER the original prefix retirement mutation.
    /// Observed positions above are not snapped; planned positions use facing.
    pub(super) fn extractor_node_facts(
        &self,s:&ActorSnapshot,exclude:Option<usize>,
    )->crate::opening::economy::ExtractorNodeFacts {
        let mut facts=self.expansion.node_facts.clone();
        if !self.extractor_context_current(s) || self.expansion.ledger.is_none() {
            facts.incomplete=true;
            facts.reasons.insert(crate::opening::EconomicScanUnknown::Observation);
        }
        for (index,plan) in self.plans.iter().enumerate().filter(|(i,p)|
            Some(*i)!=exclude && p.kind==OpeningStepKind::Build && p.definition=="armmex"
                && !self.retired_offers.contains(i)) {
            let _=index;
            let binding=self.siting.catalog.get_by_name(&plan.definition)
                .and_then(|(_,p)|crate::opening::extractor_siting::bind_planned(
                    &self.siting.map,p,plan.position,plan.facing).ok());
            match binding {
                Some(b)=>{facts.claimed.insert(b.node);}
                None=>{facts.incomplete=true;facts.reasons.insert(crate::opening::EconomicScanUnknown::Observation);}
            }
        }
        if facts.incomplete {
            facts.unknown.extend(0..self.siting.map.metal_nodes.len());
        }
        facts
    }

    pub(super) fn install_extractor_sites(&mut self,sites:Vec<crate::opening::economy::PreparedExtractorSite>) {
        self.expansion.prepared_sites=sites;
    }

    /// Identity-based freshness for the ORIGINAL offdue retirement rule. No LOS
    /// query, vacancy refresh or new retirement policy is introduced here.
    pub(super) fn extractor_offer_knowledge_allowed(
        &self,s:&ActorSnapshot,offer:&crate::opening::EconomicConstructionOffer,
    )->bool {
        if !self.node_bound_extractors() || offer.node_binding.is_none() {
            return self.expansion_offer_allowed(s,offer.position);
        }
        let binding=offer.node_binding.as_ref().expect("checked");
        self.expansion.ledger.as_ref().is_some_and(|ledger|
            matches!(ledger.knowledge(NodeKey(binding.node),s.tick),Some(SiteKnowledge::ObservedVacant{..})))
            && !s.contacts.iter().any(|c|c.position.distance(offer.position)<120.+c.position_error)
    }

    /// Same-pass facts avoid a second footprint query. On a later frame, derive
    /// exact identity and current coverage afresh; metadata alone is no grant.
    pub(super) fn bound_extractor_offer_allowed(
        &self,s:&ActorSnapshot,offer:&crate::opening::EconomicConstructionOffer,
    )->Result<bool,AdapterError> {
        if !self.node_bound_extractors() {return Ok(self.expansion_offer_allowed(s,offer.position));}
        if offer.definition!="armmex" || self.expansion.ledger.is_none()
            || !self.extractor_context_current(s) {return Ok(false);}
        let Some(builder)=s.own(offer.builder) else {return Ok(false);};
        if !builder.active || builder.health<=0. || builder.role!=UnitRole::Builder
            || !self.siting.catalog.get_by_name(&builder.definition).is_some_and(|(_,p)|
                p.strategic.build_options.iter().any(|n|n==&offer.definition)) {return Ok(false);}
        if let Some(binding)=&offer.node_binding {
            if self.expansion.node_facts.unknown.contains(&usize::from(binding.node)) {return Ok(false);}
            if self.expansion.prepared_sites.iter().any(|fact|
                fact.tick==s.tick && fact.builder==offer.builder && fact.facing==offer.facing && fact.binding==*binding
                    && offer.position==binding.position
                    && s.own(fact.builder).is_some_and(|u|u.active && u.health>0. && u.position==fact.builder_position)
                    && s.own(fact.observer).is_some_and(|u|u.active && u.health>0. && u.position==fact.observer_position)
                    && s.own_sight_ranges.get(&fact.observer)==Some(&fact.observer_range)) {
                return Ok(true);
            }
        }
        let Some((_,profile))=self.siting.catalog.get_by_name(&offer.definition) else {return Ok(false);};
        let Ok(binding)=crate::opening::extractor_siting::bind_planned(&self.siting.map,profile,offer.position,offer.facing)
            else {return Ok(false);};
        if binding.position!=offer.position || offer.node_binding.as_ref().is_some_and(|b|*b!=binding) {return Ok(false);}
        if self.expansion.node_facts.unknown.contains(&usize::from(binding.node)) {return Ok(false);}
        let Some(ledger)=&self.expansion.ledger else {return Ok(false);};
        if !matches!(ledger.knowledge(NodeKey(binding.node),s.tick),Some(SiteKnowledge::ObservedVacant{..})) {
            return Ok(false);
        }
        if s.contacts.iter().any(|c|c.position.distance(offer.position)<120.+c.position_error) {return Ok(false);}
        // Legacy centered offers retain their original node-plot coverage.
        if offer.node_binding.is_none() {return Ok(true);}
        Ok(crate::opening::footprint_ground_los_witness(s,&self.siting.map,&self.siting.catalog,
            offer.position,64.).map_err(err)?.is_some())
    }

    pub(super) fn bound_extractor_step_allowed(
        &self,s:&ActorSnapshot,index:usize,builder:UnitId,step:&OpeningBuildStep,
    )->Result<bool,AdapterError> {
        let Some(offer)=self.economic_steps.get(&index) else {return Ok(false);};
        if offer.builder!=builder || offer.definition!=step.definition
            || offer.position!=step.position || offer.facing!=step.facing {return Ok(false);}
        let Some((_,profile))=self.siting.catalog.get_by_name(&step.definition) else {return Ok(false);};
        let Ok(binding)=crate::opening::extractor_siting::bind_planned(&self.siting.map,profile,step.position,step.facing)
            else {return Ok(false);};
        let facts=self.extractor_node_facts(s,Some(index));
        if facts.claimed.contains(&binding.node) || facts.owned.contains(&binding.node)
            || facts.unknown.contains(&usize::from(binding.node)) {return Ok(false);}
        self.bound_extractor_offer_allowed(s,offer)
    }

    pub(super) fn observe_expansion_sites(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<(), AdapterError> {
        let Some(ledger) = self.expansion.ledger.as_mut() else {
            return Ok(());
        };
        if s.side != self.side {
            return Err(err("expansion observation belongs to another side"));
        }
        let keys = ledger.keys().collect::<Vec<_>>();
        let node_bound=self.economic.as_ref().is_some_and(|c|c.node_bound_extractor_sites);
        if node_bound {self.expansion.prepared_sites.clear();self.expansion.observed_tick=None;self.expansion.observed_context=None;}
        s.validate()?;
        let mut facts=crate::opening::economy::ExtractorNodeFacts::default();
        let mut bound_contacts=vec![];
        if node_bound {
            self.expansion.observed_tick=Some(s.tick);
            self.expansion.observed_context=Some((self.siting.map.clone(),self.siting.catalog.clone()));
            for unit in s.units.iter().filter(|u|u.health>0.) {
                let Some((_,profile))=self.siting.catalog.get_by_name(&unit.definition) else {
                    facts.incomplete=true;
                    facts.reasons.insert(crate::opening::EconomicScanUnknown::Catalog);
                    continue;
                };
                if profile.strategic.extracts_metal>0. {
                    match crate::opening::extractor_siting::bind_observed(&self.siting.map,profile,unit.position) {
                        Ok(binding)=>{facts.owned.insert(binding.node);}
                        Err(_)=>{facts.incomplete=true;facts.reasons.insert(crate::opening::EconomicScanUnknown::Observation);}
                    }
                }
            }
            for contact in s.contacts.iter().take(crate::opening::MAX_EXPANSION_CONTACTS) {
                let profile=contact.identity.as_ref().and_then(|n|self.siting.catalog.get_by_name(n)).map(|(_,p)|p);
                let bound=match profile {
                    Some(profile) if profile.strategic.extracts_metal<=0.=>None,
                    Some(profile) if contact.position_error==0.=>{
                        match crate::opening::extractor_siting::bind_observed(&self.siting.map,profile,contact.position) {
                            Ok(binding)=>Some(NodeKey(binding.node)),
                            Err(_)=>{facts.incomplete=true;facts.reasons.insert(crate::opening::EconomicScanUnknown::Observation);None}
                        }
                    }
                    _=>{facts.incomplete=true;facts.reasons.insert(crate::opening::EconomicScanUnknown::Observation);None}
                };
                bound_contacts.push(bound);
            }
            if s.contacts.len()>crate::opening::MAX_EXPANSION_CONTACTS {
                facts.incomplete=true;facts.reasons.insert(crate::opening::EconomicScanUnknown::BoundedCandidates);
            }
            if facts.incomplete {facts.unknown.extend(keys.iter().map(|k|usize::from(k.0)));}
        }
        // Reconcile own loss before contacts; otherwise an old ownership entry
        // could suppress the same observation's newly visible enemy occupier.
        for key in &keys {
            let position = ledger
                .position(*key)
                .ok_or_else(|| err("missing public node"))?;
            let owned = if node_bound {facts.owned.contains(&key.0)} else {s.units.iter().any(|u| {
                u.health > 0.
                    && u.position.distance(position) < 160.
                    && self
                        .siting
                        .catalog
                        .get_by_name(&u.definition)
                        .is_some_and(|(_, d)| d.strategic.extracts_metal > 0.)
            })};
            if owned {
                ledger.apply(s.tick, SiteEvidence::own(*key, s.tick));
                continue;
            }
            if !(node_bound && facts.incomplete) && matches!(
                ledger.knowledge(*key, s.tick),
                Some(SiteKnowledge::OwnedBySelf { .. })
            ) {
                ledger.apply(s.tick, SiteEvidence::own_lost(*key, s.tick));
            }
        }
        // Current/remembered contacts are explicit knowledge, never an absence
        // oracle. Their occupied state takes precedence over this sweep.
        if node_bound {ledger.ingest_contacts_with_bound_nodes(s.tick,&s.contacts,&bound_contacts);}
        else {ledger.ingest_contacts(s.tick, &s.contacts);}
        for key in &keys {
            if matches!(
                ledger.knowledge(*key, s.tick),
                Some(SiteKnowledge::OwnedBySelf { .. })
            ) {
                continue;
            }
            let position = ledger
                .position(*key)
                .ok_or_else(|| err("missing public node"))?;
            if node_bound && facts.unknown.contains(&usize::from(key.0)) {continue;}
            if let Some(cfg) = &self.economic
                && !s.tick.0.is_multiple_of(cfg.interval_ticks) {
                    continue;
                }
            let half = ledger.config().footprint_radius;
            if position.x - half < 0.
                || position.z - half < 0.
                || position.x + half > self.siting.map.width
                || position.z + half > self.siting.map.depth
            {
                // This prototype cannot certify its full observation plot at
                // the border; withhold that node without aborting other work.
                continue;
            }
            let observer = crate::opening::footprint_ground_los_witness(
                s,
                &self.siting.map,
                &self.siting.catalog,
                position,
                ledger.config().footprint_radius,
            )?;
            if let Some(witness) = &mut self.investment.site_witnesses {
                witness.ground_los(s,key.0,position,half,observer);
            }
            if let Some(observer) = observer {
                ledger.apply(
                    s.tick,
                    SiteEvidence::vacant(*key, s.tick, Some(observer), true, true),
                );
            }
        }
        for job in self.bridge.jobs().filter(|j| j.state() == S::Rejected) {
            if self
                .bridge
                .placement_rejection_tick(job.job()).is_none_or(|tick| tick > s.tick)
            {
                continue;
            }
            if self.expansion.rejections.contains(&job.job()) {
                continue;
            }
            let Some((position, _, _)) = self.sites.get(&job.job()) else {
                continue;
            };
            if !self
                .siting
                .catalog
                .get_by_name(job.definition())
                .is_some_and(|(_, d)| d.strategic.extracts_metal > 0.)
            {
                continue;
            }
            let key=if node_bound {
                self.siting.catalog.get_by_name(job.definition()).and_then(|(_,profile)|
                    crate::opening::extractor_siting::bind_planned(&self.siting.map,profile,*position,
                        self.sites.get(&job.job()).expect("existing site").1).ok()).map(|b|NodeKey(b.node))
            } else {ledger.key_near(*position,32.)};
            if let Some(key) = key {
                ledger.apply(s.tick, SiteEvidence::rejected(key, s.tick));
                self.expansion.rejections.insert(job.job());
            }
        }
        if node_bound {self.expansion.node_facts=facts;}
        for key in keys {
            let knowledge = ledger.knowledge(key,s.tick).unwrap_or(SiteKnowledge::Unknown);
            if let Some(witness) = &mut self.investment.site_witnesses {
                witness.ledger(key.0,s.tick,knowledge);
            }
            let label = match knowledge {
                SiteKnowledge::Unknown => "unknown",
                SiteKnowledge::ObservedVacant { .. } => "observed_vacant",
                SiteKnowledge::ObservedOccupied { .. } => "observed_occupied",
                SiteKnowledge::AttemptRejected { .. } => "attempt_rejected",
                SiteKnowledge::OwnedBySelf { .. } => "owned",
            };
            if self.expansion.labels.insert(key, label) != Some(label) {
                self.economic_decisions.push(EconomicDecisionRecord {
                    tick: s.tick,
                    job: None,
                    builder: None,
                    definition: "armmex".into(),
                    position: ledger.position(key).unwrap(),
                    decision: format!("expansion knowledge: {label}; node {}", key.0),
                });
            }
        }
        Ok(())
    }

    pub(super) fn expansion_offer_allowed(&self, s: &ActorSnapshot, position: Point2) -> bool {
        self.expansion_offer_allowed_with_census(s, position, None)
    }

    /// Copy the ledger lookup/contact outcome from this exact eligibility call.
    pub(super) fn expansion_offer_allowed_with_census(
        &self,
        s: &ActorSnapshot,
        position: Point2,
        mut census: Option<&mut crate::opening::EconomicOfferCensusRow>,
    ) -> bool {
        let Some(ledger) = &self.expansion.ledger else {
            if let Some(row) = census.as_mut() {
                row.count("armmex", "observation_gate_disabled");
            }
            return true;
        };
        let Some(key) = ledger.key_near(position, 32.) else {
            if let Some(row) = census.as_mut() {
                row.mark_quote_unknown_for_definition(
                    "armmex",
                    crate::opening::EconomicScanUnknown::Observation,
                );
                row.count("armmex", "observation_unknown_site");
            }
            return false;
        };
        let knowledge = ledger.knowledge(key, s.tick);
        if let Some(row) = census.as_mut() {
            if matches!(knowledge, Some(SiteKnowledge::Unknown) | None) {
                row.mark_quote_unknown_for_definition(
                    "armmex",
                    crate::opening::EconomicScanUnknown::Observation,
                );
            }
            let label = match knowledge {
                Some(SiteKnowledge::ObservedVacant { .. }) => "observation_vacant",
                Some(SiteKnowledge::ObservedOccupied { .. }) => "observation_occupied",
                Some(SiteKnowledge::AttemptRejected { .. }) => "observation_attempt_rejected",
                Some(SiteKnowledge::OwnedBySelf { .. }) => "observation_owned",
                Some(SiteKnowledge::Unknown) | None => "observation_unknown",
            };
            row.count("armmex", label);
        }
        if !matches!(knowledge, Some(SiteKnowledge::ObservedVacant { .. })) {
            return false;
        }
        let contact_near = s
            .contacts
            .iter()
            .any(|c| c.position.distance(position) < 120. + c.position_error);
        if let Some(row) = census.as_mut() {
            row.count(
                "armmex",
                if contact_near {
                    "observed_vacant_contact_rejected"
                } else {
                    "observed_vacant_contact_clear"
                },
            );
        }
        !contact_near
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn census_preserves_unknown_observation_instead_of_recording_occupied() {
        let host = host();
        let snapshot = ActorSnapshot::empty(0, Tick(2000), Point2::new(4096., 4096.));
        let node = &host.siting.map.metal_nodes[0];
        let position = Point2::new(node.x, node.z);
        let mut row = crate::opening::EconomicOfferCensusRow::new(snapshot.tick);
        let allowed = host.expansion_offer_allowed_with_census(&snapshot, position, Some(&mut row));
        assert_eq!(allowed, host.expansion_offer_allowed(&snapshot, position));
        assert!(!allowed);
        assert_eq!(row.stages["armmex/observation_unknown"], 1);
        assert!(!row.stages.contains_key("armmex/observation_occupied"));
        assert!(
            !row.stages
                .contains_key("armmex/observed_vacant_contact_rejected")
        );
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
        let siting = Arc::new(crate::opening::DefenseSiting::new(map, catalog));
        let mut host = OpeningHost::new(0, &cfg, Arc::new(BTreeMap::new()), siting).unwrap();
        host.expansion = ExpansionRuntime::new(true, &host.siting.map).unwrap();
        host
    }
    fn snapshot(host: &OpeningHost) -> ActorSnapshot {
        let n = &host.siting.map.metal_nodes[0];
        let mut s = ActorSnapshot::empty(
            0,
            Tick(90),
            Point2::new(host.siting.map.width, host.siting.map.depth),
        );
        let d = host.siting.catalog.get_by_name("armck").unwrap().1;
        s.units.push(OwnUnit {
            id: UnitId(1),
            definition: "armck".into(),
            position: Point2::new(n.x, n.z + 100.),
            health: d.health,
            max_health: d.health,
            active: true,
            role: UnitRole::Builder,
            range: 0.,
            speed: d.movement.max_speed,
        });
        s.own_sight_ranges.insert(UnitId(1), 450.);
        s
    }
    #[test]
    fn nearby_observed_node_offered_but_unknown_far_node_withheld() {
        let mut host = host();
        let s = snapshot(&host);
        let n = &host.siting.map.metal_nodes[0];
        let p = Point2::new(n.x, n.z);
        assert!(!host.expansion_offer_allowed(&s, p));
        host.observe_expansion_sites(&s).unwrap();
        assert!(host.expansion_offer_allowed(&s, p));
        let far = host
            .siting
            .map
            .metal_nodes
            .iter()
            .find(|n| Point2::new(n.x, n.z).distance(p) > 1000.)
            .unwrap();
        assert!(!host.expansion_offer_allowed(&s, Point2::new(far.x, far.z)));
    }
    #[test]
    fn stale_or_opponent_observation_cannot_authorize_a_site() {
        let mut host = host();
        let mut s = snapshot(&host);
        let n = &host.siting.map.metal_nodes[0];
        let p = Point2::new(n.x, n.z);
        host.observe_expansion_sites(&s).unwrap();
        s.tick = Tick(1000);
        assert!(!host.expansion_offer_allowed(&s, p));
        s.side = 1;
        assert!(host.observe_expansion_sites(&s).is_err());
    }
    #[test]
    fn disabled_expansion_ignores_foreign_snapshot_without_mutation() {
        let mut host = host();
        host.expansion = ExpansionRuntime::new(false, &host.siting.map).unwrap();
        let mut s = snapshot(&host);
        s.side = 1;
        host.observe_expansion_sites(&s).unwrap();
        assert!(host.expansion.labels.is_empty());
        assert!(host.expansion.rejections.is_empty());
        assert!(host.economic_decisions.is_empty());
    }

    #[test]
    fn generic_rejected_job_does_not_cool_down_observed_node() {
        let mut host = host();
        let s = snapshot(&host);
        let n = &host.siting.map.metal_nodes[0];
        let p = Point2::new(n.x, n.z);
        let job = JobId(1);
        host.bridge
            .register(ConstructionSubmission {
                job,
                builder: UnitId(1),
                definition: "armmex".into(),
                deadline: Tick(2000),
                proposal: ProposalId(1),
                sequence: 1,
                tick: Tick(0),
            })
            .unwrap();
        // Lifecycle rejection alone may mean missing receipt or invalid target.
        host.bridge.record(job, Tick(1), E::Rejected).unwrap();
        host.sites.insert(job, (p, BuildFacing::South, None));
        host.observe_expansion_sites(&s).unwrap();
        assert!(host.expansion_offer_allowed(&s, p));
        assert!(host.expansion.rejections.is_empty());
    }

    #[test]
    fn placement_rejection_cools_down_once_even_with_repeated_sight() {
        let mut host = host();
        let mut s = snapshot(&host);
        let n = &host.siting.map.metal_nodes[0];
        let p = Point2::new(n.x, n.z);
        let job = JobId(1);
        host.bridge
            .register(ConstructionSubmission {
                job,
                builder: UnitId(1),
                definition: "armmex".into(),
                deadline: Tick(2000),
                proposal: ProposalId(1),
                sequence: 1,
                tick: Tick(0),
            })
            .unwrap();
        let feedback = ach_core::CommandResult {
            proposal: ProposalId(1),
            accepted: false,
            reason: Some("construction_unavailable".into()),
        };
        host.bridge
            .capture_command_feedback(Tick(1), std::slice::from_ref(&feedback))
            .unwrap();
        host.bridge
            .capture_command_feedback(Tick(2), &[feedback])
            .unwrap();
        host.sites.insert(job, (p, BuildFacing::South, None));
        host.observe_expansion_sites(&s).unwrap();
        assert!(!host.expansion_offer_allowed(&s, p));
        s.tick = Tick(180);
        host.observe_expansion_sites(&s).unwrap();
        assert!(!host.expansion_offer_allowed(&s, p));
        assert_eq!(host.expansion.rejections.len(), 1);
        s.tick = Tick(1080);
        host.observe_expansion_sites(&s).unwrap();
        assert!(host.expansion_offer_allowed(&s, p));
    }
    #[test]
    fn own_extractor_loss_does_not_erase_a_current_enemy_occupation() {
        let mut host = host();
        let mut s = snapshot(&host);
        let n = &host.siting.map.metal_nodes[0];
        let p = Point2::new(n.x, n.z);
        let d = host.siting.catalog.get_by_name("armmex").unwrap().1;
        s.units.push(OwnUnit {
            id: UnitId(2),
            definition: "armmex".into(),
            position: p,
            health: d.health,
            max_health: d.health,
            active: true,
            role: UnitRole::Structure,
            range: 0.,
            speed: 0.,
        });
        host.observe_expansion_sites(&s).unwrap();
        s.tick = Tick(180);
        s.units.pop();
        s.contacts.push(Contact {
            id: UnitId(99),
            position: p,
            identity: Some("armmex".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        host.observe_expansion_sites(&s).unwrap();
        assert!(matches!(
            host.expansion
                .ledger
                .as_ref()
                .unwrap()
                .knowledge(NodeKey(0), s.tick),
            Some(SiteKnowledge::ObservedOccupied { .. })
        ));
    }
    #[test]
    fn border_node_with_unobservable_full_plot_does_not_abort_other_work() {
        let mut host = host();
        let s = snapshot(&host);
        let node = ach_core::terrain::PublicMetalNode {
            x: 20.,
            y: 10.,
            z: 20.,
            yield_value: 1.,
        };
        host.expansion.ledger =
            Some(ExpansionLedger::new(&[node], ExpansionConfig::default()).unwrap());
        host.observe_expansion_sites(&s).unwrap();
        assert!(!host.expansion_offer_allowed(&s, Point2::new(20., 20.)));
    }
}

// ACH-1104: paired-hidden-world host regression (pure; child module for private access).
#[cfg(test)]
#[path = "paired_hidden_worlds_tests.rs"]
mod paired_hidden_worlds_tests;
#[cfg(test)]
#[path = "paired_native_world_tests.rs"]
mod paired_native_world_tests;
