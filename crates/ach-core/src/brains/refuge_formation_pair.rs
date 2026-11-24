//! SettleFormation-only stopped two-mobile recovery. This is a child of the
//! shared escape ledger: either participant consumes its one attempt there.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct PairContact {
    order: MissionOrder,
    bindings: Vec<(UnitId, OwnershipToken)>,
    origins: [Point2; 2],
}
#[derive(Clone, Debug)]
pub(super) struct PairControl {
    pub peer: UnitId,
    pub token: OwnershipToken,
    pub origin: Point2,
    pub position: Point2,
    pub definition: String,
    pub speed: f32,
    pub profile: CombatProfile,
    pub hold: InitialCancel,
    pub order: MissionOrder,
    pub bindings: Vec<(UnitId, OwnershipToken)>,
    pub reset_cache: bool,
    pub termination: PairTermination,
}
#[derive(Clone, Debug, Default, Serialize)]
pub(super) struct PairTermination {
    pub conflict_at: Option<Tick>,
    pub current_cancel: Option<ProposalId>,
    pub proposed: Option<Tick>,
    pub issued: Option<Tick>,
    pub acknowledged: Option<bool>,
    pub stop_delivery: &'static str,
}
impl PairControl {
    pub fn current(&self, o: &MissionOrder, s: &ActorSnapshot, roster: &Roster) -> bool {
        self.order == *o
            && self
                .bindings
                .iter()
                .all(|(id, t)| roster.token(*id) == Some(*t))
            && s.own(self.peer).is_some_and(|u| {
                u.active
                    && u.health > 0.
                    && u.role == UnitRole::Combat
                    && u.definition == self.definition
                    && u.speed == self.speed
                    && u.position == self.position
                    && point_distance(u.position, self.origin) <= 64.
            })
            && s.profiles
                .get(&self.definition)
                .is_some_and(|p| p.combat == self.profile)
    }
    pub fn stopped(&self, s: &ActorSnapshot) -> bool {
        source_stopped(s, self.peer)
    }
}
fn source_stopped(s: &ActorSnapshot, id: UnitId) -> bool {
    current_motion(s, id).is_some_and(|(_, l, h)| l == 0. && h == 0.)
        && update_status(s, id).is_some_and(|f| f.enabled && f.powered && !f.building && !f.stunned)
        && s.own_ground_motion
            .get(&id)
            .is_some_and(|m| m.braking_only && m.route_destination.is_none())
}

/// Exact two-mobile native half-share correction, in engine operation order.
pub(super) fn separated_pair(a: Point2, ar: f32, b: Point2, br: f32) -> (Point2, Point2) {
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    let minimum = ar + br;
    let d2 = dx * dx + dz * dz;
    if d2 >= minimum * minimum || d2 <= 1e-10 {
        return (a, b);
    }
    let d = d2.sqrt();
    let overlap = minimum - d;
    let inv = d.recip();
    let share = overlap * 0.5;
    let correction = Point2::new((dx * inv) * share, (dz * inv) * share);
    (
        Point2::new(a.x - correction.x, a.z - correction.z),
        Point2::new(b.x + correction.x, b.z + correction.z),
    )
}
/// Both endpoints must remain exact under every possible separation correction.
/// An uncertain/tie/nonidentity correction is refused, never folded into slack.
pub(super) fn identity_box(lo: Point2, hi: Point2, r: f32, b: Point2, br: f32) -> bool {
    if !lo.finite()
        || !hi.finite()
        || !b.finite()
        || lo.x > hi.x
        || lo.z > hi.z
        || lo.x < 0.
        || lo.z < 0.
        || b.x < 0.
        || b.z < 0.
        || !r.is_finite()
        || !br.is_finite()
        || r <= 0.
        || br <= 0.
    {
        return false;
    }
    if lo == hi {
        return separated_pair(lo, r, b, br) == (lo, b) && point_distance(lo, b) > 0.;
    }
    let dx = (b.x - hi.x).max(lo.x - b.x).max(0.);
    let dz = (b.z - hi.z).max(lo.z - b.z).max(0.);
    let d2 = dx * dx + dz * dz;
    let minimum = r + br;
    if !d2.is_finite() || !minimum.is_finite() {
        return false;
    }
    if d2 >= minimum * minimum {
        return true;
    }
    if d2 <= 1e-10 {
        return false;
    }
    let d = d2.sqrt();
    let share = (minimum - d) * 0.5;
    let inv = d.recip();
    let mx = (b.x - lo.x).abs().max((b.x - hi.x).abs());
    let mz = (b.z - lo.z).abs().max((b.z - hi.z).abs());
    let cx = ((mx * inv).next_up() * share).next_up();
    let cz = ((mz * inv).next_up() * share).next_up();
    cx.is_finite()
        && cz.is_finite()
        && cx < half_ulp_min(lo.x, hi.x).min(half_ulp_min(b.x, b.x))
        && cz < half_ulp_min(lo.z, hi.z).min(half_ulp_min(b.z, b.z))
}
pub(super) fn original_identity(
    a: &Attempt,
    lo: Point2,
    hi: Point2,
    r: f32,
    c: &OwnedCircleFloor,
) -> bool {
    if a.pair.as_ref().is_some_and(|p| p.peer == c.unit) {
        identity_box(lo, hi, r, c.center, c.radius)
    } else {
        separation_identity_box(lo, hi, r, c.center, c.radius)
    }
}
pub(super) fn held_geometry(
    a: &Attempt,
    o: &MissionOrder,
    s: &ActorSnapshot,
    mover: UnitId,
) -> Option<()> {
    let Some(peer) = a.pair.as_ref() else {
        return Some(());
    };
    if peer.order != *o
        || !peer.hold.ack
        || !peer.stopped(s)
        || point_distance(peer.position, peer.origin) > 64.
        || !legal(o, s, peer.position, peer.profile.radius)
    {
        return None;
    }
    let terrain = s.known_terrain.as_ref()?.service().ok()?;
    let class = s.own_movement_classes.get(&peer.peer)?;
    if terrain
        .passable(class, peer.position, peer.profile.radius)
        .ok()
        != Some(Some(true))
    {
        return None;
    }
    let bodies = shapes(s, &BTreeSet::from([mover, peer.peer]))?;
    if !physical(
        &[peer.position, peer.position],
        peer.profile.radius,
        &bodies,
    ) {
        return None;
    }
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        return None;
    };
    let guards = movement_guards(s, stations);
    guards
        .get(&peer.peer)?
        .allows_segment(peer.origin, peer.position, peer.position)
        .then_some(())
}
impl RefugeEscapeLedger {
    pub(super) fn pair_owner(&self, id: UnitId) -> Option<UnitId> {
        self.attempts
            .iter()
            .find_map(|(m, a)| a.pair.as_ref().is_some_and(|p| p.peer == id).then_some(*m))
    }
    fn reserved(&self, id: UnitId) -> bool {
        self.attempts.contains_key(&id) || self.pair_owner(id).is_some()
    }
    pub fn prepare_pairs(&mut self, o: &MissionOrder, s: &ActorSnapshot, roster: &Roster) {
        for a in self
            .attempts
            .values_mut()
            .filter(|a| a.pair.is_some() && !matches!(a.phase, Phase::Blocked | Phase::Completed))
        {
            if a.pair
                .as_ref()
                .is_some_and(|p| !p.current(o, s, roster) || !p.stopped(s))
            {
                block(a, "pair_current_full_order_bindings_or_peer_proof_changed");
            }
        }
        let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
            return;
        };
        if o.validate(s.tick).is_err()
            || s.tick >= o.deadline.min(o.expires)
            || !named_bodies_unchanged(s, stations)
        {
            return;
        }
        let Some(bindings) = stations
            .iter()
            .map(|p| {
                roster
                    .token(p.unit)
                    .filter(|_| roster.role(p.unit) == Some(UnitRole::Combat))
                    .map(|t| (p.unit, t))
            })
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let Some(grid) = s.own_route_grid.filter(|g| g.valid_for(s.map_size)) else {
            return;
        };
        // At most 128 named members: 8,128 pair observations. Current body
        // discovery is conservative and includes every unrelated owned body.
        for (i, m) in stations.iter().enumerate() {
            for p in &stations[i + 1..] {
                if self.reserved(m.unit) || self.reserved(p.unit) {
                    continue;
                }
                let mu = s.own(m.unit).unwrap();
                let pu = s.own(p.unit).unwrap();
                if mu.speed <= 0. || pu.speed <= 0. {
                    continue;
                }
                if point_distance(mu.position, pu.position)
                    >= f64::from(m.radius) + f64::from(p.radius)
                {
                    self.pair_contacts.remove(&(m.unit, p.unit));
                    continue;
                }
                let key = (m.unit, p.unit);
                let contact = self
                    .pair_contacts
                    .entry(key)
                    .or_insert_with(|| PairContact {
                        order: o.clone(),
                        bindings: bindings.clone(),
                        origins: [mu.position, pu.position],
                    })
                    .clone();
                if contact.order != *o || contact.bindings != bindings {
                    continue;
                }
                if !source_stopped(s, m.unit) || !source_stopped(s, p.unit) {
                    continue;
                }
                if point_distance(mu.position, contact.origins[0]) > 64.
                    || point_distance(pu.position, contact.origins[1]) > 64.
                {
                    continue;
                }
                let ignored = BTreeSet::from([m.unit, p.unit]);
                let Some(other) = shapes(s, &ignored) else {
                    continue;
                };
                if !physical(&[mu.position, mu.position], m.radius, &other)
                    || !physical(&[pu.position, pu.position], p.radius, &other)
                {
                    continue;
                }
                let Some(cell) = grid.cell(mu.position) else {
                    continue;
                };
                let Some(profile) = s.profiles.get(&pu.definition).map(|p| p.combat) else {
                    continue;
                };
                self.attempts.insert(
                    m.unit,
                    Attempt {
                        key: o.key(),
                        deadline: contact.order.deadline,
                        expires: contact.order.expires,
                        token: roster.token(m.unit).unwrap(),
                        origin: contact.origins[0],
                        grid,
                        sealed_pose: None,
                        initial_cancel: InitialCancel::default(),
                        circle_floors: vec![OwnedCircleFloor {
                            unit: p.unit,
                            center: pu.position,
                            radius: p.radius,
                            initial_distance: None,
                            floor: None,
                        }],
                        cell,
                        originals: vec![],
                        previous: vec![],
                        phase: Phase::WaitingForBraking,
                        retarget_pending: false,
                        observed_goal_blockers: Default::default(),
                        peer_clearance_wait: PeerClearanceWait::Unused,
                        target: None,
                        started: None,
                        last_observed: s.tick,
                        candidate_count: 0,
                        pulses: 0,
                        pulse_started: None,
                        qualified_tick: None,
                        qualified_snapshot: None,
                        next_drive: None,
                        max_envelope: 0.,
                        move_proposal: None,
                        move_proposed: None,
                        move_issued: None,
                        move_ack: false,
                        stop_proposal: None,
                        stop_proposed: None,
                        stop_issued: None,
                        stop_ack: false,
                        reason: "pair_wait_both_actual_holds_and_actor_stops",
                        pair: Some(PairControl {
                            peer: p.unit,
                            token: roster.token(p.unit).unwrap(),
                            origin: contact.origins[1],
                            position: pu.position,
                            definition: pu.definition.clone(),
                            speed: pu.speed,
                            profile,
                            hold: InitialCancel::default(),
                            order: contact.order,
                            bindings: contact.bindings,
                            reset_cache: true,
                            termination: Default::default(),
                        }),
                    },
                );
            }
        }
    }
    pub(super) fn peer_command(
        &mut self,
        id: UnitId,
        o: &MissionOrder,
        s: &ActorSnapshot,
        token: OwnershipToken,
    ) -> Option<CoreCommand> {
        let mover = self.pair_owner(id)?;
        let a = self.attempts.get_mut(&mover).unwrap();
        let pair = a.pair.as_ref().unwrap();
        if a.phase == Phase::Completed
            && pair.order == *o
            && pair.token == token
            && s.tick < a.deadline.min(a.expires)
        {
            return None;
        }
        if pair.token != token || pair.order != *o || s.tick >= a.deadline.min(a.expires) {
            block(a, "pair_peer_authority_changed")
        }
        Some(CoreCommand::CancelOrders { unit: id })
    }
    pub fn participant_units(&self) -> BTreeSet<UnitId> {
        self.attempts
            .iter()
            .filter(|(_, a)| a.pair.is_some() && a.phase != Phase::Completed)
            .flat_map(|(id, a)| std::iter::once(*id).chain(a.pair.as_ref().map(|p| p.peer)))
            .collect()
    }
    pub fn paired_active(&self, id: UnitId) -> bool {
        let mover = self.pair_owner(id).unwrap_or(id);
        self.attempts
            .get(&mover)
            .is_some_and(|a| a.pair.is_some() && a.phase != Phase::Completed)
    }
    pub fn take_pair_cache_resets(&mut self) -> BTreeSet<UnitId> {
        let mut out = BTreeSet::new();
        for (m, a) in &mut self.attempts {
            if let Some(p) = a.pair.as_mut().filter(|p| p.reset_cache) {
                p.reset_cache = false;
                out.insert(*m);
                out.insert(p.peer);
            }
        }
        out
    }
    pub fn current_recovery_ids(&self, tick: Tick) -> BTreeSet<ProposalId> {
        self.current_commands
            .iter()
            .filter_map(|(id, (at, p))| {
                let m = self.pair_owner(*id).unwrap_or(*id);
                (*at == tick
                    && self.attempts.get(&m).is_some_and(|a| {
                        a.pair.is_some() && !matches!(a.phase, Phase::Blocked | Phase::Completed)
                    }))
                .then_some(*p)
            })
            .collect()
    }
    pub fn conflicting_cancel(&mut self, ids: &BTreeMap<ProposalId, UnitId>, tick: Tick) {
        let current = self.current_recovery_ids(tick);
        // The scheduler gate supplies only active participants' pending
        // Cancels. A stricter source wins; no recovery Move survives this tick.
        for (id, unit) in ids.iter().filter(|(id, _)| !current.contains(id)) {
            let _ = id;
            let mover = self.pair_owner(*unit).unwrap_or(*unit);
            if let Some(a) = self.attempts.get_mut(&mover).filter(|a| {
                a.pair.is_some() && !matches!(a.phase, Phase::Completed | Phase::Blocked)
            }) {
                let t = &mut a.pair.as_mut().unwrap().termination;
                t.conflict_at = Some(tick);
                t.stop_delivery = "unknown_no_current_controller_cancel";
                block(a, "pair_external_stricter_cancel_terminates_motion");
            }
        }
    }
    pub fn conflict_units(&self, tick: Tick) -> BTreeSet<UnitId> {
        self.attempts
            .iter()
            .filter(|(_, a)| {
                a.phase == Phase::Blocked
                    && a.pair
                        .as_ref()
                        .is_some_and(|p| p.termination.conflict_at == Some(tick))
            })
            .flat_map(|(id, a)| [*id, a.pair.as_ref().unwrap().peer])
            .collect()
    }
    pub fn converted_cancels(&mut self, tick: Tick, converted: &BTreeMap<UnitId, ProposalId>) {
        for (id, a) in &mut self.attempts {
            if let Some(p) = a
                .pair
                .as_mut()
                .filter(|p| p.termination.conflict_at == Some(tick))
                && let Some(proposal) = converted.get(id) {
                    p.termination.current_cancel = Some(*proposal);
                    p.termination.proposed = Some(tick);
                    p.termination.stop_delivery =
                        "current_pending_move_converted_cancel_not_yet_issued";
                }
        }
    }
    pub(super) fn terminal_cancel_proposal(
        &mut self,
        id: UnitId,
        proposal: ProposalId,
        tick: Tick,
    ) {
        if let Some(a) = self
            .attempts
            .get_mut(&id)
            .filter(|a| a.phase == Phase::Blocked)
            && let Some(p) = a.pair.as_mut() {
                let t = &mut p.termination;
                if t.issued.is_none() {
                    t.current_cancel = Some(proposal);
                    t.proposed = Some(tick);
                    t.stop_delivery = "controller_cancel_proposed_stop_unknown";
                }
            }
    }
    pub(super) fn terminal_cancels_issued(
        &mut self,
        s: &ActorSnapshot,
        commands: &[CommandProposal],
    ) {
        for command in commands {
            if let Some(a) = self
                .attempts
                .get_mut(&command.command.unit())
                .filter(|a| a.phase == Phase::Blocked)
                && let Some(pair) = a.pair.as_mut() {
                    let t = &mut pair.termination;
                    if t.current_cancel == Some(command.id)
                        && t.proposed == Some(s.tick)
                        && command.owner == a.token.owner
                        && command.epoch == a.token.epoch
                        && command.mission == Some(a.key)
                        && s.tick < command.valid_until
                        && matches!(command.command, CoreCommand::CancelOrders { .. })
                    {
                        t.issued = Some(s.tick);
                        t.stop_delivery = "actual_cancel_issued_wait_ack_and_source_stop";
                    }
                }
        }
    }
    pub(super) fn observe_terminal_cancel(
        a: &mut Attempt,
        s: &ActorSnapshot,
        id: UnitId,
        feedback: &AdapterFeedback,
    ) {
        if let Some(p) = a.pair.as_mut() {
            let t = &mut p.termination;
            for result in &feedback.commands {
                if t.current_cancel == Some(result.proposal) {
                    let valid = t
                        .issued
                        .is_some_and(|at| at.0.checked_add(1) == Some(s.tick.0))
                        && result.accepted;
                    t.acknowledged = Some(valid);
                    t.stop_delivery = if valid {
                        "actual_cancel_acknowledged_stop_not_inferred"
                    } else {
                        "cancel_rejected_or_transport_unknown"
                    };
                }
            }
            if t.acknowledged == Some(true) && source_stopped(s, id) && p.stopped(s) {
                p.termination.stop_delivery = "actual_cancel_acknowledged_and_actor_stops_observed";
            }
        }
    }
    pub fn paired_reports(&self) -> Vec<serde_json::Value> {
        self.attempts.iter().filter_map(|(id,a)|a.pair.as_ref().map(|p|serde_json::json!({"mover":id,"peer":p.peer,"peer_owner":p.token.owner,"peer_epoch":p.token.epoch,"peer_origin":p.origin,"peer_pose":p.position,"hold":p.hold,"termination":p.termination,"mission":a.key,"phase":a.phase,"started":a.started,"pulses":a.pulses}))).collect()
    }
}
