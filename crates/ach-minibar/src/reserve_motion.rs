//! Own drive bounds for the single authoritative team command stream.
//! Realized displacement is deliberately not an input. Native separation can
//! stop displacement while leaving the drive motor running.
use ach_core::*;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Order {
    tick: Tick,
    unit: UnitId,
    cancel: bool,
    serial: u64,
}
struct UnitFrame {
    definition: String,
    bounds: DriveSpeedInterval,
    braking: bool,
    cancel_armed: bool,
}
struct Frame {
    side: u8,
    tick: Tick,
    units: BTreeMap<UnitId, UnitFrame>,
}
#[derive(Default)]
pub(crate) struct DriveTracker {
    previous: Option<Frame>,
    pending: BTreeMap<ProposalId, Order>,
    accepted: Vec<Order>,
    serial: u64,
}
impl DriveTracker {
    pub fn emitted(&mut self, p: &CommandProposal, tick: Tick) {
        let cancel = match &p.command {
            CoreCommand::CancelOrders { .. } => true,
            CoreCommand::CombatIntent {
                destination,
                target,
                ..
            } => destination.is_none() && target.is_none(),
            _ => return,
        };
        if self.pending.len() >= 8192 || self.serial == u64::MAX {
            self.previous = None;
            self.pending.clear();
            self.accepted.clear();
            self.serial = 0;
        }
        self.serial += 1;
        self.pending.insert(
            p.id,
            Order {
                tick,
                unit: p.command.unit(),
                cancel,
                serial: self.serial,
            },
        );
    }
    pub fn feedback(&mut self, results: &[CommandResult]) {
        for result in results {
            if let Some(order) = self.pending.remove(&result.proposal) {
                if result.accepted {
                    if self.accepted.len() >= 8192 {
                        self.previous = None;
                        self.accepted.clear();
                    }
                    self.accepted.push(order);
                }
            }
        }
    }
    pub fn observe(&mut self, s: &mut ActorSnapshot) {
        if s.validate().is_err() {
            self.previous = None;
            self.pending.clear();
            self.accepted.clear();
            return;
        }
        let prior = self.previous.take();
        let continuous = prior
            .as_ref()
            .is_some_and(|p| p.side == s.side && p.tick.0.checked_add(1) == Some(s.tick.0));
        if !continuous {
            self.pending.clear();
            self.accepted.clear();
        }
        let previous = prior.filter(|_| continuous);
        let mut accepted = BTreeMap::new();
        for order in self.accepted.drain(..) {
            if order.tick.0.checked_add(1) != Some(s.tick.0) {
                continue;
            }
            if accepted
                .get(&order.unit)
                .is_none_or(|old: &Order| old.serial < order.serial)
            {
                accepted.insert(order.unit, order);
            }
        }
        self.pending
            .retain(|_, o| o.tick.0.checked_add(1).is_some_and(|t| t >= s.tick.0));
        let mut units = BTreeMap::new();
        for own in &s.units {
            let Some(facts) = s.own_ground_motion.get_mut(&own.id) else {
                continue;
            };
            let Some(profile) = s.profiles.get(&own.definition) else {
                continue;
            };
            let p = &profile.combat;
            if !own.active
                || own.health <= 0.
                || !p.ground_movement
                || !own.speed.is_finite()
                || own.speed < 0.
                || !p.reverse_speed.is_finite()
                || p.reverse_speed < 0.
                || !p.acceleration.is_finite()
                || p.acceleration <= 0.
                || !p.braking.is_finite()
                || p.braking <= 0.
            {
                continue;
            }
            let old = previous
                .as_ref()
                .and_then(|p| p.units.get(&own.id))
                .filter(|u| u.definition == own.definition);
            let order = accepted.get(&own.id);
            let cancel_armed = facts.braking_only
                && match order {
                    Some(order) => order.cancel,
                    None => old.is_some_and(|u| u.cancel_armed),
                };
            let mut bounds = old.map(|u| u.bounds).unwrap_or(DriveSpeedInterval {
                lower: -p.reverse_speed,
                upper: own.speed,
            });
            if let Some(old) = old {
                // A matching Cancel ACK arms the proof, but contraction needs
                // the whole preceding certified no-acquisition interval too.
                let braking = cancel_armed && old.braking && order.is_none_or(|o| o.cancel);
                if braking {
                    bounds.lower = (bounds.lower + p.braking * (1. / 30.)).min(0.);
                    bounds.upper = (bounds.upper - p.braking * (1. / 30.)).max(0.);
                } else {
                    // Any native destination, direction, waypoint pop or route
                    // rebuild is possible. No post-pop route is backdated.
                    bounds.lower = (bounds.lower - p.acceleration * (1. / 30.))
                        .max(-p.reverse_speed)
                        .min(0.);
                    bounds.upper = (bounds.upper + p.acceleration * (1. / 30.))
                        .min(own.speed)
                        .max(0.);
                }
            }
            // A genuinely current adapter-native scalar/bound may override
            // temporal inference. The current native public World API has no
            // such scalar, so its adapter leaves the field absent initially.
            if let Some(native) = facts.drive_speed {
                bounds = native;
            }
            if bounds.lower < -p.reverse_speed
                || bounds.upper > own.speed
                || bounds.lower > bounds.upper
                || !bounds.lower.is_finite()
                || !bounds.upper.is_finite()
            {
                continue;
            }
            facts.drive_speed = Some(bounds);
            units.insert(
                own.id,
                UnitFrame {
                    definition: own.definition.clone(),
                    bounds,
                    braking: facts.braking_only,
                    cancel_armed,
                },
            );
        }
        self.previous = Some(Frame {
            side: s.side,
            tick: s.tick,
            units,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot(tick: u64) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(512., 512.));
        s.units.push(OwnUnit {
            id: UnitId(1),
            definition: "ground".into(),
            position: Point2::new(100., 100.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 100.,
            speed: 30.,
        });
        s.profiles.insert(
            "ground".into(),
            UnitProfile {
                name: "ground".into(),
                health: 100.,
                cost: ResourceAmount::new(1., 0.),
                build_time: 1.,
                build_power: 0.,
                speed: 30.,
                range: 100.,
                damage: 1.,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    ground_movement: true,
                    acceleration: 30.,
                    braking: 60.,
                    reverse_speed: 10.,
                    ..Default::default()
                },
            },
        );
        s.own_ground_motion.insert(
            UnitId(1),
            OwnGroundMotion {
                route_destination: None,
                drive_speed: None,
                braking_only: true,
            },
        );
        s.own_kinematics.insert(
            UnitId(1),
            OwnKinematics {
                heading: 0.,
                realized_velocity: Some(Point2::new(0., 0.)),
            },
        );
        s
    }
    fn cancel(id: u64) -> CommandProposal {
        CommandProposal {
            id: ProposalId(id),
            owner: ControllerId(1),
            epoch: 1,
            mission: None,
            valid_until: Tick(100),
            command: CoreCommand::CancelOrders { unit: UnitId(1) },
        }
    }
    fn bound(s: &ActorSnapshot) -> DriveSpeedInterval {
        s.own_ground_motion[&UnitId(1)].drive_speed.unwrap()
    }
    #[test]
    fn stationary_displacement_and_idle_without_cancel_do_not_prove_stopped_drive() {
        let mut t = DriveTracker::default();
        for tick in 0..25 {
            let mut s = snapshot(tick);
            t.observe(&mut s);
            assert_eq!(
                bound(&s),
                DriveSpeedInterval {
                    lower: -10.,
                    upper: 30.
                }
            );
        }
    }
    #[test]
    fn correlated_cancel_and_continuous_braking_contract_bound_then_move_reopens_it() {
        let mut t = DriveTracker::default();
        let mut s = snapshot(0);
        t.observe(&mut s);
        t.emitted(&cancel(7), Tick(0));
        t.feedback(&[CommandResult {
            proposal: ProposalId(99),
            accepted: true,
            reason: None,
        }]);
        let mut s = snapshot(1);
        t.observe(&mut s);
        assert_eq!(bound(&s).upper, 30.);
        t.emitted(&cancel(8), Tick(1));
        t.feedback(&[CommandResult {
            proposal: ProposalId(8),
            accepted: true,
            reason: None,
        }]);
        for tick in 2..=16 {
            let mut s = snapshot(tick);
            t.observe(&mut s);
            assert_eq!(bound(&s).upper, (30. - 2. * (tick - 1) as f32).max(0.));
        }
        let mut move_order = cancel(9);
        move_order.command = CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(200., 100.)),
            target: None,
            pursuit: false,
        };
        t.emitted(&move_order, Tick(16));
        t.feedback(&[CommandResult {
            proposal: ProposalId(9),
            accepted: true,
            reason: None,
        }]);
        let mut s = snapshot(17);
        s.own_ground_motion
            .get_mut(&UnitId(1))
            .unwrap()
            .braking_only = false;
        t.observe(&mut s);
        assert_eq!(
            bound(&s),
            DriveSpeedInterval {
                lower: -1.,
                upper: 1.
            }
        );
    }
    #[test]
    fn gaps_side_changes_rejection_and_acquisition_never_contract_unknown_drive() {
        for rejected in [false, true] {
            let mut t = DriveTracker::default();
            let mut s = snapshot(0);
            t.observe(&mut s);
            t.emitted(&cancel(1), Tick(0));
            t.feedback(&[CommandResult {
                proposal: ProposalId(1),
                accepted: !rejected,
                reason: None,
            }]);
            let mut s = snapshot(1);
            s.own_ground_motion
                .get_mut(&UnitId(1))
                .unwrap()
                .braking_only = false;
            t.observe(&mut s);
            assert_eq!(bound(&s).upper, 30.);
            let mut s = snapshot(10);
            t.observe(&mut s);
            assert_eq!(bound(&s).upper, 30.);
            let mut s = snapshot(11);
            s.side = 1;
            t.observe(&mut s);
            assert_eq!(bound(&s).upper, 30.);
        }
    }
}
