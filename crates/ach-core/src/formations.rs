use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub(crate) const FORMATION_DWELL_TICKS: u64 = 30;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormationState {
    pub assignment: SquadAssignment,
    pub requested: FormationMode,
    pub accepted: FormationMode,
    pub slots: BTreeMap<UnitId, u32>,
    pub slot_capacity: u32,
    pub phase: f32,
    pub clockwise: bool,
    pub mode_started: Tick,
    pub dwell_until: Tick,
    pub last_tick: Tick,
    pub return_state: Option<Box<FormationState>>,
    pub interrupt_until: Option<Tick>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormationIntent {
    pub unit: UnitId,
    pub destination: Point2,
    pub target: Option<Target>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormationOutput {
    pub intents: Vec<FormationIntent>,
    pub requested: FormationMode,
    pub accepted: FormationMode,
    pub quality: f32,
    pub blocker: Option<Blocker>,
}
#[derive(Default)]
pub struct FormationExecutor {
    pub state: Option<FormationState>,
}
pub(crate) fn formation_contact<'a>(
    assignment: &SquadAssignment,
    view: &'a ActorSnapshot,
) -> Option<&'a Contact> {
    assignment
        .target
        .and_then(|id| view.current_contacts().find(|c| c.id == id))
        .or_else(|| {
            view.current_contacts().min_by(|a, b| {
                a.position
                    .distance(assignment.anchor)
                    .total_cmp(&b.position.distance(assignment.anchor))
                    .then_with(|| a.id.cmp(&b.id))
            })
        })
}
#[derive(Clone, Copy, Debug)]
pub struct SelectionResult {
    pub accepted: FormationMode,
    pub changed: bool,
}
impl FormationExecutor {
    pub(crate) fn assignment_resets(&self, a: &SquadAssignment) -> bool {
        self.state.as_ref().is_none_or(|s| {
            s.assignment.anchor != a.anchor
                || s.assignment.region != a.region
                || s.assignment.target != a.target
                || s.assignment.preset_revision != a.preset_revision
                || s.assignment.kind != a.kind
        })
    }

    pub fn select(
        &mut self,
        mode: FormationMode,
        a: &SquadAssignment,
        roster: &[UnitId],
        now: Tick,
    ) -> SelectionResult {
        let reset = self.assignment_resets(a);
        if reset {
            self.state = Some(FormationState {
                assignment: a.clone(),
                requested: mode,
                accepted: mode,
                slots: BTreeMap::new(),
                slot_capacity: roster.len().max(1) as u32,
                phase: 0.0,
                clockwise: a.squad.0.is_multiple_of(2),
                mode_started: now,
                dwell_until: Tick(now.0.saturating_add(FORMATION_DWELL_TICKS)),
                last_tick: now,
                return_state: None,
                interrupt_until: None,
            });
        }
        let s = self.state.as_mut().expect("initialized");
        let changed = s.return_state.is_none() && s.accepted != mode && now >= s.dwell_until;
        if changed {
            s.accepted = mode;
            s.mode_started = now;
            s.dwell_until = Tick(now.0.saturating_add(FORMATION_DWELL_TICKS));
            s.phase = 0.0;
        }
        s.assignment = a.clone();
        s.requested = mode;
        s.slots.retain(|id, _| roster.contains(id));
        let mut ids = roster.to_vec();
        ids.sort();
        for id in ids {
            if !s.slots.contains_key(&id) {
                let mut slot = 0;
                while s.slots.values().any(|v| *v == slot) {
                    slot += 1;
                }
                s.slots.insert(id, slot);
                s.slot_capacity = s.slot_capacity.max(slot + 1);
            }
        }
        // Recovery inherits accepted assignment revisions and roster changes.
        if let Some(saved) = s.return_state.as_mut() {
            saved.assignment = a.clone();
            saved.slots = s.slots.clone();
            saved.slot_capacity = s.slot_capacity;
        }
        SelectionResult {
            accepted: s.accepted,
            changed: reset || changed,
        }
    }
    pub fn interrupt(&mut self, mode: FormationMode, now: Tick, until: Tick) {
        if let Some(s) = self.state.as_mut()
            && s.assignment.may_retreat
            && s.return_state.is_none()
            && until > now
        {
            let old = s.clone();
            s.accepted = mode;
            s.mode_started = now;
            s.return_state = Some(Box::new(old));
            s.interrupt_until = Some(until);
        }
    }
    pub fn execute(&mut self, view: &ActorSnapshot) -> FormationOutput {
        let Some(mut s) = self.state.take() else {
            return FormationOutput {
                intents: vec![],
                requested: FormationMode::Hold,
                accepted: FormationMode::Hold,
                quality: 1.0,
                blocker: None,
            };
        };
        if s.interrupt_until.is_some_and(|until| view.tick >= until)
            && let Some(saved) = s.return_state.take()
        {
            s = *saved;
            s.last_tick = view.tick;
        }
        let dt = view.tick.0.saturating_sub(s.last_tick.0) as f32 / 30.0;
        s.last_tick = view.tick;
        if s.accepted == FormationMode::Orbit {
            s.phase = (s.phase + dt * 0.7 * if s.clockwise { 1.0 } else { -1.0 })
                .rem_euclid(std::f32::consts::TAU);
        }
        let contact = formation_contact(&s.assignment, view);
        let mut intents = vec![];
        let mut in_slot = 0;
        // MiniBAR accepts half-open map coordinates, but tactical movers need
        // room for their footprint and route-cell quantization. Stay 32 units
        // inside the map when that remains within the assignment authority.
        let inset = 32.0_f32.min(view.map_size.x.min(view.map_size.z) * 0.25);
        let map_min = Point2::new(inset, inset);
        let map_max = Point2::new(view.map_size.x - inset, view.map_size.z - inset);
        // Last-resort fallback stays in the engine's half-open map even when
        // a tiny/edge-hugging authority region has no 32-unit inset overlap.
        let map_max_exclusive = Point2::new(
            view.map_size.x.next_down().max(0.0),
            view.map_size.z.next_down().max(0.0),
        );
        let mut no_route = false;
        for (&id, &slot) in &s.slots {
            let Some(u) = view.own(id).filter(|u| u.active) else {
                continue;
            };
            let offset = Point2::new((slot % 3) as f32 * 32.0, (slot / 3) as f32 * 32.0);
            let anchor = Point2::new(
                s.assignment.anchor.x + offset.x,
                s.assignment.anchor.z + offset.z,
            );
            let goal = if s.assignment.kind == MissionKind::Withdraw {
                s.assignment.rally
            } else if let Some(c) = contact {
                match s.accepted {
                    FormationMode::Hold => anchor,
                    FormationMode::Charge => c.position.toward(u.position, u.range * 0.65),
                    FormationMode::Kite => {
                        c.position.toward(u.position, (u.range * 0.85).max(24.0))
                    }
                    FormationMode::Orbit | FormationMode::Encircle => {
                        let phase = std::f32::consts::TAU * slot as f32 / s.slot_capacity as f32
                            + if s.accepted == FormationMode::Orbit {
                                s.phase
                            } else {
                                0.0
                            };
                        let radius = (u.range * 0.70).max(32.0);
                        Point2::new(
                            c.position.x + phase.cos() * radius,
                            c.position.z + phase.sin() * radius,
                        )
                    }
                }
            } else {
                anchor
            };
            // The qualified synthetic MiniBAR mover does not brake before a
            // waypoint. Its 50-unit/s, 360-degree/s turn has diameter ~16;
            // reserve another routing cell (16) for waypoint quantization.
            // Other mover/terrain profiles need separate path qualification.
            let guarded = Region {
                center: s.assignment.region.center,
                radius: (s.assignment.region.radius - 32.0).max(0.0),
            };
            let inset_candidate = Point2::new(
                guarded.constrain(goal).x.clamp(map_min.x, map_max.x),
                guarded.constrain(goal).z.clamp(map_min.z, map_max.z),
            );
            let destination = if guarded.contains(inset_candidate) {
                inset_candidate
            } else {
                no_route = true;
                if s.assignment.region.contains(u.position)
                    && u.position.finite()
                    && u.position.x >= 0.0
                    && u.position.z >= 0.0
                    && u.position.x < view.map_size.x
                    && u.position.z < view.map_size.z
                {
                    // There is no legal inset waypoint. Preserve the current
                    // authorized location and expose the navigation blocker.
                    u.position
                } else {
                    let boundary = s.assignment.region.constrain(goal).clamp(map_max_exclusive);
                    if s.assignment.region.contains(boundary) {
                        boundary
                    } else {
                        // No move can satisfy both the map and mission
                        // authority. Do not issue an out-of-region fallback.
                        continue;
                    }
                }
            };
            if u.position.distance(destination) <= 8.0 {
                in_slot += 1;
            }
            intents.push(FormationIntent {
                unit: id,
                destination,
                target: contact.map(|c| Target::Entity { unit: c.id }),
            });
        }
        let quality = if intents.is_empty() {
            0.0
        } else {
            in_slot as f32 / intents.len() as f32
        };
        let out = FormationOutput {
            intents,
            requested: s.requested,
            accepted: s.accepted,
            quality,
            blocker: if no_route {
                Some(Blocker::NoRoute)
            } else if quality < 0.5 {
                Some(Blocker::ExecutionDrift)
            } else {
                None
            },
        };
        self.state = Some(s);
        out
    }
}
