use crate::brains::platoon_plan::SquadRole;
use crate::policy::DensePolicy;
use crate::squad_policy::{
    DEFERRED_ROLE_FEATURE_SCHEMA, OPENING_ROLE_FEATURE_SCHEMA, POST_CONTACT_FEATURE_SCHEMA,
    PostContactEvent, SquadDecision, SquadPolicyContext, action_index, decide_squad_action_with_scope,
    lifecycle_legal, post_contact,
};
use crate::*;
#[cfg(test)]
#[path = "squad_post_contact_tests.rs"]
mod post_contact_tests;
pub struct SquadController {
    pub executor: FormationExecutor,
    pub selection_interval: u64,
    /// Decision rule for the formation mode; the runtime copies the bot's
    /// configured policy here before every update.
    pub selector: SelectorPolicy,
    next_selection: Tick,
    learned_authority: bool,
    post_contact: Option<PostContactLease>,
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
            learned_authority: false,
            post_contact: None,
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

#[derive(Clone, Copy)]
struct PostContactLease {
    assignment: MissionKey,
    role: SquadRole,
    mode: FormationMode,
    expires: Tick,
}

impl SquadController {
    /// Standing safety policy after a mission closes. Reset persistent modes
    /// so a previous Kite/Charge cannot continue under expired authority.
    pub fn fallback(&mut self, a: &SquadAssignment, s: &ActorSnapshot) -> SquadOutput {
        self.learned_authority = false;
        self.post_contact = None;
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
    /// The tactical candidate rule (`SelectorPolicy::Tactical`). It is a small,
    /// explainable table, not a tuned or learned policy, and it is a baseline
    /// to be evaluated, not a claim of improvement over `scripted_mode`.
    ///
    /// Lifecycle (WITHDRAW, expiry) is decided by the caller before this runs.
    /// Everything here uses only facts the squad may legally hold now:
    /// the live members (`active`, health above zero, own `range`), the
    /// mission kind and region, the protected asset (own unit `a.target`) and
    /// the CURRENT contacts. Remembered and ghost contacts are never read:
    /// they neither trigger an engagement nor count as a threat.
    ///
    /// Threat picture, taken over mission-relevant current contacts, not the
    /// first one. HOLD uses contacts inside its region. DEFEND uses contacts
    /// within the squad's reach OR their known firing reach of its live own
    /// asset; a missing asset falls back to region scope. Unknown enemy range
    /// is never inferred. RAID and DELAY use all current contacts.
    ///
    /// - any current contact without a catalog profile (radar blip, or a name
    ///   the catalog does not hold) makes the picture `Unknown`; its range is
    ///   never guessed;
    /// - otherwise the threat range `T` is the largest identified range.
    ///
    /// Range class (margin `RANGE_MARGIN` = 1.15), judged member by member,
    /// never by an average over a mixed squad:
    /// - `Advantage` when the SHORTEST live member range exceeds `1.15 * T`;
    /// - `Disadvantage` when `T` exceeds `1.15 *` the LONGEST live member range;
    /// - otherwise (any mix, or within the margin) `Even`.
    ///
    /// `Unknown` is never an advantage.
    ///
    /// Mission table (output is always one of the five existing modes):
    /// - RAID: no current contact -> Charge (approach the objective). With
    ///   contacts: Kite only on a known `Advantage` (stand off at own range
    ///   while still closing on the contact), otherwise Charge (an unknown,
    ///   even, mixed or outranged raider must still reach the objective, and
    ///   closing quickly is better than loitering inside a longer reach).
    /// - HOLD: engages only when a current contact is inside the mission
    ///   region; contacts outside it are not pursued. Engaged: `Advantage` ->
    ///   Kite, `Disadvantage` -> Charge (the contact is already inside the
    ///   region, and the executor keeps the squad inside it), `Even`/`Unknown`
    ///   -> Hold.
    /// - DEFEND: the same engagement table, but triggered only when a current
    ///   contact is within the squad's longest live member range OR its own
    ///   identified weapon range of the protected asset, so a contact
    ///   elsewhere in the region is not chased). If the asset is not visible
    ///   as a live own unit, the HOLD region trigger is used instead.
    /// - DELAY: Kite whenever any current contact exists (delaying is the
    ///   authorized behavior and does not depend on winning the range fight),
    ///   otherwise Hold.
    /// - WITHDRAW: Hold (normally pre-empted by the lifecycle check).
    ///
    /// With no live member to act the rule answers Hold: nothing can execute
    /// and an empty squad must not read as vacuously outranging everyone.
    pub(crate) fn tactical_mode(a: &SquadAssignment, s: &ActorSnapshot) -> FormationMode {
        /// Same 15% margin the scripted rule uses for "clearly outranges".
        const RANGE_MARGIN: f32 = 1.15;
        let ranges: Vec<f32> = a
            .units
            .iter()
            .filter_map(|id| s.own(*id))
            .filter(|u| u.active && u.health > 0.0)
            .map(|u| u.range)
            .collect();
        if ranges.is_empty() {
            return FormationMode::Hold;
        }
        let shortest = ranges.iter().copied().fold(f32::INFINITY, f32::min);
        let longest = ranges.iter().copied().fold(0.0, f32::max);
        let asset = a
            .target
            .and_then(|id| s.own(id))
            .filter(|u| u.active && u.health > 0.0);
        let contacts: Vec<&Contact> = s
            .current_contacts()
            .filter(|contact| Self::tactical_contact(a, s, longest, asset, contact))
            .collect();
        // None when any current contact is unidentified; otherwise the largest
        // identified range (0 for an empty list, which no branch uses).
        let threat = contacts.iter().try_fold(0.0_f32, |worst, c| {
            s.profile_for_contact(c).map(|p| worst.max(p.range))
        });
        // The engagement table shared by HOLD and DEFEND once triggered.
        let engage = || match threat {
            None => FormationMode::Hold,
            Some(t) if shortest > t * RANGE_MARGIN => FormationMode::Kite,
            Some(t) if t > longest * RANGE_MARGIN => FormationMode::Charge,
            Some(_) => FormationMode::Hold,
        };
        match a.kind {
            MissionKind::Withdraw => FormationMode::Hold,
            MissionKind::Delay if contacts.is_empty() => FormationMode::Hold,
            MissionKind::Delay => FormationMode::Kite,
            MissionKind::Raid => match threat {
                _ if contacts.is_empty() => FormationMode::Charge,
                Some(t) if shortest > t * RANGE_MARGIN => FormationMode::Kite,
                _ => FormationMode::Charge,
            },
            MissionKind::Hold | MissionKind::Defend => {
                if !contacts.is_empty() {
                    engage()
                } else {
                    FormationMode::Hold
                }
            }
        }
    }

    pub(crate) fn tactical_contact(
        a: &SquadAssignment,
        s: &ActorSnapshot,
        longest: f32,
        asset: Option<&OwnUnit>,
        contact: &Contact,
    ) -> bool {
        match a.kind {
            MissionKind::Hold => a.region.contains(contact.position),
            MissionKind::Defend => match asset {
                Some(asset) => {
                    let reach = s
                        .profile_for_contact(contact)
                        .map_or(longest, |profile| longest.max(profile.range));
                    contact.position.distance(asset.position) <= reach
                }
                None => a.region.contains(contact.position),
            },
            _ => true,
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
        match self.selector {
            SelectorPolicy::Heuristic => scripted,
            SelectorPolicy::Tactical => Self::tactical_mode(a, s),
            SelectorPolicy::Charge
            | SelectorPolicy::Hold
            | SelectorPolicy::Orbit
            | SelectorPolicy::Encircle
            | SelectorPolicy::Kite => match self.selector.fixed_mode() {
                Some(mode @ (FormationMode::Charge | FormationMode::Hold)) => mode,
                Some(mode) if s.current_contacts().next().is_some() => mode,
                _ => scripted,
            },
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
        self.execute(a, s)
    }

    /// Evaluate the actor only on selection polls. Loss of a required contact
    /// or withdrawal/expiry can revoke a previously accepted mode between polls.
    pub fn update_learned(
        &mut self,
        a: &SquadAssignment,
        s: &ActorSnapshot,
        model: &DensePolicy,
        seed: Option<u64>,
    ) -> Result<(SquadOutput, Option<SquadDecision>), CoreError> {
        if matches!(
            model.feature_schema.as_str(),
            OPENING_ROLE_FEATURE_SCHEMA | DEFERRED_ROLE_FEATURE_SCHEMA | POST_CONTACT_FEATURE_SCHEMA
        ) {
            return Err(CoreError::UnsupportedConstraint);
        }
        self.update_learned_for_role(a, s, model, None, seed, false)
    }

    pub(crate) fn update_learned_for_role(
        &mut self,
        a: &SquadAssignment,
        s: &ActorSnapshot,
        model: &DensePolicy,
        role: Option<SquadRole>,
        seed: Option<u64>,
        tactical_only: bool,
    ) -> Result<(SquadOutput, Option<SquadDecision>), CoreError> {
        self.update_with_selection(a, s, |context| {
            decide_squad_action_with_scope(model, context, role, seed, tactical_only)
        })
    }

    pub(crate) fn update_with_selection(
        &mut self,
        a: &SquadAssignment,
        s: &ActorSnapshot,
        choose: impl FnOnce(&SquadPolicyContext) -> Result<SquadDecision, CoreError>,
    ) -> Result<(SquadOutput, Option<SquadDecision>), CoreError> {
        let selection_time = std::time::Instant::now();
        let reset = self.executor.assignment_resets(a);
        let previous = self.executor.state.as_ref();
        let due = !self.learned_authority
            || s.tick >= self.next_selection
            || reset
            || previous.is_some_and(|state| state.assignment.key != a.key);
        let legal = lifecycle_legal(a, s);
        let decision = due
            .then(|| {
                let state = if reset { None } else { previous };
                choose(&SquadPolicyContext::observe(a, s, state))
            })
            .transpose()?;
        let mode = if let Some(decision) = &decision {
            self.next_selection = Tick(s.tick.0.saturating_add(self.selection_interval.max(1)));
            self.selections += 1;
            decision.mode()
        } else {
            let state = previous.expect("an uninitialized formation always selects");
            if legal[action_index(state.requested)] && legal[action_index(state.accepted)] {
                state.requested
            } else if legal[action_index(FormationMode::Charge)] && a.kind == MissionKind::Raid {
                FormationMode::Charge
            } else {
                FormationMode::Hold
            }
        };
        if let Some(state) = self.executor.state.as_mut()
            && (!legal[action_index(state.accepted)]
                || state
                    .return_state
                    .as_ref()
                    .is_some_and(|saved| !legal[action_index(saved.accepted)]))
        {
            state.dwell_until = s.tick;
            state.return_state = None;
            state.interrupt_until = None;
        }
        self.executor.select(mode, a, &a.units, s.tick);
        self.learned_authority = true;
        self.selection_ns += selection_time.elapsed().as_nanos();
        Ok((self.execute(a, s), decision))
    }

    pub(crate) fn update_post_contact(
        &mut self,
        a: &SquadAssignment,
        s: &ActorSnapshot,
        model: &DensePolicy,
        role: Option<SquadRole>,
        seed: Option<u64>,
        spent: &mut bool,
    ) -> Result<(SquadOutput, Option<SquadDecision>, Option<PostContactEvent>), CoreError> {
        let authorized = a.kind != MissionKind::Withdraw
            && role.is_some_and(|role| !matches!(role, SquadRole::Withdraw | SquadRole::Assemble))
            && s.tick < a.expires;
        let stable = self.executor.state.as_ref().is_some_and(|state| {
            state.assignment.key == a.key
                && state.return_state.is_none()
                && !self.executor.assignment_resets(a)
        });
        let reach = if self.post_contact.is_some() || (!*spent && authorized && stable) {
            post_contact::ContactReach::observe(a, s)
        } else {
            Default::default()
        };
        let mut event = self.post_contact.and_then(|lease| {
            if !authorized || !lifecycle_legal(a, s)[action_index(lease.mode)] {
                Some(PostContactEvent::AuthorityLost)
            } else if !stable || lease.assignment != a.key || Some(lease.role) != role {
                Some(PostContactEvent::AssignmentChanged)
            } else if lease.mode == FormationMode::Hold && reach.unsafe_hold() {
                Some(PostContactEvent::UnsafeHold)
            } else if !reach.local_contact {
                Some(PostContactEvent::LocalContactLost)
            } else if s.tick >= lease.expires {
                Some(PostContactEvent::Expired)
            } else {
                None
            }
        });
        if event.is_some() {
            self.end_learned_authority(s.tick);
        }

        let mut lease = self.post_contact;
        let offer = (!*spent && authorized && stable && reach.local_contact).then_some((model, seed));
        let (output, decision) = self.update_with_selection(a, s, |context| {
            let (choice, evaluated) = post_contact::choose(
                context, a, s, role, reach, offer, lease.map(|grant| grant.mode),
            )?;
            if evaluated && let Some(role) = role {
                *spent = true;
                if choice.mode() != context.tactical {
                    lease = Some(PostContactLease {
                        assignment: a.key,
                        role,
                        mode: choice.mode(),
                        expires: Tick(s.tick.0.saturating_add(post_contact::OVERRIDE_TICKS)),
                    });
                    event = Some(PostContactEvent::Activated);
                }
            }
            Ok(choice)
        })?;
        self.post_contact = lease;
        Ok((output, decision, event))
    }

    pub(crate) fn revoke_post_contact(&mut self, now: Tick) -> bool {
        if self.post_contact.is_none() {
            return false;
        }
        self.end_learned_authority(now);
        true
    }

    pub(crate) fn end_learned_authority(&mut self, now: Tick) -> bool {
        self.post_contact = None;
        if !std::mem::take(&mut self.learned_authority) {
            return false;
        }
        self.next_selection = now;
        if let Some(state) = self.executor.state.as_mut() {
            state.dwell_until = now;
            state.return_state = None;
            state.interrupt_until = None;
        }
        true
    }

    fn execute(&mut self, a: &SquadAssignment, s: &ActorSnapshot) -> SquadOutput {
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
