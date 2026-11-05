//! Opt-in, asset-leashed defensive jobs over legal actor observations.
//! This is a movement adapter, not a replacement for native aiming or firing.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveDefenseMode {
    #[default]
    Off,
    Patrol,
}
impl ActiveDefenseMode {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DefenseJob {
    Support,
    Cover,
    Patrol,
}

#[derive(Clone, Debug)]
struct Station {
    job: DefenseJob,
    slot: usize,
    phase: usize,
    aligned: bool,
    axis: Option<f32>,
    goal: Option<Point2>,
}

/// State belongs to one active mission revision. Slots survive casualties;
/// reinforcements get new slots rather than renumbering existing defenders.
#[derive(Default)]
pub struct ActiveDefense {
    mission: Option<MissionKey>,
    stations: BTreeMap<UnitId, Station>,
    next_slot: usize,
    avenues: Vec<f32>,
    avenue_tick: Option<Tick>,
    plan_tick: Option<Tick>,
    planned: BTreeMap<UnitId, Option<Point2>>,
}

impl ActiveDefense {
    pub fn job(&self, unit: UnitId) -> Option<DefenseJob> {
        self.stations.get(&unit).map(|station| station.job)
    }
    pub fn last_station(&self, unit: UnitId) -> Option<Point2> {
        self.stations.get(&unit).and_then(|station| station.goal)
    }

    /// `assigned` must be the full explicitly assigned combat roster on every
    /// call, even when `commands` is one squad's batch. `approach_sectors` are
    /// optional parent-supplied world positions, never hidden enemy positions.
    /// With neither legal contacts nor parent sectors, fallback faces map +X.
    /// Call only for a nonterminal mission. No proposal or authority is created.
    pub fn redirect(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        assigned: &[UnitId],
        approach_sectors: &[Point2],
        mode: ActiveDefenseMode,
        mut commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        if mode.is_off() {
            return commands;
        }
        if self.mission != Some(order.key()) {
            *self = Self::default();
            self.mission = Some(order.key());
        }
        if order.kind != MissionKind::Defend
            || snapshot.tick >= order.deadline
            || !order.deviations.contains(&PermittedDeviation::Reposition)
            || order.validate(snapshot.tick).is_err()
            || snapshot.validate().is_err()
        {
            return commands;
        }
        let Some(asset) = order
            .target
            .and_then(|id| snapshot.own(id))
            .filter(|asset| asset.active && asset.health > 0.0)
        else {
            return commands;
        };
        if self.plan_tick == Some(snapshot.tick) {
            apply(order, snapshot.tick, &self.planned, &mut commands);
            return commands;
        }
        let center = asset.position;
        // The entire circle must fit the mission region and map. Never push a
        // station across a boundary just to retain a nominal formation shape.
        let leash = (order.region.radius - center.distance(order.region.center))
            .min(center.x)
            .min(center.z)
            .min(snapshot.map_size.x - center.x)
            .min(snapshot.map_size.z - center.z)
            .clamp(0.0, 256.0);
        if leash < 80.0 {
            return commands;
        }
        let roster: BTreeSet<_> = assigned
            .iter()
            .copied()
            .filter(|id| {
                snapshot.own(*id).is_some_and(|u| {
                    u.active
                        && u.health > 0.0
                        && u.role == UnitRole::Combat
                        && u.speed > 0.0
                        && u.range > 0.0
                })
            })
            .collect();
        self.stations.retain(|id, _| roster.contains(id));
        for id in &roster {
            if self.stations.contains_key(id) {
                continue;
            }
            let unit = snapshot.own(*id).expect("roster validated");
            // Declared legal physical capabilities, never definition names or
            // squad enumeration. Missing catalog facts degrade to cover.
            let job = if unit.range >= 400.0 {
                DefenseJob::Support
            } else if unit.speed >= 65.0 && unit.max_health < 1200.0 {
                DefenseJob::Patrol
            } else {
                DefenseJob::Cover
            };
            self.stations.insert(
                *id,
                Station {
                    job,
                    slot: self.next_slot,
                    phase: 0,
                    aligned: false,
                    axis: None,
                    goal: None,
                },
            );
            self.next_slot += 1;
        }
        if self
            .avenue_tick
            .is_none_or(|tick| snapshot.tick.0.saturating_sub(tick.0) >= 150)
        {
            let mut contacts: Vec<_> = snapshot
                .current_contacts()
                .filter(|c| {
                    c.age_seconds <= 3.0
                        && c.position_error <= 160.0
                        && center.distance(c.position) <= leash + 900.0
                        && center.distance(c.position) > 1.0
                })
                .collect();
            contacts.sort_by(|a, b| {
                center
                    .distance(a.position)
                    .total_cmp(&center.distance(b.position))
                    .then(a.id.cmp(&b.id))
            });
            let mut angles = Vec::new();
            for position in contacts
                .iter()
                .map(|c| c.position)
                .chain(approach_sectors.iter().copied().filter(|p| p.finite()))
            {
                let angle = (position.z - center.z).atan2(position.x - center.x);
                if angles
                    .iter()
                    .all(|previous: &f32| angular_distance(*previous, angle) > 0.7)
                {
                    angles.push(angle);
                }
                if angles.len() == 4 {
                    break;
                }
            }
            // Contact loss retains the last legal orientation rather than
            // inferring movement behind fog or constantly rotating stations.
            if !angles.is_empty() {
                self.avenues = angles;
            }
            if self.avenues.is_empty() {
                self.avenues.push(0.0);
            }
            self.avenue_tick = Some(snapshot.tick);
        }
        let spacing = roster
            .iter()
            .filter_map(|id| snapshot.own(*id))
            .filter_map(|u| snapshot.profiles.get(&u.definition))
            .map(|p| (2.0 * p.combat.radius + 20.0).max(p.combat.splash_radius + 20.0))
            .fold(70.0_f32, f32::max);
        let mut goals = BTreeMap::new();
        let mut reserved: Vec<Point2> = Vec::new();
        for (id, station) in &mut self.stations {
            let unit = snapshot.own(*id).expect("roster validated");
            let avenue = self.avenues[station.slot % self.avenues.len()];
            let offset = if station.slot.is_multiple_of(2) {
                -0.4
            } else {
                0.4
            };
            let angle = match station.job {
                DefenseJob::Patrol => {
                    avenue + station.slot as f32 * 1.2 + station.phase as f32 * 0.75
                }
                _ => avenue + offset + (station.slot / 2) as f32 * 0.65,
            };
            let radius = match station.job {
                DefenseJob::Support => leash.min(160.0),
                DefenseJob::Cover => leash.min(230.0),
                DefenseJob::Patrol => leash * 0.85,
            };
            let retained = station.goal.filter(|old| {
                station.job != DefenseJob::Patrol
                    && station
                        .axis
                        .is_some_and(|axis| angular_distance(axis, avenue) < 0.2)
                    // Generated boundary points accumulate coordinate rounding;
                    // use the same tolerance as Region::contains so an arrival
                    // transition cannot discard a still-authorized station.
                    && center.distance(*old) <= leash + 0.01
            });
            let selection = retained
                .into_iter()
                .chain((0..24).map(|sample| polar(center, angle + sample as f32 * 0.27, radius)))
                .find_map(|goal| {
                    if reserved.iter().any(|p| p.distance(goal) < spacing) {
                        return None;
                    }
                    let aligned = station.aligned
                        && !station.goal.is_some_and(|old| old.distance(goal) > 40.0);
                    let (destination, aligned) = if station.job == DefenseJob::Support {
                        support_destination(unit.position, goal, avenue, aligned, center, leash)
                    } else if station.job == DefenseJob::Cover
                        && unit.position.distance(goal) <= 18.0
                    {
                        (None, aligned)
                    } else {
                        (Some(goal), aligned)
                    };
                    let actual = destination.unwrap_or(unit.position);
                    // Reserve both the station and the issued (already bounded)
                    // waypoint. A safe final station alone does not make its rear
                    // alignment waypoint safe near another defender.
                    reserved
                        .iter()
                        .all(|p| p.distance(actual) >= spacing)
                        .then_some((goal, destination, aligned))
                });
            let Some((goal, destination, aligned)) = selection else {
                goals.insert(*id, None);
                reserved.push(unit.position);
                continue;
            };
            station.axis = Some(avenue);
            station.aligned = aligned;
            station.goal = Some(goal);
            if station.job == DefenseJob::Patrol && unit.position.distance(goal) < 24.0 {
                station.phase = (station.phase + 1) % 8;
            }
            reserved.push(goal);
            reserved.push(destination.unwrap_or(unit.position));
            goals.insert(*id, destination);
        }
        self.plan_tick = Some(snapshot.tick);
        self.planned = goals;
        apply(order, snapshot.tick, &self.planned, &mut commands);
        commands
    }
}
fn polar(center: Point2, angle: f32, radius: f32) -> Point2 {
    Point2::new(
        center.x + angle.cos() * radius,
        center.z + angle.sin() * radius,
    )
}
fn angular_distance(a: f32, b: f32) -> f32 {
    (a - b).sin().atan2((a - b).cos()).abs()
}

fn apply(
    order: &MissionOrder,
    tick: Tick,
    goals: &BTreeMap<UnitId, Option<Point2>>,
    commands: &mut [CommandProposal],
) {
    for proposal in commands {
        if proposal.mission != Some(order.key()) || proposal.valid_until <= tick {
            continue;
        }
        let id = proposal.command.unit();
        let Some(destination) = goals.get(&id).copied() else {
            continue;
        };
        if matches!(
            proposal.command,
            CoreCommand::CombatIntent { .. } | CoreCommand::CancelOrders { .. }
        ) {
            proposal.command = CoreCommand::CombatIntent {
                unit: id,
                destination,
                target: None,
                pursuit: false,
            };
        }
    }
}

fn support_destination(
    position: Point2,
    goal: Point2,
    avenue: f32,
    mut aligned: bool,
    center: Point2,
    leash: f32,
) -> (Option<Point2>, bool) {
    let raw_rear = polar(goal, avenue + std::f32::consts::PI, 48.0);
    let rear = if center.distance(raw_rear) > leash {
        center.toward(raw_rear, leash)
    } else {
        raw_rear
    };
    // Arrival and command must use exactly the same reachable waypoint.
    if !aligned && position.distance(rear) < 18.0 {
        aligned = true;
    }
    if !aligned && position.distance(goal) > 18.0 {
        (Some(rear), aligned)
    } else if position.distance(goal) > 14.0 {
        (Some(goal), aligned)
    } else {
        (None, true)
    }
}
