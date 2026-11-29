//! Two independent ordinary productions, prepared before either actual charge.
//! The original due report supplies identity/non-money facts; staged current
//! controller/ledger/cash checks supply spend authority. No alternate cap grant.
use super::*;
use ach_core::strategic_opening::MacroCategory;
use std::io::{self, Write};

const MAX_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;
const SNAPSHOT_CHUNK: usize = 64 * 1024;
/// Exact bytes, not a potentially colliding noncryptographic permission hash.
/// At most128 fixed-capacity chunks. Draft clones share the original via Arc.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SnapshotStamp {
    chunks: Vec<Vec<u8>>,
    len: usize,
}
impl Write for SnapshotStamp {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len();
        if self
            .len
            .checked_add(count)
            .is_none_or(|n| n > MAX_SNAPSHOT_BYTES)
        {
            return Err(io::Error::other("bounded factory snapshot stamp exceeded"));
        }
        while !bytes.is_empty() {
            if self.chunks.last().is_none_or(|c| c.len() == SNAPSHOT_CHUNK) {
                self.chunks.push(Vec::with_capacity(SNAPSHOT_CHUNK));
            }
            let c = self.chunks.last_mut().expect("allocated chunk");
            let n = bytes.len().min(SNAPSHOT_CHUNK - c.len());
            c.extend_from_slice(&bytes[..n]);
            bytes = &bytes[n..];
        }
        self.len += count;
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
pub(super) fn snapshot_stamp(s: &ActorSnapshot) -> Option<std::sync::Arc<SnapshotStamp>> {
    let mut out = SnapshotStamp {
        chunks: vec![],
        len: 0,
    };
    serde_json::to_writer(&mut out, s).ok()?;
    Some(std::sync::Arc::new(out))
}

impl OpeningHost {
    // Factored without changing the original executor's demand calculation.
    pub(in crate::opening::runner) fn factory_dispatch_cash(
        &self,
        s: &ActorSnapshot,
        bridge: &OpeningBridge,
    ) -> CashFlow {
        self.factory_dispatch_cash_known(s, bridge).0
    }
    pub(in crate::opening::runner) fn factory_dispatch_cash_known(
        &self,
        s: &ActorSnapshot,
        bridge: &OpeningBridge,
    ) -> (CashFlow, bool) {
        let mut known = true;
        let committed = bridge
            .jobs()
            .filter(|j| {
                !matches!(
                    j.state(),
                    S::Completed | S::Canceled | S::Lost | S::Rejected
                )
            })
            .filter_map(|j| {
                let Some(producer) = s.own(j.builder()) else {
                    known = false;
                    return None;
                };
                let Some(p) = s.profiles.get(j.definition()) else {
                    known = false;
                    return None;
                };
                let Some(producer_profile) = s.profiles.get(&producer.definition) else {
                    known = false;
                    return None;
                };
                let mut bp = producer_profile.build_power;
                if let Some(frame) = j.frame() {
                    bp += self
                        .utility
                        .iter()
                        .filter(|(_, (choice, _))| {
                            choice.destination.is_none()
                                && choice.work == BuilderWorkKind::Assist { target: frame }
                        })
                        .filter_map(|(id, _)| {
                            let v = s
                                .own(*id)
                                .and_then(|u| s.profiles.get(&u.definition))
                                .map(|p| p.build_power);
                            if v.is_none_or(|v| !v.is_finite() || v <= 0.) {
                                known = false;
                            }
                            v
                        })
                        .sum::<f64>();
                }
                if producer.role == UnitRole::Builder {
                    let Some(site) = self.sites.get(&j.job()).map(|p| p.0) else {
                        known = false;
                        return None;
                    };
                    let Some(capability) = self.capabilities.get(&producer.definition) else {
                        known = false;
                        return None;
                    };
                    let Some(target) = self.capabilities.get(j.definition()) else {
                        known = false;
                        return None;
                    };
                    let reach = capability.build_distance
                        + target.footprint[0].max(target.footprint[1]) as f32 * 8.0;
                    if producer.position.distance(site) > reach {
                        return None;
                    }
                }
                if bp <= 0.0 || p.build_time <= 0.0 {
                    known = false;
                    return None;
                }
                let fraction = (1.0 - j.progress()).max(0.0);
                if !j.progress().is_finite() || !(0.0..=1.0).contains(&j.progress()) {
                    known = false;
                }
                let demand = ach_core::opening_policy::bounded_demand(
                    p.cost.scale(fraction),
                    p.build_time * fraction / bp,
                    8.0,
                );
                if demand.is_err() {
                    known = false;
                }
                demand.ok()
            })
            .fold(ResourceAmount::default(), |a, b| a.plus(b));
        (
            CashFlow {
                stocks: s.resources,
                income_per_second: self.income,
                upkeep_per_second: self.upkeep,
                committed_per_second: committed,
            },
            known,
        )
    }

    fn factory_pair_singleton_fallback(
        &mut self,
        report: &supply::SupplyReport,
    ) -> Result<bool, AdapterError> {
        if let Some(p) = &mut self.whole_job.capability {
            p.finished_money = Some(report.clone());
        }
        Ok(false)
    }

    pub(in crate::opening::runner) fn try_dispatch_independent_factory_pair(
        &mut self,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<bool, AdapterError> {
        if !self.whole_job_enabled() || !self.whole_job.military_due || !self.whole_job_current(s) {
            return Ok(false);
        }
        let Some(original) = self.whole_job.capability.as_ref() else {
            return Ok(false);
        };
        if original.install.is_none()
            || original.report.decisions.len() > supply::MAX_REQUESTS
            || original
                .report
                .decisions
                .iter()
                .any(|d| d.offers.len() > supply::MAX_OFFERS)
            || original
                .report
                .decisions
                .iter()
                .filter(|d| !d.offers.is_empty())
                .take(2)
                .count()
                < 2
        {
            return Ok(false);
        }
        let Some(stamp) = original.source_stamp.as_ref() else {
            return Ok(false);
        };
        if snapshot_stamp(s).as_deref() != Some(stamp.as_ref()) {
            return Ok(false);
        }
        self.refresh_whole_job_previews()?;
        let Some(prepared) = self.whole_job.capability.as_ref().cloned() else {
            return Ok(false);
        };
        let Some(mut capability) = prepared.install else {
            return Ok(false);
        };
        let report = prepared.finished_money.clone().unwrap_or_else(|| {
            supply::finish_supply_money(
                &prepared.report,
                self.ledger_limit
                    .minus(self.ledger.used(AuthorizationId(1))),
                &prepared.cash,
                |o| self.whole_job_supply_allowance(o),
            )
        });
        capability.last_error = report.error;
        let choices = report
            .decisions
            .iter()
            .filter_map(|d| {
                d.recommended.as_ref().and_then(|key| {
                    d.offers
                        .iter()
                        .find(|o| o.key == *key)
                        .map(|o| (d.request, o.clone(), d.reasons.clone()))
                })
            })
            .collect::<Vec<_>>();
        let pair = (|| {
            let first = choices.first()?;
            self.whole_job_ordinary_supply_key(&first.1)?;
            if first.1.key.count != 1
                || capability.pending_value(
                    prepared
                        .requests
                        .iter()
                        .find(|r| r.demand.binding.request == first.0)?
                        .platoon,
                ) > 0.
            {
                return None;
            }
            let next = choices.iter().skip(1).find(|c| {
                c.0 != first.0
                    && c.1.key.producer != first.1.key.producer
                    && c.1.key.count == 1
                    && self.whole_job_ordinary_supply_key(&c.1).is_some()
            })?;
            Some([first.clone(), next.clone()])
        })();
        let Some(pair) = pair else {
            // Reuse this one original money finish in the unchanged singleton
            // path; no source enumeration or spatial query repeats.
            return self.factory_pair_singleton_fallback(&report);
        };
        if self.plans.len() + 2 > MAX_PLAN || capability.work.len() + 2 > MAX_JOBS {
            return self.factory_pair_singleton_fallback(&report);
        }
        let mut plans = self.plans.clone();
        let mut entries = vec![];
        for decision in &report.decisions {
            let Some((request, offer, reasons)) = pair.iter().find(|p| p.0 == decision.request)
            else {
                let Some(r) = prepared
                    .requests
                    .iter()
                    .find(|r| r.demand.binding.request == decision.request)
                else {
                    return self.factory_pair_singleton_fallback(&report);
                };
                capability.request_record(s.tick, r, "advice", decision.reasons.clone());
                continue;
            };
            let Some(r) = prepared
                .requests
                .iter()
                .find(|r| r.demand.binding.request == *request)
            else {
                return self.factory_pair_singleton_fallback(&report);
            };
            if offer.key.binding != r.demand.binding
                || r.demand.canceled
                || !prepared.demands.iter().any(|d| d == &r.demand)
                || capability
                    .requests
                    .get(&(r.platoon, r.demand.binding.mission))
                    .is_none_or(|current| current.demand != r.demand || current.raw != r.raw)
                || offer.key.catalog_revision != capability.catalog_revision
            {
                return self.factory_pair_singleton_fallback(&report);
            }
            if capability.pending_value(r.platoon) > 0. || s.tick >= offer.expires {
                return self.factory_pair_singleton_fallback(&report);
            }
            let Some(own) = s.own(offer.key.producer) else {
                return self.factory_pair_singleton_fallback(&report);
            };
            if self.utility.contains_key(&own.id) {
                return self.factory_pair_singleton_fallback(&report);
            }
            let index = plans.len();
            let job = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
            let step = OpeningBuildStep {
                kind: OpeningStepKind::Produce,
                definition: offer.key.definition.clone(),
                position: own.position,
                facing: BuildFacing::South,
                deadline_ticks: offer.expires.0.saturating_sub(s.tick.0),
                producer_definition: Some(own.definition.clone()),
                require_previous_productive: false,
                after: Some(vec![]),
                siting: None,
                not_before_tick: None,
            };
            capability.request_record(s.tick, r, "advice", reasons.clone());
            plans.push(step.clone());
            capability.work.insert(
                index,
                BoundWork {
                    row: CapabilityPendingWork {
                        index,
                        job,
                        binding: r.demand.binding.clone(),
                        platoon: r.platoon,
                        offer: offer.clone(),
                        state: CapabilityWorkState::Unsubmitted,
                        sequence: None,
                        product: None,
                    },
                    original: r.demand.clone(),
                },
            );
            capability.work_record(s.tick, index, "appended");
            entries.push((index, job, step, offer.clone()));
            if entries.len() == 2 {
                break;
            }
        }
        let Some(parent) = self.macro_planner.as_ref() else {
            return self.factory_pair_singleton_fallback(&report);
        };
        let mut controller = parent.controller.clone();
        let mut jobs = parent.jobs.clone();
        let mut ledger = self.ledger.clone();
        let mut reserved_stream = ResourceAmount::default();
        let mut admissions = vec![];
        let mut commands = vec![];
        self.ordinary_factory_pair_fault(1)?;
        for (n, (index, job, step, offer)) in entries.iter().enumerate() {
            let producer = offer.key.producer;
            if !self.capability_identity_view(
                s,
                *index,
                producer,
                Some(&capability),
                &plans,
                &self.bridge,
            ) {
                return self.factory_pair_singleton_fallback(&report);
            }
            let Some(profile) = s.profiles.get(&step.definition) else {
                return self.factory_pair_singleton_fallback(&report);
            };
            let Some(producer_profile) =
                s.own(producer).and_then(|u| s.profiles.get(&u.definition))
            else {
                return self.factory_pair_singleton_fallback(&report);
            };
            // This strict subset makes the existing source classifier's result
            // unambiguously Military; other products retain the old path.
            if profile.role != UnitRole::Combat
                || !(profile.damage > 0. || profile.combat.nominal_dps > 0.)
                || profile.cost != offer.cost
                || !profile.cost.valid()
                || !producer_profile.build_power.is_finite()
                || producer_profile.build_power <= 0.
                || !profile.build_time.is_finite()
                || profile.build_time <= 0.
            {
                return self.factory_pair_singleton_fallback(&report);
            }
            let (base, known) = self.factory_dispatch_cash_known(s, &self.bridge);
            if !known {
                return self.factory_pair_singleton_fallback(&report);
            }
            let cash = base.with_reserved(reserved_stream)?;
            let additional = bounded_demand(
                profile.cost,
                profile.build_time / producer_profile.build_power,
                8.,
            )?;
            if !cash.can_start(additional, 8.)? {
                return self.factory_pair_singleton_fallback(&report);
            }
            if !self
                .ledger_limit
                .covers(ledger.used(AuthorizationId(1)).plus(profile.cost))
            {
                return self.factory_pair_singleton_fallback(&report);
            }
            let checked =
                controller.check_admission(*job, MacroCategory::Military, profile.cost, s.tick);
            if !checked.allowed() {
                return self.factory_pair_singleton_fallback(&report);
            }
            let outcome = controller.admit(*job, MacroCategory::Military, profile.cost, s.tick);
            if !outcome.allowed() {
                return Err(err("prepared ordinary admission changed"));
            }
            if n == 1 {
                self.ordinary_factory_pair_fault(2)?;
            }
            ledger.reserve(
                ReservationRequest {
                    id: ReservationId(job.0),
                    authorization: AuthorizationId(1),
                    owner: ControllerId(3),
                    amount: profile.cost,
                },
                s.tick,
            )?;
            ledger.commit(ReservationId(job.0), s.tick)?;
            if ledger.reservation_charge(ReservationId(job.0)) != Some(profile.cost) {
                return Err(err("ordinary batch exact hold mismatch"));
            }
            if self
                .capability_before_emit_view(
                    s,
                    *index,
                    producer,
                    *job,
                    Some(&capability),
                    &plans,
                    &self.bridge,
                    &ledger,
                )
                .is_err()
            {
                return self.factory_pair_singleton_fallback(&report);
            }
            let token = self
                .team
                .roster()
                .token(producer)
                .ok_or_else(|| err("ordinary batch producer unowned"))?;
            let valid_until = offer
                .expires
                .min(self.limit)
                .min(Tick(s.tick.0 + step.deadline_ticks));
            commands.push((
                CoreCommand::QueueProduction {
                    factory: producer,
                    definition: step.definition.clone(),
                    job: *job,
                },
                token.epoch,
                valid_until,
            ));
            // Account once for this added stream before testing the next job.
            // No provisional/fictitious issue or Bridge entry is created.
            reserved_stream = reserved_stream.plus(additional);
            jobs.insert(
                *job,
                strategic_runner::StrategicJob {
                    index: *index,
                    definition: step.definition.clone(),
                    category: MacroCategory::Military,
                    cost: profile.cost,
                },
            );
            for phase in ["eligible", "dispatched"] {
                admissions.push(strategic_runner::StrategicAdmissionRecord {
                    tick: s.tick,
                    job: *job,
                    definition: step.definition.clone(),
                    category: MacroCategory::Military,
                    source_cost: profile.cost,
                    phase: phase.into(),
                    outcome,
                });
            }
        }
        self.ordinary_factory_pair_fault(3)?;
        if !self.whole_job_current(s) {
            return Err(err("ordinary batch context changed before commit"));
        }
        #[cfg(test)]
        let fail = self.whole_job_factory_pair_commit_fault();
        #[cfg(not(test))]
        let fail: Option<u8> = None;
        let batch = self.team.prepare_quartermaster_batch(commands)?;
        let mut pending = self.pending.clone();
        let mut native = emitter.clone();
        // Actual proposals/sequences are prepared before any live registration.
        let mut bridge = self.bridge.clone();
        let mut epochs = self.epochs.clone();
        let mut reservations = self.reservations.clone();
        let mut submitted = self.submitted.clone();
        for ((index, job, step, offer), proposal) in entries.iter().zip(batch.proposals()) {
            pending.emit(proposal, s, &mut native)?;
            if fail == Some(4) && *index == entries[1].0 {
                return Err(err("injected ordinary factory batch phase 4"));
            }
            let sequence = pending
                .sequence_for_proposal(proposal.id)
                .ok_or_else(|| err("ordinary batch sequence absent"))?;
            let until = offer
                .expires
                .min(self.limit)
                .min(Tick(s.tick.0 + step.deadline_ticks));
            bridge.register_production(ConstructionSubmission {
                job: *job,
                builder: offer.key.producer,
                definition: step.definition.clone(),
                deadline: until,
                proposal: proposal.id,
                sequence,
                tick: s.tick,
            })?;
            if fail == Some(5) && *index == entries[1].0 {
                return Err(err("injected ordinary factory batch phase 5"));
            }
            let w = capability.work.get_mut(index).expect("prepared work");
            w.row.state = CapabilityWorkState::EmittedUnresolved;
            w.row.sequence = Some(sequence);
            capability.work_record(s.tick, *index, "emitted");
            capability.work_record(s.tick, *index, "bridge_registered");
            epochs.insert(*job, offer.key.producer_epoch);
            reservations.insert(*job, ReservationId(job.0));
            submitted.insert(*index);
        }
        if fail == Some(6) {
            return Err(err("injected ordinary factory batch phase 6"));
        }
        let proposals = batch.commit();
        self.plans = plans;
        self.capability_supply = Some(capability);
        self.ledger = ledger;
        self.bridge = bridge;
        self.pending = pending;
        *emitter = native;
        self.epochs = epochs;
        self.reservations = reservations;
        self.submitted = submitted;
        let parent = self.macro_planner.as_mut().expect("prepared parent");
        parent.controller = controller;
        parent.jobs = jobs;
        for a in admissions {
            let dispatched = a.phase == "dispatched";
            parent.record_admission(a, dispatched);
        }
        for (index, job, _, _) in entries {
            self.record_multiwave_capability_dispatch(s.tick, index, job);
        }
        self.finish_ordinary_factory_pair();
        issued.extend(proposals);
        Ok(true)
    }
}

#[cfg(test)]
mod stamp_tests {
    use super::*;
    #[test]
    fn factory_batch_stamp_writer_has_hard_eight_mib_limit_and_exact_chunks() {
        let mut w = SnapshotStamp {
            chunks: vec![],
            len: 0,
        };
        let b = vec![7u8; MAX_SNAPSHOT_BYTES];
        assert_eq!(w.write(&b).unwrap(), MAX_SNAPSHOT_BYTES);
        assert_eq!(w.chunks.len(), 128);
        assert!(w.chunks.iter().all(|c| c.len() == SNAPSHOT_CHUNK));
        assert!(w.write(&[1]).is_err());
        assert_eq!(w.len, MAX_SNAPSHOT_BYTES);
    }
    #[test]
    fn factory_batch_stamp_byte_partition_is_exact_not_write_call_dependent() {
        let mut a = SnapshotStamp {
            chunks: vec![],
            len: 0,
        };
        let mut b = SnapshotStamp {
            chunks: vec![],
            len: 0,
        };
        let bytes = vec![1u8; SNAPSHOT_CHUNK + 17];
        a.write_all(&bytes).unwrap();
        for c in bytes.chunks(31) {
            b.write_all(c).unwrap();
        }
        assert_eq!(a, b);
        b.chunks[1][0] = 2;
        assert_ne!(a, b);
    }
}
