use crate::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cadences {
    pub strategy: u64,
    pub operations: u64,
    pub quartermaster: u64,
    pub platoon: u64,
    pub squad: u64,
    pub execution: u64,
}
impl Default for Cadences {
    fn default() -> Self {
        Self {
            strategy: 150,
            operations: 30,
            quartermaster: 15,
            platoon: 6,
            squad: 15,
            execution: 3,
        }
    }
}
/// Which formation decision rule a squad applies. `Heuristic` is the
/// mission-aware default; the five fixed controls pin one named mode wherever
/// that mode is applicable, so they can be compared under identical
/// execution. `Tactical` is a second, separate rule built only from legal
/// current facts (see `SquadController::tactical_mode`); it is a candidate
/// baseline, not a claimed improvement. No policy here is learned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectorPolicy {
    #[default]
    Heuristic,
    Tactical,
    Charge,
    Hold,
    Orbit,
    Encircle,
    Kite,
}
impl SelectorPolicy {
    /// Used to omit the default from serialized configs, so a legacy config
    /// round-trips unchanged and existing fingerprints stay valid.
    pub fn is_heuristic(&self) -> bool {
        *self == Self::Heuristic
    }
    /// The formation a fixed control pins, or `None` for the two rules
    /// (`Heuristic` and `Tactical`) that choose a mode from the situation.
    pub fn fixed_mode(self) -> Option<FormationMode> {
        match self {
            Self::Heuristic | Self::Tactical => None,
            Self::Charge => Some(FormationMode::Charge),
            Self::Hold => Some(FormationMode::Hold),
            Self::Orbit => Some(FormationMode::Orbit),
            Self::Encircle => Some(FormationMode::Encircle),
            Self::Kite => Some(FormationMode::Kite),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BotConfig {
    pub doctrine: Doctrine,
    pub mission: MissionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<UnitId>,
    pub region: Region,
    pub rally: Point2,
    pub deadline: Tick,
    pub delivery_deadline: Option<Tick>,
    pub expires: Tick,
    pub budget: ResourceAmount,
    pub request_reinforcement: bool,
    pub product: String,
    pub cadences: Cadences,
    #[serde(skip_serializing_if = "SelectorPolicy::is_heuristic")]
    pub selector: SelectorPolicy,
}
impl Default for BotConfig {
    fn default() -> Self {
        Self {
            doctrine: Doctrine::Preserve,
            mission: MissionKind::Hold,
            target: None,
            region: Region {
                center: Point2::new(250.0, 200.0),
                radius: 230.0,
            },
            rally: Point2::new(100.0, 200.0),
            deadline: Tick(240),
            delivery_deadline: None,
            expires: Tick(300),
            budget: ResourceAmount::new(200.0, 200.0),
            request_reinforcement: false,
            product: "fixture-ranger".into(),
            cadences: Cadences::default(),
            selector: SelectorPolicy::Heuristic,
        }
    }
}
use crate::brains::{
    operations::OperationsController,
    platoon::PlatoonController,
    quartermaster::{QuartermasterController, SupplyInput},
    squad::SquadController,
    strategy::StrategyController,
    unit::{ExecutionContext, UnitExecutor},
};
use std::collections::{BTreeMap, BTreeSet};
pub struct HierarchyBot {
    pub config: BotConfig,
    pub roster: Roster,
    pub quartermaster: QuartermasterController,
    book: MissionBook,
    ledger: BudgetLedger,
    scheduler: Scheduler,
    strategy: StrategyController,
    operations: OperationsController,
    platoon: PlatoonController,
    squads: BTreeMap<SquadId, SquadController>,
    members: BTreeMap<SquadId, Vec<UnitId>>,
    last_report: Option<MissionReport>,
    request: Option<CapabilityRequest>,
    next_proposal: u64,
    started: bool,
    last_tick: Option<Tick>,
}
impl HierarchyBot {
    pub fn new(config: BotConfig) -> Result<Self, CoreError> {
        let c = &config.cadences;
        if [
            c.strategy,
            c.operations,
            c.quartermaster,
            c.platoon,
            c.squad,
            c.execution,
        ]
        .contains(&0)
            || config.deadline.0 == 0
            || config
                .delivery_deadline
                .is_some_and(|t| t.0 == 0 || t > config.deadline)
            || config.expires < config.deadline
            || !config.region.valid()
            || !config.rally.finite()
            || !config.region.contains(config.rally)
            || !config.budget.valid()
            || (config.mission == MissionKind::Delay && config.doctrine != Doctrine::Sacrifice)
            || (config.mission == MissionKind::Defend && config.target.is_none())
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            config,
            roster: Roster::default(),
            quartermaster: QuartermasterController::default(),
            book: MissionBook::default(),
            ledger: BudgetLedger::default(),
            scheduler: Scheduler::default(),
            strategy: StrategyController,
            operations: OperationsController,
            platoon: PlatoonController::default(),
            squads: BTreeMap::new(),
            members: BTreeMap::new(),
            last_report: None,
            request: None,
            next_proposal: 0,
            started: false,
            last_tick: None,
        })
    }
    pub fn mission(&self) -> Option<&MissionOrder> {
        self.book.active()
    }
    pub fn status(&self) -> MissionStatus {
        self.book.state()
    }
    pub fn status_reason(&self) -> Option<TerminalReason> {
        self.book.reason()
    }
    fn evaluate_report(
        &mut self,
        s: &ActorSnapshot,
        reports: &mut Vec<MissionReport>,
        events: &mut Vec<DecisionEvent>,
    ) {
        if self.book.state().terminal() {
            return;
        }
        if let Some(order) = self.book.active().cloned() {
            let units: Vec<_> = self.members.values().flatten().copied().collect();
            let mut r = self.platoon.report(&order, s, &units);
            if r.kind == ReportKind::Recommendation && !self.book.note_objection(&r) {
                r.kind = ReportKind::Status;
            }
            if self.book.report(r.clone()).is_ok() {
                self.last_report = Some(r.clone());
                reports.push(r);
                events.push(event(
                    Tier::Platoon,
                    "mission_report",
                    Some(order.key()),
                    format!("{:?}", self.book.state()),
                ));
            }
        }
    }
    /// Consume the final legal observation and feedback without proposing or
    /// applying engine commands after the episode horizon.
    pub fn observe_final(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<DecisionRecord, CoreError> {
        s.validate()?;
        if self.last_tick.is_some_and(|t| s.tick <= t) {
            return Err(CoreError::InvalidInput);
        }
        self.last_tick = Some(s.tick);
        let closure_start = self.book.closures().len();
        for result in &feedback.commands {
            let _ = self.scheduler.acknowledge(result.clone());
        }
        self.reconcile_members(s);
        for u in &s.units {
            if self.roster.token(u.id).is_none() {
                self.roster.insert(u.id, ControllerId(3), u.role)?;
            }
        }
        let mut reports = vec![];
        let mut events = vec![];
        self.evaluate_report(s, &mut reports, &mut events);
        if self.book.state().terminal() {
            self.request = None;
        }
        self.withdraw_transferred_supply(&mut events);
        let supply = self.quartermaster.update(
            &SupplyInput {
                snapshot: s,
                request: self.request.as_ref(),
                feedback,
                due: false,
            },
            &mut self.ledger,
        );
        if !supply.events.is_empty() || supply.blocker.is_some() {
            events.push(event(
                Tier::Quartermaster,
                "final_supply_observation",
                None,
                format!("{:?} {:?}", supply.events, supply.blocker),
            ));
        }
        if !self.book.state().terminal() {
            for unit in supply.delivered {
                if let Some(old) = self
                    .roster
                    .token(unit)
                    .filter(|t| t.owner == ControllerId(3))
                {
                    let squad = *self.members.keys().next().unwrap_or(&SquadId(1));
                    self.roster
                        .transfer(unit, old, ControllerId(10 + squad.0), s.tick)?;
                    self.members.entry(squad).or_default().push(unit);
                    events.push(DecisionEvent {
                        tier: Tier::Quartermaster,
                        event: "handoff".into(),
                        mission: self.book.active().map(MissionOrder::key),
                        unit: Some(unit),
                        detail: "rally arrival observed at episode horizon".into(),
                    });
                }
            }
        }
        Ok(DecisionRecord {
            schema_version: 1,
            tick: s.tick,
            side: s.side,
            mission: self.book.active().cloned(),
            reports,
            squads: vec![],
            events,
            proposed: 0,
            suppressed: 0,
            issued: vec![],
            deferred: supply.commands,
            feedback: feedback.clone(),
            order_acks: vec![],
            closures: self.book.closures()[closure_start..].to_vec(),
            ownership: self.roster.records(),
        })
    }
    fn reconcile_members(&mut self, s: &ActorSnapshot) {
        let alive: BTreeSet<_> = s.units.iter().map(|u| u.id).collect();
        for (&squad, units) in &mut self.members {
            units.retain(|id| {
                if !alive.contains(id) {
                    self.roster.remove(*id);
                    false
                } else {
                    self.roster
                        .token(*id)
                        .is_some_and(|t| t.owner == ControllerId(10 + squad.0))
                }
            });
        }
        let dead: Vec<_> = self
            .roster
            .records()
            .into_iter()
            .filter(|r| !alive.contains(&r.unit))
            .map(|r| r.unit)
            .collect();
        for id in dead {
            self.roster.remove(id);
        }
    }
    fn withdraw_transferred_supply(&mut self, events: &mut Vec<DecisionEvent>) {
        if self.quartermaster.job.as_ref().is_some_and(|j| {
            j.stage == crate::brains::quartermaster::JobStage::Transit
                && j.unit
                    .and_then(|u| self.roster.token(u))
                    .is_some_and(|t| t.owner != ControllerId(3))
        }) {
            self.request = None;
            events.push(event(
                Tier::Quartermaster,
                "supply_authority_lost",
                None,
                "transit ownership transferred; request withdrawn".into(),
            ));
        }
    }
    pub fn formation_profile(&self) -> (u128, u128, u64, u64) {
        self.squads.values().fold((0, 0, 0, 0), |a, s| {
            (
                a.0 + s.selection_ns,
                a.1 + s.execution_ns,
                a.2 + s.selections,
                a.3 + s.executions,
            )
        })
    }
    pub fn step(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<BotStep, CoreError> {
        s.validate()?;
        if self.last_tick.is_some_and(|t| s.tick <= t) {
            return Err(CoreError::InvalidInput);
        }
        self.last_tick = Some(s.tick);
        let closure_start = self.book.closures().len();
        let mut order_acks = vec![];
        let mut events = vec![];
        let mut reports = vec![];
        let mut squad_reports = vec![];
        let mut proposed = 0;
        for result in &feedback.commands {
            let _ = self.scheduler.acknowledge(result.clone());
        }
        self.reconcile_members(s);
        self.book.set_legal_targets(s);
        let initial = !self.started;
        for u in &s.units {
            if self.roster.token(u.id).is_none() {
                let owner = if initial && u.role == UnitRole::Combat {
                    let squad =
                        SquadId(self.members.values().map(Vec::len).sum::<usize>() as u64 / 2 + 1);
                    self.members.entry(squad).or_default().push(u.id);
                    self.squads.entry(squad).or_default();
                    ControllerId(10 + squad.0)
                } else {
                    ControllerId(3)
                };
                self.roster.insert(u.id, owner, u.role)?;
            }
        }
        self.started = true;
        if initial || s.tick.0.is_multiple_of(self.config.cadences.strategy) {
            let d = self.strategy.update(&self.config, s);
            if initial {
                self.ledger.grant(d.authorization)?;
            }
            events.push(event(
                Tier::Strategy,
                "directive",
                None,
                format!("{:?}; standing envelope", d.doctrine),
            ));
        }
        // Evaluate deadlines before expiry, including ticks off the ordinary
        // platoon cadence. A missed goal is a failed mission with a reason.
        if self.book.active().is_some_and(|o| {
            s.tick >= o.deadline || matches!(o.success, SuccessCondition::ProtectUntil { .. })
        }) {
            self.evaluate_report(s, &mut reports, &mut events);
        }
        if self.book.expire(s.tick) {
            events.push(event(
                Tier::Operations,
                "expired",
                self.book.active().map(MissionOrder::key),
                "standing safety fallback".into(),
            ));
        }
        if !self.book.state().terminal()
            && (initial || s.tick.0.is_multiple_of(self.config.cadences.operations))
        {
            if let Some(o) = self.operations.order(
                &self.config,
                s,
                self.book.active(),
                self.last_report.as_ref(),
            ) {
                let ack = self.book.apply(o.clone(), s.tick);
                if ack.result == AckResult::Accepted {
                    self.last_report = None;
                    events.push(event(
                        Tier::Operations,
                        "mission_accepted",
                        Some(o.key()),
                        format!("{:?}", o.kind),
                    ));
                }
                order_acks.push(ack);
            }
            if self
                .book
                .active()
                .is_some_and(|o| o.kind == MissionKind::Withdraw)
            {
                self.request = None;
            }
            if self.config.request_reinforcement
                && self.request.is_none()
                && self
                    .book
                    .active()
                    .is_some_and(|o| o.kind != MissionKind::Withdraw)
            {
                self.request = Some(CapabilityRequest {
                    id: RequestId(1),
                    revision: 1,
                    product: self.config.product.clone(),
                    deadline: self
                        .config
                        .delivery_deadline
                        .unwrap_or(self.config.deadline),
                    rally: self.config.rally,
                });
                events.push(event(
                    Tier::Operations,
                    "capability_request",
                    self.book.active().map(MissionOrder::key),
                    self.config.product.clone(),
                ));
            }
        }
        if initial || s.tick.0.is_multiple_of(self.config.cadences.platoon) {
            self.evaluate_report(s, &mut reports, &mut events);
        }
        if self.book.state().terminal() {
            self.request = None;
        }
        self.withdraw_transferred_supply(&mut events);
        let supply = self.quartermaster.update(
            &SupplyInput {
                snapshot: s,
                request: self.request.as_ref(),
                feedback,
                due: initial || s.tick.0.is_multiple_of(self.config.cadences.quartermaster),
            },
            &mut self.ledger,
        );
        if initial || !supply.events.is_empty() || supply.blocker.is_some() {
            events.push(event(
                Tier::Quartermaster,
                "supply",
                None,
                format!("{:?} {:?}", supply.events, supply.blocker),
            ));
        }
        for unit in supply.delivered {
            if let Some(old) = self
                .roster
                .token(unit)
                .filter(|t| t.owner == ControllerId(3))
            {
                let squad = *self.members.keys().next().unwrap_or(&SquadId(1));
                self.roster
                    .transfer(unit, old, ControllerId(10 + squad.0), s.tick)?;
                self.members.entry(squad).or_default().push(unit);
                self.squads.entry(squad).or_default();
                events.push(DecisionEvent {
                    tier: Tier::Quartermaster,
                    event: "handoff".into(),
                    mission: self.book.active().map(MissionOrder::key),
                    unit: Some(unit),
                    detail: "delivery acknowledged; squad owns unit".into(),
                });
            }
        }
        for command in supply.commands {
            if let Some(token) = self
                .roster
                .token(command.unit())
                .filter(|t| t.owner == ControllerId(3))
            {
                self.next_proposal += 1;
                let id = ProposalId(self.next_proposal);
                if matches!(
                    command,
                    CoreCommand::QueueProduction { .. } | CoreCommand::CancelProduction { .. }
                ) {
                    self.quartermaster.mark_proposal(id);
                }
                self.scheduler.submit(CommandProposal {
                    id,
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: None,
                    valid_until: Tick(s.tick.0.saturating_add(30)),
                    command,
                });
                proposed += 1;
            }
        }
        let active = self.book.active().cloned();
        if let Some(order) = &active {
            let terminal = self.book.state().terminal();
            self.scheduler.set_region(Some(order.region));
            self.scheduler
                .set_mission(if terminal { None } else { Some(order.key()) });
            if initial || s.tick.0.is_multiple_of(self.config.cadences.execution) {
                for (&id, units) in &self.members {
                    let mut a = self.platoon.assignment(order, id, units.clone());
                    if terminal {
                        a.kind = if matches!(
                            order.kind,
                            MissionKind::Raid | MissionKind::Delay | MissionKind::Withdraw
                        ) {
                            MissionKind::Withdraw
                        } else {
                            MissionKind::Hold
                        };
                        a.expires = Tick(s.tick.0.saturating_add(30));
                    }
                    let controller = self.squads.entry(id).or_default();
                    controller.selection_interval = self.config.cadences.squad;
                    controller.selector = self.config.selector;
                    let output = if terminal {
                        controller.fallback(&a, s)
                    } else {
                        controller.update(&a, s)
                    };
                    squad_reports.push(output.report);
                    let commands = UnitExecutor.propose(
                        &output.formation,
                        &mut ExecutionContext {
                            roster: &self.roster,
                            expected_owner: ControllerId(10 + id.0),
                            mission: if terminal { None } else { Some(order.key()) },
                            valid_until: if terminal { a.expires } else { order.expires },
                            next_id: &mut self.next_proposal,
                        },
                    );
                    proposed += commands.len();
                    for command in commands {
                        self.scheduler.submit(command);
                    }
                }
                self.platoon.consume_reports(&squad_reports);
                events.push(event(
                    Tier::Squad,
                    "formation_execution",
                    Some(order.key()),
                    format!("{} persistent squads", self.members.len()),
                ));
                events.push(event(
                    Tier::Unit,
                    "command_proposals",
                    Some(order.key()),
                    proposed.to_string(),
                ));
            }
        }
        let before = self.scheduler.suppressed;
        let commands = self.scheduler.drain(s.tick, &self.roster);
        let suppressed = self.scheduler.suppressed - before;
        let decision = DecisionRecord {
            schema_version: 1,
            tick: s.tick,
            side: s.side,
            mission: active,
            reports,
            squads: squad_reports,
            events,
            proposed,
            suppressed,
            issued: commands.clone(),
            deferred: vec![],
            feedback: feedback.clone(),
            order_acks,
            closures: self.book.closures()[closure_start..].to_vec(),
            ownership: self.roster.records(),
        };
        Ok(BotStep { commands, decision })
    }
}
fn event(tier: Tier, name: &str, mission: Option<MissionKey>, detail: String) -> DecisionEvent {
    DecisionEvent {
        tier,
        event: name.into(),
        mission,
        unit: None,
        detail,
    }
}
