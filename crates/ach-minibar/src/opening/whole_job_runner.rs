//! Opt-in same-pass whole-job quote bridge. No quote is a command or grant.
use super::whole_job_diagnostics::{
    CandidateEvaluation, CurrentRefusal, EconomicEvaluation, EconomicResult, EvaluationStage,
};
use super::*;
use ach_core::capability_supply as supply;
use ach_core::{strategic_opening::MacroCategory, whole_job_allocation as allocation};

const COUNTERPART_ECONOMIC_QUERY_INTERVAL: u64 = 30;
#[derive(Default)]
struct CounterpartEconomicQueryBudget {
    last_attempt: Option<Tick>,
    attempts: u64,
    withheld: u64,
}
#[derive(Default)]
pub(super) struct WholeJobRuntime {
    pub(super) revision: u64,
    pub(super) observed_builders: usize,
    pub(super) input: Option<allocation::AllocationInput>,
    pub(super) capability: Option<capability_runner::PreparedCapabilityFrame>,
    pub(super) economic_prefix: Option<adaptive_runner::PreparedEconomicPrefix>,
    pub(super) economic_due: bool,
    pub(super) military_due: bool,
    receiver_keys: BTreeSet<allocation::QuoteKey>,
    counterpart_economic_budget: CounterpartEconomicQueryBudget,
    pub(super) economic: Vec<(
        super::super::EconomicConstructionOffer,
        allocation::QuoteKey,
    )>,
    supply: Vec<(supply::OfferKey, allocation::QuoteKey)>,
    selected: BTreeMap<usize, allocation::QuoteKey>,
    transfer_preparations: BTreeSet<usize>,
    previews: BTreeMap<allocation::QuoteKey, allocation::AllocationDecision>,
    submitted: usize,
    ledger_used: ResourceAmount,
    pub(super) omitted: u64,
    pub(super) positions_omitted: u64,
    pub(super) economic_unknown: Option<[Vec<crate::opening::EconomicScanUnknown>; 2]>,
    #[cfg(test)]
    pub(super) fail_phase: Option<u8>,
}
impl OpeningHost {
    /// This qualification-attempt clock grants no work/quote authority and
    /// stores no stale bank. Charge before collection, including source errors.
    pub(super) fn try_counterpart_economic_query(&mut self, now: Tick) -> bool {
        let budget = &mut self.whole_job.counterpart_economic_budget;
        if budget
            .last_attempt
            .is_some_and(|last| now < last || now.0 - last.0 < COUNTERPART_ECONOMIC_QUERY_INTERVAL)
        {
            budget.withheld = budget.withheld.saturating_add(1);
            return false;
        }
        budget.last_attempt = Some(now);
        budget.attempts = budget.attempts.saturating_add(1);
        true
    }
    #[cfg(test)]
    pub(super) fn counterpart_economic_budget_facts(&self) -> (Option<Tick>, u64, u64) {
        let b = &self.whole_job.counterpart_economic_budget;
        (b.last_attempt, b.attempts, b.withheld)
    }
    pub(super) fn whole_job_enabled(&self) -> bool {
        self.macro_planner
            .as_ref()
            .is_some_and(|r| r.config.whole_job_allocation)
    }
    #[cfg(test)]
    pub(super) fn begin_whole_job_frame(&mut self, s: &ActorSnapshot) -> Result<(), AdapterError> {
        self.begin_whole_job_frame_with_refill(s, false)
    }
    pub(super) fn begin_whole_job_frame_with_refill(
        &mut self,
        s: &ActorSnapshot,
        refill: bool,
    ) -> Result<(), AdapterError> {
        if !self.whole_job_enabled() {
            return Ok(());
        }
        // If a caller abandoned the previous pass, retire identity-only unused
        // preparations before invalidating their metadata. This grants nothing.
        self.finish_whole_job_frame(s);
        // Preserve the original economic observation/retirement prefix ONCE,
        // then bind the frame to its actual submitted/retired/ledger context.
        self.whole_job.economic_prefix = if self.economic.is_some() {
            self.prepare_economic_prefix(s)?
        } else {
            None
        };
        self.whole_job.economic_due = self
            .whole_job
            .economic_prefix
            .as_ref()
            .is_some_and(|p| p.work_due(s, refill));
        let category_remaining = if self.capability_supply.is_some() {
            self.capability_military_remaining(s.tick)
        } else {
            None
        };
        self.whole_job.military_due =
            category_remaining.is_some() && self.capability_original_poll_due(s);
        let quote_due = self.whole_job.economic_due || self.whole_job.military_due;
        self.whole_job.receiver_keys.clear();
        self.whole_job.revision = self
            .whole_job
            .revision
            .checked_add(1)
            .ok_or_else(|| err("whole-job frame overflow"))?;
        self.whole_job.observed_builders = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
            .count();
        self.whole_job.input = None;
        self.whole_job.economic.clear();
        self.whole_job.economic_unknown = None;
        self.whole_job.supply.clear();
        self.whole_job.selected.clear();
        self.whole_job.transfer_preparations.clear();
        self.whole_job.previews.clear();
        self.whole_job.capability = if quote_due {
            self.prepare_capability_frame(s, category_remaining, self.whole_job.military_due)?
        } else {
            None
        };
        self.whole_job.submitted = self.submitted.len();
        self.whole_job.ledger_used = self.ledger.used(AuthorizationId(1));
        let runtime = self.macro_planner.as_ref().expect("enabled");
        let grant = self
            .ledger
            .authorization(AuthorizationId(1))
            .ok_or_else(|| err("whole-job authorization missing"))?;
        // Bind actual public source profiles, not mutable filesystem bytes.
        let bytes = serde_json::to_vec(&s.profiles).map_err(err)?;
        let hex = minibar::learn::content_hash::sha256(&bytes);
        let mut hash = [0u8; 32];
        for (i, b) in hash.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(err)?;
        }
        let frame = match runtime.controller.whole_job_frame(
            s.tick,
            self.whole_job.revision,
            1,
            hash,
            grant,
        ) {
            Ok(frame) => frame,
            Err(error) => {
                let mut row = self.evaluation_context(s.tick, EvaluationStage::Frame, None);
                row.error = Some(error);
                self.record_whole_job_evaluation(row);
                return Ok(());
            }
        };
        let mut products = vec![];
        let mut demands = vec![];
        let mut quotes = vec![];
        let mut complete = false;
        if let Some(prepared) = &self.whole_job.capability {
            complete = prepared.complete
                && prepared.report.error.is_none()
                && prepared.report.decisions.iter().all(|d| {
                    !d.reasons.iter().any(|r| {
                        r.unknown()
                            || matches!(
                                r,
                                supply::SupplyReason::BoundsExceeded
                                    | supply::SupplyReason::InvalidInput
                            )
                    })
                });
            for demand in &prepared.demands {
                demands.push(allocation::Demand {
                    id: demand.binding.request.0,
                    revision: demand.binding.revision,
                    category: MacroCategory::Military,
                    priority: demand.priority,
                    expires: demand.binding.expires,
                    capabilities: demand.capabilities.clone(),
                });
            }
            for decision in &prepared.report.decisions {
                for offer in &decision.offers {
                    if offer.key.count != 1 {
                        continue;
                    }
                    if quotes.len() >= allocation::MAX_QUOTES_PER_CATEGORY {
                        complete = false;
                        self.whole_job.omitted += 1;
                        continue;
                    }
                    let Some(profile) = s.profiles.get(&offer.key.definition) else {
                        complete = false;
                        continue;
                    };
                    let Some(facts) = prepared
                        .products
                        .iter()
                        .find(|p| p.definition == offer.key.definition)
                    else {
                        complete = false;
                        continue;
                    };
                    if !products
                        .iter()
                        .any(|p: &allocation::SourceProduct| p.definition == offer.key.definition)
                    {
                        products.push(allocation::SourceProduct {
                            definition: offer.key.definition.clone(),
                            category: MacroCategory::Military,
                            unit_cost: profile.cost,
                            capabilities: facts.capabilities.clone(),
                        });
                    }
                    let key = allocation::QuoteKey {
                        candidate: 1 + quotes.len() as u64,
                        demand: offer.key.binding.request.0,
                        revision: offer.key.binding.revision,
                        producer: offer.key.producer,
                        owner: offer.key.producer_owner,
                        epoch: offer.key.producer_epoch,
                        definition: offer.key.definition.clone(),
                        count: offer.key.count,
                    };
                    quotes.push(allocation::WholeJobQuote {
                        key: key.clone(),
                        frame,
                        expires: offer.expires,
                        cost: offer.cost,
                        non_money_qualified: true,
                    });
                    if self.whole_job.military_due {
                        self.whole_job.receiver_keys.insert(key.clone());
                    }
                    self.whole_job.supply.push((offer.key.clone(), key));
                }
            }
        }
        let mut military = allocation::QuoteFeedback::known(frame, quotes);
        military.complete = complete;
        let pending = runtime
            .bootstrap_economy
            .as_ref()
            .map_or(ResourceAmount::default(), |p| p.unreserved_cost);
        let source_quote_counts = [0, military.quotes.len()];
        let source_complete = [false, military.complete];
        let demand_count = demands.len();
        let result = runtime.controller.whole_job_input(
            frame,
            pending,
            products,
            demands,
            [allocation::QuoteFeedback::unknown(), military],
        );
        let mut row = self.evaluation_context(s.tick, EvaluationStage::Input, result.as_ref().ok());
        row.source_quote_counts = Some(source_quote_counts);
        row.source_complete = Some(source_complete);
        row.demand_count = Some(demand_count);
        row.frame = Some(frame);
        row.pending_mandatory = Some(pending);
        row.error = result.as_ref().err().cloned();
        self.record_whole_job_evaluation(row);
        self.whole_job.input = result.ok();
        Ok(())
    }
    pub(super) fn whole_job_current(&self, s: &ActorSnapshot) -> bool {
        self.whole_job_current_result(s).is_ok()
    }
    fn whole_job_current_result(&self, s: &ActorSnapshot) -> Result<(), CurrentRefusal> {
        let input = self
            .whole_job
            .input
            .as_ref()
            .ok_or(CurrentRefusal::NoInput)?;
        if input.frame.tick != s.tick {
            return Err(CurrentRefusal::SnapshotChanged);
        }
        if self.whole_job.submitted != self.submitted.len()
            || self.whole_job.ledger_used != self.ledger.used(AuthorizationId(1))
        {
            return Err(CurrentRefusal::AccountingChanged);
        }
        let runtime = self
            .macro_planner
            .as_ref()
            .ok_or(CurrentRefusal::NoController)?;
        let current = runtime
            .controller
            .whole_job_input(
                input.frame,
                input.pending_mandatory,
                input.products.clone(),
                input.demands.clone(),
                input.feedback.clone(),
            )
            .map_err(CurrentRefusal::Core)?;
        if current != *input {
            return Err(CurrentRefusal::InputChanged);
        }
        Ok(())
    }
    /// Finish the already-computed site/quota/egress pool. A complete current
    /// scan may donate; a skipped/partial scan remains Unknown.
    pub(super) fn whole_job_economic_pool(
        &mut self,
        s: &ActorSnapshot,
        offers: &[super::super::EconomicConstructionOffer],
        complete: [bool; 2],
        categories: &BTreeMap<String, MacroCategory>,
    ) -> Result<(), AdapterError> {
        let Some(input) = &mut self.whole_job.input else {
            return Ok(());
        };
        let frame = input.frame;
        let mut feedback = [
            allocation::QuoteFeedback::known(frame, vec![]),
            input.feedback[1].clone(),
        ];
        feedback[0].complete = complete[0];
        // Factory supply and construction defense are alternatives in ONE
        // Military bank. BOTH actual source scans must be complete to donate.
        feedback[1].complete &= complete[1];
        for offer in offers {
            if !offer.site.dispatchable() {
                continue;
            }
            let Some(category) = categories.get(&offer.definition).copied() else {
                for f in &mut feedback {
                    f.complete = false;
                }
                continue;
            };
            let c = match category {
                MacroCategory::Economy => 0,
                MacroCategory::Military => 1,
            };
            if feedback[c].quotes.len() >= allocation::MAX_QUOTES_PER_CATEGORY {
                feedback[c].complete = false;
                self.whole_job.omitted += 1;
                continue;
            }
            let Some(token) = self.team.roster().token(offer.builder) else {
                feedback[c].complete = false;
                continue;
            };
            let Some(profile) = s.profiles.get(&offer.definition) else {
                feedback[c].complete = false;
                continue;
            };
            let id = (1u64 << 63) + 1 + self.whole_job.economic.len() as u64;
            let demand_id = (1u64 << 63)
                + match offer.definition.as_str() {
                    "armmex" => 1,
                    "armwin" | "armsolar" => 2,
                    _ => 3,
                };
            let demand = allocation::Demand {
                id: demand_id,
                revision: 1,
                category,
                priority: offer.urgency,
                expires: frame.expires,
                capabilities: vec![],
            };
            if input.demands.len() >= allocation::MAX_DEMANDS
                && !input.demands.iter().any(|d| d.id == demand_id)
            {
                feedback[c].complete = false;
                self.whole_job.omitted += 1;
                continue;
            }
            if !input
                .products
                .iter()
                .any(|p| p.definition == offer.definition)
            {
                input.products.push(allocation::SourceProduct {
                    definition: offer.definition.clone(),
                    category,
                    unit_cost: profile.cost,
                    capabilities: Some(vec![]),
                });
            }
            let key = allocation::QuoteKey {
                candidate: id,
                demand: demand_id,
                revision: 1,
                producer: offer.builder,
                owner: token.owner,
                epoch: token.epoch,
                definition: offer.definition.clone(),
                count: 1,
            };
            feedback[c].quotes.push(allocation::WholeJobQuote {
                key: key.clone(),
                frame,
                expires: frame.expires,
                cost: offer.source_cost,
                non_money_qualified: true,
            });
            if let Some(existing) = input.demands.iter_mut().find(|d| d.id == demand.id) {
                existing.priority = existing.priority.max(demand.priority);
            } else {
                input.demands.push(demand);
            }
            if self.whole_job.economic_due {
                self.whole_job.receiver_keys.insert(key.clone());
            }
            self.whole_job.economic.push((offer.clone(), key));
        }
        input.feedback = feedback;
        self.whole_job.previews.clear();
        self.refresh_whole_job_previews()?;
        Ok(())
    }
    pub(super) fn whole_job_economic_allowed(
        &mut self,
        s: &ActorSnapshot,
        offer: &super::super::EconomicConstructionOffer,
    ) -> bool {
        let mut candidate = None;
        let (allowed, reason) = (|| {
            if let Err(reason) = self.whole_job_current_result(s) {
                return (false, EconomicResult::Current(reason));
            }
            let Some((_, key)) = self.whole_job.economic.iter().find(|(cached, _)| {
                cached.builder == offer.builder
                    && cached.definition == offer.definition
                    && cached.position == offer.position
                    && cached.facing == offer.facing
                && cached.node_binding == offer.node_binding
            }) else {
                return (false, EconomicResult::MissingCachedQuote);
            };
            candidate = Some(key.candidate);
            let Some(category) = self.whole_job.input.as_ref().and_then(|i| {
                i.products
                    .iter()
                    .find(|p| p.definition == offer.definition)
                    .map(|p| p.category)
            }) else {
                return (false, EconomicResult::MissingCategory);
            };
            let Some(preview) = self.whole_job_preview(key) else {
                return (false, EconomicResult::MissingPreview);
            };
            if preview.transfer.is_some() {
                (true, EconomicResult::TransferPreview)
            } else if preview
                .before
                .get(category)
                .covers(preview.charges.get(category).plus(offer.source_cost))
            {
                (true, EconomicResult::OrdinaryFunded)
            } else {
                (false, EconomicResult::UnfundedPreview)
            }
        })();
        let mut row = self.evaluation_context(
            s.tick,
            EvaluationStage::EconomicAdmission,
            self.whole_job.input.as_ref(),
        );
        row.economic = Some(EconomicEvaluation {
            candidate,
            builder: offer.builder,
            definition: offer.definition.clone(),
            position: offer.position,
            cost: offer.source_cost,
            allowed,
            reason,
        });
        self.record_whole_job_evaluation(row);
        allowed
    }
    fn whole_job_preview(
        &self,
        key: &allocation::QuoteKey,
    ) -> Option<allocation::AllocationDecision> {
        self.whole_job.previews.get(key).cloned()
    }
    pub(super) fn refresh_whole_job_previews(&mut self) -> Result<(), AdapterError> {
        if !self.whole_job.previews.is_empty() {
            return Ok(());
        }
        self.whole_job.previews.clear();
        let Some(input) = &self.whole_job.input else {
            return Ok(());
        };
        let mut row = self.evaluation_context(input.frame.tick, EvaluationStage::Book, Some(input));
        match allocation::prepare_quote_book(input) {
            Ok(book) => {
                row.feedback = Some(book.feedback_reports().clone());
                row.rejected = book.rejected_quotes().to_vec();
                let decisions = match book.previews() {
                    Ok(decisions) => decisions,
                    Err(error) => {
                        row.error = Some(error.clone());
                        self.record_whole_job_evaluation(row);
                        return Err(err(error));
                    }
                };
                row.candidates = decisions
                    .iter()
                    .filter_map(|d| {
                        d.candidate.as_ref().map(|key| CandidateEvaluation {
                            candidate: key.candidate,
                            demand: key.demand,
                            definition: key.definition.clone(),
                            cost: input
                                .feedback
                                .iter()
                                .flat_map(|f| &f.quotes)
                                .find(|q| q.key == *key)
                                .map(|q| q.cost),
                            outcome: d.outcome,
                            refusals: d.refusals.iter().map(|r| r.reason).collect(),
                        })
                    })
                    .collect();
                for decision in decisions {
                    if let Some(key) = &decision.candidate {
                        self.whole_job.previews.insert(key.clone(), decision);
                    }
                }
            }
            Err(error) => row.error = Some(error),
        }
        self.record_whole_job_evaluation(row);
        Ok(())
    }
    pub(super) fn bind_whole_job_economic(
        &mut self,
        index: usize,
        offer: &super::super::EconomicConstructionOffer,
    ) {
        if let Some((_, key)) = self.whole_job.economic.iter().find(|(cached, _)| {
            cached.builder == offer.builder
                && cached.definition == offer.definition
                && cached.position == offer.position
                && cached.facing == offer.facing
                && cached.node_binding == offer.node_binding
        }) {
            if !self.whole_job.receiver_keys.contains(key) {
                return;
            }
            if self
                .whole_job
                .previews
                .get(key)
                .is_some_and(|p| p.transfer.is_some())
            {
                self.whole_job.transfer_preparations.insert(index);
            }
            self.whole_job.selected.insert(index, key.clone());
        }
    }
    pub(super) fn whole_job_ordinary_supply_key(&self, offer:&supply::SupplyOffer)->Option<allocation::QuoteKey>{
        let (_,key)=self.whole_job.supply.iter().find(|(k,_)|*k==offer.key)?;
        let input=self.whole_job.input.as_ref()?;
        if !self.whole_job.receiver_keys.contains(key){return None;}
        let p=self.whole_job_preview(key)?;
        (p.transfer.is_none() && p.outcome==allocation::Outcome::Unchanged
            && p.before==p.after && p.before==input.caps && p.charges==input.charges
            && p.before.military.covers(p.charges.military.plus(offer.cost)))
            .then(||key.clone())
    }
    pub(super) fn finish_ordinary_factory_pair(&mut self){
        self.whole_job.input=None;
        self.whole_job.previews.clear();
        self.whole_job.capability=None;
    }
    pub(super) fn ordinary_factory_pair_fault(&self, phase:u8)->Result<(),AdapterError>{
        #[cfg(test)] if self.whole_job.fail_phase==Some(100+phase){return Err(err(format!("injected ordinary factory batch phase {phase}")));}
        let _=phase;Ok(())
    }
    #[cfg(test)]
    pub(super) fn whole_job_factory_pair_commit_fault(&self)->Option<u8>{self.whole_job.fail_phase.and_then(|p|p.checked_sub(100))}
    pub(super) fn whole_job_supply_allowance(
        &self,
        offer: &supply::SupplyOffer,
    ) -> Option<ResourceAmount> {
        let (_, key) = self
            .whole_job
            .supply
            .iter()
            .find(|(k, _)| *k == offer.key)?;
        if !self.whole_job.receiver_keys.contains(key) {
            return None;
        }
        let p = self.whole_job_preview(key)?;
        let head = p.after.military.minus(p.charges.military);
        head.covers(offer.cost).then_some(head)
    }
    pub(super) fn bind_whole_job_supply(&mut self, index: usize, offer: &supply::SupplyOffer) {
        if let Some((_, key)) = self.whole_job.supply.iter().find(|(k, _)| *k == offer.key) {
            if !self.whole_job.receiver_keys.contains(key) {
                return;
            }
            if self
                .whole_job
                .previews
                .get(key)
                .is_some_and(|p| p.transfer.is_some())
            {
                self.whole_job.transfer_preparations.insert(index);
            }
            self.whole_job.selected.insert(index, key.clone());
        }
    }
    #[cfg(test)]
    pub(super) fn whole_job_test_cached_preview(
        &self,
        key: &allocation::QuoteKey,
    ) -> Option<allocation::AllocationDecision> {
        self.whole_job_preview(key)
    }
    #[cfg(test)]
    pub(super) fn whole_job_test_force_selected_only(
        &mut self,
        index: usize,
        key: allocation::QuoteKey,
    ) {
        self.whole_job.selected.insert(index, key);
    }
    pub(super) fn whole_job_has_selected(&self, index: usize) -> bool {
        self.whole_job.selected.contains_key(&index)
    }
    pub(super) fn whole_job_selected_transfer(&self, s: &ActorSnapshot, index: usize) -> bool {
        self.whole_job_current(s)
            && self
                .whole_job
                .selected
                .get(&index)
                .filter(|key| self.whole_job.receiver_keys.contains(*key))
                .and_then(|key| self.whole_job_preview(key))
                .is_some_and(|p| p.transfer.is_some())
    }
    pub(super) fn whole_job_cached_selected(
        &self,
        s: &ActorSnapshot,
        index: usize,
        builder: UnitId,
        step: &OpeningBuildStep,
    ) -> bool {
        if !self.whole_job_current(s) {
            return false;
        }
        self.whole_job.selected.get(&index).is_some_and(|key| {
            self.whole_job.receiver_keys.contains(key)
                && key.producer == builder
                && key.definition == step.definition
                && self.team.roster().token(builder)
                    == Some(OwnershipToken {
                        owner: key.owner,
                        epoch: key.epoch,
                    })
                && (step.kind != OpeningStepKind::Build
                    || self.whole_job.economic.iter().any(|(offer, k)| {
                        k == key
                            && offer.position == step.position
                            && offer.facing == step.facing
                            && (offer.node_binding.is_none() || self.economic_steps.get(&index)
                                .is_some_and(|selected|selected.node_binding==offer.node_binding))
                            && offer.site.dispatchable()
                    }))
        })
    }
}

impl OpeningHost {
    fn whole_job_fault(&self, phase: u8) -> Result<(), AdapterError> {
        #[cfg(test)]
        if self.whole_job.fail_phase == Some(phase) {
            return Err(err(format!("injected whole-job phase {phase}")));
        }
        let _ = phase;
        Ok(())
    }
    /// Stage only ONE selected transfer. Every fallible existing operation runs
    /// on owned temporary state. Original emitter actions/sequence are retained.
    #[expect(clippy::too_many_arguments, reason = "Dispatch binds the paid job, selected producer, timing, and issued command sink.")]
    pub(super) fn dispatch_whole_job(
        &mut self,
        s: &ActorSnapshot,
        index: usize,
        builder: UnitId,
        step: &OpeningBuildStep,
        siting_reason: Option<String>,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<(), AdapterError> {
        self.whole_job_fault(1)?;
        if !self.whole_job_cached_selected(s, index, builder, step) {
            return Err(err("stale whole-job selected source"));
        }
        let input = self
            .whole_job
            .input
            .as_ref()
            .ok_or_else(|| err("missing whole-job input"))?;
        let key = self
            .whole_job
            .selected
            .get(&index)
            .ok_or_else(|| err("missing whole-job selected key"))?;
        let job = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
        let reservation = ReservationId(job.0);
        let runtime = self
            .macro_planner
            .as_ref()
            .ok_or_else(|| err("whole-job parent missing"))?;
        let mut controller = runtime.controller.clone();
        let receipt = controller.admit_whole_job(input, key, job)?;
        let transfer = receipt
            .transfer
            .as_ref()
            .ok_or_else(|| err("selected whole-job has no transfer"))?;
        let cost = transfer.quote.cost;
        let category = transfer.receiver;
        self.whole_job_fault(2)?;
        let mut ledger = self.ledger.clone();
        ledger.reserve(
            ReservationRequest {
                id: reservation,
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            s.tick,
        )?;
        ledger.commit(reservation, s.tick)?;
        if ledger.reservation_charge(reservation) != Some(cost) {
            return Err(err("prepared whole-job hold mismatch"));
        }
        self.whole_job_fault(3)?;
        let epoch = self
            .team
            .roster()
            .token(builder)
            .ok_or_else(|| err("whole-job builder unowned"))?
            .epoch;
        let mut commands = vec![];
        let preempt = self.utility.contains_key(&builder);
        if preempt {
            commands.push((
                CoreCommand::CancelOrders { unit: builder },
                epoch,
                self.limit,
            ));
        }
        let command = if step.kind == OpeningStepKind::Build {
            CoreCommand::Build {
                builder,
                definition: step.definition.clone(),
                position: step.position,
                facing: step.facing,
                job,
            }
        } else {
            CoreCommand::QueueProduction {
                factory: builder,
                definition: step.definition.clone(),
                job,
            }
        };
        let valid_until = self
            .capability_job_deadline(index)
            .map_or(self.limit, |d| d.min(self.limit));
        commands.push((command, epoch, valid_until));
        // Test fault phases are copied before the exclusive Team borrow.
        #[cfg(test)]
        let fail = self.whole_job.fail_phase;
        #[cfg(not(test))]
        let fail: Option<u8> = None;
        let proposal_batch = self.team.prepare_quartermaster_batch(commands)?;
        let mut pending = self.pending.clone();
        let mut native = emitter.clone();
        for proposal in proposal_batch.proposals() {
            pending.emit(proposal, s, &mut native)?;
        }
        if fail == Some(4) {
            return Err(err("injected whole-job phase 4"));
        }
        let proposal = proposal_batch
            .proposals()
            .last()
            .expect("nonempty prepared batch")
            .clone();
        let sequence = pending
            .sequence_for_proposal(proposal.id)
            .ok_or_else(|| err("prepared command sequence absent"))?;
        let mut bridge = self.bridge.clone();
        let submission = ConstructionSubmission {
            job,
            builder,
            definition: step.definition.clone(),
            deadline: valid_until.min(Tick(s.tick.0 + step.deadline_ticks)),
            proposal: proposal.id,
            sequence,
            tick: s.tick,
        };
        if step.kind == OpeningStepKind::Build {
            bridge.register(submission)?;
        } else {
            bridge.register_production(submission)?;
        }
        if fail == Some(5) {
            return Err(err("injected whole-job phase 5"));
        }
        let mut epochs = self.epochs.clone();
        epochs.insert(job, epoch);
        let mut reservations = self.reservations.clone();
        reservations.insert(job, reservation);
        let mut submitted = self.submitted.clone();
        submitted.insert(index);
        let mut sites = self.sites.clone();
        if step.kind == OpeningStepKind::Build {
            sites.insert(job, (step.position, step.facing, siting_reason));
        }
        let mut jobs = runtime.jobs.clone();
        jobs.insert(
            job,
            strategic_runner::StrategicJob {
                index,
                definition: step.definition.clone(),
                category,
                cost,
            },
        );
        if fail == Some(6) {
            return Err(err("injected whole-job phase 6"));
        }
        // Infallible final installation. The Team borrow prevents any proposal
        // or ownership change between preauthorization and this commit.
        let proposals = proposal_batch.commit();
        self.ledger = ledger;
        self.bridge = bridge;
        self.pending = pending;
        *emitter = native;
        self.epochs = epochs;
        self.reservations = reservations;
        self.submitted = submitted;
        self.sites = sites;
        let runtime = self.macro_planner.as_mut().expect("prepared above");
        runtime.controller = controller;
        runtime.jobs = jobs;
        if runtime.whole_job_allocations.len() < runtime.config.max_records {
            runtime
                .whole_job_allocations
                .push(strategic_runner::WholeJobAdmissionRecord {
                    job,
                    decision: receipt,
                });
        } else {
            runtime.whole_job_allocations_omitted =
                runtime.whole_job_allocations_omitted.saturating_add(1);
        }
        runtime.record_admission(
            strategic_runner::StrategicAdmissionRecord {
                tick: s.tick,
                job,
                definition: step.definition.clone(),
                category,
                source_cost: cost,
                phase: "dispatched".into(),
                outcome: ach_core::strategic_opening::AdmissionOutcome::Admitted {
                    epoch: input.frame.intent_epoch,
                },
            },
            true,
        );
        if preempt {
            self.utility.remove(&builder);
            self.assignments.push(BuilderAssignment {
                tick: s.tick,
                builder,
                work: None,
                destination: None,
                reason: "primary construction preempts utility work".into(),
                idle: None,
            });
        }
        if self.economic.as_ref().is_some_and(|c| c.temporary_priority)
            && step.kind == OpeningStepKind::Build
        {
            let urgency = self.economic_steps.get(&index).map_or_else(
                || {
                    if matches!(step.definition.as_str(), "armmex" | "armllt") {
                        2
                    } else {
                        0
                    }
                },
                |o| o.urgency,
            );
            if urgency > 0 {
                self.urgent_jobs.insert(job, urgency);
            }
        }
        issued.extend(proposals);
        self.record_capability_emitted(s, index, &proposal);
        self.record_capability_dispatch(s, index, job);
        self.whole_job.input = None;
        self.whole_job.previews.clear();
        Ok(())
    }
}

impl OpeningHost {
    pub(super) fn finish_whole_job_frame(&mut self, s: &ActorSnapshot) {
        if !self.whole_job_enabled() {
            return;
        }
        let retired = self
            .whole_job
            .transfer_preparations
            .iter()
            .filter(|index| {
                !self.submitted.contains(index) && self.economic_steps.contains_key(index)
            })
            .copied()
            .collect::<Vec<_>>();
        for index in retired {
            self.submitted.insert(index);
            self.retired_offers.insert(index);
            let offer = &self.economic_steps[&index];
            self.economic_decisions.push(EconomicDecisionRecord {
                tick: s.tick,
                job: Some(JobId(1 + index as u64 + u64::from(self.side) * 1_000_000)),
                builder: Some(offer.builder),
                definition: offer.definition.clone(),
                position: offer.position,
                decision: "whole-job selected preparation expired unused; no command or charge"
                    .into(),
            });
        }
        self.whole_job.input = None;
        self.whole_job.previews.clear();
        self.whole_job.capability = None;
        self.whole_job.transfer_preparations.clear();
        if let Some(runtime) = self.macro_planner.as_mut() {
            runtime.whole_job_quotes_omitted = self.whole_job.omitted;
            runtime.whole_job_positions_omitted = self.whole_job.positions_omitted;
        }
    }
}
