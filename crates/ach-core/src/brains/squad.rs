use crate::*;
pub struct SquadController {
    pub executor: FormationExecutor,
    pub selection_interval: u64,
    /// Decision rule for the formation mode; the runtime copies the bot's
    /// configured policy here before every update.
    pub selector: SelectorPolicy,
    next_selection: Tick,
    pub selection_ns: u128,
    pub execution_ns: u128,
    pub selections: u64,
    pub executions: u64,
}
impl Default for SquadController {
    fn default() -> Self {
        Self {
            executor: FormationExecutor::default(),
            selection_interval: 15,
            selector: SelectorPolicy::Heuristic,
            next_selection: Tick(0),
            selection_ns: 0,
            execution_ns: 0,
            selections: 0,
            executions: 0,
        }
    }
}
pub struct SquadOutput {
    pub formation: FormationOutput,
    pub report: SquadReport,
}
impl SquadController {
    /// Standing safety policy after a mission closes. Reset persistent modes
    /// so a previous Kite/Charge cannot continue under expired authority.
    pub fn fallback(&mut self, a: &SquadAssignment, s: &ActorSnapshot) -> SquadOutput {
        self.executor.state = None;
        self.executor
            .select(FormationMode::Hold, a, &a.units, s.tick);
        let formation = self.executor.execute(s);
        let report = SquadReport {
            squad: a.squad,
            assignment: a.key,
            requested: FormationMode::Hold,
            accepted: FormationMode::Hold,
            executing: FormationMode::Hold,
            quality: formation.quality,
            blocker: formation.blocker,
        };
        SquadOutput { formation, report }
    }
    /// The mission-aware default rule. It is also the scripted behavior the
    /// fixed controls fall back to when their mode has nothing to act on.
    fn scripted_mode(a: &SquadAssignment, s: &ActorSnapshot) -> FormationMode {
        let units: Vec<_> = a.units.iter().filter_map(|id| s.own(*id)).collect();
        if a.kind == MissionKind::Withdraw || s.tick >= a.expires {
            FormationMode::Hold
        } else if a.kind == MissionKind::Raid {
            // The mission anchor is a search/approach destination even before
            // the sensors disclose a target. Range advantage must not turn
            // an attack objective into indefinite perimeter loitering.
            FormationMode::Charge
        } else if a.kind == MissionKind::Defend || s.current_contacts().next().is_none() {
            FormationMode::Hold
        } else if a.kind == MissionKind::Delay {
            FormationMode::Kite
        } else if let Some(enemy) = s
            .current_contacts()
            .next()
            .and_then(|c| s.profile_for_contact(c))
        {
            if units.iter().all(|u| u.range > enemy.range * 1.15) {
                FormationMode::Kite
            } else {
                FormationMode::Hold
            }
        } else {
            FormationMode::Hold
        }
    }
    /// The mode this squad asks for. Scripted lifecycle (withdrawal and
    /// expired authority) always wins. A fixed control otherwise pins its mode
    /// wherever it can act: Charge and Hold need no contact, while Orbit,
    /// Encircle and Kite need a current one and otherwise leave the scripted
    /// approach or no-target behavior in place, so the report never claims a
    /// mode the squad is not attempting. Only current contacts count;
    /// remembered and ghost contacts are not enemies the squad can act on.
    fn requested_mode(&self, a: &SquadAssignment, s: &ActorSnapshot) -> FormationMode {
        let scripted = Self::scripted_mode(a, s);
        if a.kind == MissionKind::Withdraw || s.tick >= a.expires {
            return scripted;
        }
        match self.selector.fixed_mode() {
            None => scripted,
            Some(mode @ (FormationMode::Charge | FormationMode::Hold)) => mode,
            Some(mode) if s.current_contacts().next().is_some() => mode,
            Some(_) => scripted,
        }
    }
    pub fn update(&mut self, a: &SquadAssignment, s: &ActorSnapshot) -> SquadOutput {
        let selection_time = std::time::Instant::now();
        let mode = self.requested_mode(a, s);
        let new_assignment = self.executor.state.as_ref().is_none_or(|state| {
            state.assignment.key != a.key
                || state.assignment.kind != a.kind
                || state.assignment.target != a.target
                || state.assignment.anchor != a.anchor
        });
        if s.tick >= self.next_selection || new_assignment {
            self.executor.select(mode, a, &a.units, s.tick);
            self.next_selection = Tick(s.tick.0.saturating_add(self.selection_interval.max(1)));
            self.selections += 1;
        } else if let Some(state) = &self.executor.state {
            let retained = state.requested;
            self.executor.select(retained, a, &a.units, s.tick);
        }
        self.selection_ns += selection_time.elapsed().as_nanos();
        let execution_time = std::time::Instant::now();
        let formation = self.executor.execute(s);
        self.execution_ns += execution_time.elapsed().as_nanos();
        self.executions += 1;
        let report = SquadReport {
            squad: a.squad,
            assignment: a.key,
            requested: formation.requested,
            accepted: formation.accepted,
            executing: formation.accepted,
            quality: formation.quality,
            blocker: formation.blocker,
        };
        SquadOutput { formation, report }
    }
}
