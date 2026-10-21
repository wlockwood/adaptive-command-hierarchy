//! Stable platoon-wide firing and waiting stations from legal observations.
use crate::formation_slots::{SlotRequest, allocate_slots};
use crate::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct CombatPositioner {
    stations: BTreeMap<UnitId, Station>,
    mission: Option<MissionKey>,
    focus: Option<UnitId>,
    flanks: BTreeMap<UnitId, (f32, usize)>,
}
struct Station {
    point: Point2,
    requested: Point2,
    stopped: bool,
    owner: ControllerId,
    epoch: u64,
}
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PositioningReport {
    pub phase: &'static str,
    pub focus: Option<UnitId>,
    pub minimum_spacing: f32,
    pub enemy_to_own_power: Option<f32>,
    pub blocked_units: Vec<UnitId>,
    pub objective_conflict: Option<&'static str>,
    pub stations: Vec<(UnitId, Point2)>,
    pub travel_waypoints: Vec<(UnitId, Point2)>,
}
impl CombatPositioner {
    pub(crate) fn process(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        mut proposals: Vec<CommandProposal>,
        terminal: bool,
        engagement_units: &BTreeSet<UnitId>,
        held_units: &BTreeSet<UnitId>,
    ) -> (Vec<CommandProposal>, Option<PositioningReport>) {
        if !order.deviations.contains(&PermittedDeviation::Reposition) {
            self.stations.clear();
            return (proposals, None);
        }
        if self.mission != Some(order.key()) {
            self.stations.clear();
            self.flanks.clear();
            self.focus = None;
            self.mission = Some(order.key());
        }
        let movers: Vec<_> = proposals
            .iter()
            .filter_map(|p| match p.command {
                CoreCommand::CombatIntent {
                    unit,
                    destination: Some(goal),
                    ..
                } if goal.finite() => snapshot
                    .own(unit)
                    .filter(|u| u.active && u.health > 0.0)
                    .map(|u| (u, goal, p)),
                _ => None,
            })
            .collect();
        if movers.is_empty() {
            return (proposals, None);
        }
        self.stations
            .retain(|id, _| movers.iter().any(|(u, _, _)| u.id == *id));
        self.flanks
            .retain(|id, _| movers.iter().any(|(u, _, _)| u.id == *id));
        let mut xs: Vec<_> = movers.iter().map(|(u, _, _)| u.position.x).collect();
        let mut zs: Vec<_> = movers.iter().map(|(u, _, _)| u.position.z).collect();
        xs.sort_by(f32::total_cmp);
        zs.sort_by(f32::total_cmp);
        let center = Point2::new(xs[xs.len() / 2], zs[zs.len() / 2]);
        let longest = movers.iter().map(|(u, _, _)| u.range).fold(0.0, f32::max);
        let main: Vec<_> = movers
            .iter()
            .filter(|(u, _, _)| {
                engagement_units.contains(&u.id)
                    && u.position.distance(center) <= longest.max(320.0)
            })
            .collect();
        let allowed = !terminal
            && matches!(
                order.kind,
                MissionKind::Raid | MissionKind::Defend | MissionKind::Hold | MissionKind::Delay
            )
            && order
                .deviations
                .contains(&PermittedDeviation::ChangeFormation)
            && snapshot.tick < order.deadline.min(order.expires)
            && order.deviations.contains(&PermittedDeviation::Reposition);
        let eligible = |c: &&Contact| {
            c.position_error <= 64.0
                && order.region.contains(c.position)
                && snapshot
                    .profile_for_contact(c)
                    .is_some_and(|p| p.role == UnitRole::Combat && p.range > 0.0 && p.damage > 0.0)
        };
        let exchanging = |c: &&Contact| {
            main.iter().any(|(u, _, _)| {
                u.position.distance(c.position)
                    <= u.range
                        .max(snapshot.profile_for_contact(c).map_or(0.0, |p| p.range))
                        + 48.0
            })
        };
        let focus = if allowed {
            self.focus
                .and_then(|id| snapshot.current_contacts().find(|c| c.id == id))
                .filter(|c| eligible(c) && exchanging(c))
                .or_else(|| {
                    snapshot
                        .current_contacts()
                        .filter(eligible)
                        .filter(exchanging)
                        .min_by(|a, b| {
                            a.position
                                .distance(center)
                                .total_cmp(&b.position.distance(center))
                                .then_with(|| a.id.cmp(&b.id))
                        })
                })
                .or_else(|| {
                    order.target.and_then(|id| {
                        snapshot.current_contacts().find(|c| {
                            c.id == id
                                && c.position_error <= 64.0
                                && order.region.contains(c.position)
                                && exchanging(c)
                        })
                    })
                })
        } else {
            None
        };
        if self.focus != focus.map(|c| c.id) {
            self.focus = focus.map(|c| c.id);
            self.flanks.clear();
        }
        let own_power: f32 = movers
            .iter()
            .filter(|(u, _, _)| engagement_units.contains(&u.id))
            .map(|(u, _, _)| {
                snapshot
                    .profiles
                    .get(&u.definition)
                    .map_or(0.0, |p| (u.health * p.combat.nominal_dps).sqrt())
            })
            .sum();
        let enemy_power: f32 = focus.map_or(0.0, |focus| {
            snapshot
                .current_contacts()
                .filter(|c| c.position.distance(focus.position) <= longest.max(600.0))
                .filter_map(|c| {
                    snapshot
                        .profile_for_contact(c)
                        .filter(|p| p.role == UnitRole::Combat)
                        .map(|p| {
                            (p.health * c.health_fraction.unwrap_or(1.0) * p.combat.nominal_dps)
                                .sqrt()
                        })
                })
                .sum()
        });
        let ratio = (own_power > 0.0).then_some(enemy_power / own_power.max(0.001));
        let superior = ratio.is_some_and(|r| r > 2.0);
        let mut spacing = snapshot
            .current_contacts()
            .filter_map(|c| snapshot.profile_for_contact(c))
            .map(|p| p.combat.splash_radius * 2.0 + 36.0)
            .fold(96.0, f32::max)
            .min(192.0);
        // Never shrink already reserved stations on a small change in observations.
        if !spacing.is_finite() {
            spacing = 96.0;
        }
        let axis = focus.map_or((1.0, 0.0), |f| direction(f.position, order.rally));
        let mut requests = Vec::new();
        let mut requested = BTreeMap::new();
        for (u, raw, p) in &movers {
            let facts = snapshot.profiles.get(&u.definition).map(|p| &p.combat);
            let radius = facts.map_or(16.0, |p| p.radius.max(8.0));
            let mut preferred = *raw;
            let mut minimum_firing_distance = 0.0;
            let mut exclusion_zones = Vec::new();
            if focus.is_none() || !engagement_units.contains(&u.id) || held_units.contains(&u.id) {
                exclusion_zones = snapshot
                    .current_contacts()
                    .filter_map(|c| {
                        snapshot
                            .profile_for_contact(c)
                            .filter(|p| p.role == UnitRole::Combat && p.range > 0.0)
                            .map(|p| {
                                (
                                    c.position,
                                    (f64::from(p.range + 48.0).min(
                                        crate::formation_slots::segment_distance(
                                            u.position, *raw, c.position,
                                        ),
                                    ) as f32
                                        - 1.0)
                                        .max(0.0),
                                )
                            })
                    })
                    .collect();
            }
            let movement_limit = if order.kind == MissionKind::Withdraw && !terminal {
                match order.success {
                    SuccessCondition::Reach { region }
                        if raw.distance(region.center) <= region.radius + 12.0 =>
                    {
                        Some((region.center, region.radius))
                    }
                    _ => None,
                }
            } else if order.kind == MissionKind::Defend {
                order
                    .target
                    .and_then(|id| snapshot.own(id))
                    .map(|asset| (asset.position, 256.0))
            } else {
                None
            };
            let mut firing_limit = None;
            if let Some(f) =
                focus.filter(|_| engagement_units.contains(&u.id) && !held_units.contains(&u.id))
            {
                let distance = u.position.distance(f.position);
                let front_limited = facts.is_some_and(|p| p.front_limited);
                if superior {
                    // Every visible member of the stronger line is a hard exclusion,
                    // including when the preferred screen lies outside map/authority bounds.
                    exclusion_zones = snapshot
                        .current_contacts()
                        .filter(|c| c.position.distance(f.position) <= longest.max(600.0))
                        .filter_map(|c| {
                            snapshot
                                .profile_for_contact(c)
                                .filter(|p| p.role == UnitRole::Combat && p.range > 0.0)
                                .map(|p| (c.position, p.range * 1.08 + radius))
                        })
                        .collect();
                    // Form a separated screen on our side of a clearly stronger line.
                    let enemy_range = snapshot.profile_for_contact(f).map_or(longest, |p| p.range);
                    let stand = enemy_range.max(u.range) * 1.08 + radius;
                    let (side, ordinal) = self.flank(u.id);
                    let offset = (ordinal as f32 + 0.5) * spacing * side;
                    preferred = Point2::new(
                        f.position.x + axis.0 * stand - axis.1 * offset,
                        f.position.z + axis.1 * stand + axis.0 * offset,
                    );
                } else if front_limited && distance >= u.range * 0.55 && distance <= u.range * 0.94
                {
                    // Keep a useful artillery firing position instead of ordering a reverse.
                    preferred = self
                        .stations
                        .get(&u.id)
                        .filter(|old| old.point.distance(u.position) <= 24.0)
                        .map_or(u.position, |old| old.point);
                    firing_limit = Some((f.position, u.range * 0.98));
                } else if u.range > 0.0 {
                    let (side, ordinal) = self.flank(u.id);
                    let angle = if front_limited {
                        side * (10.0 + ordinal as f32 * 12.0).min(35.0)
                    } else {
                        side * (35.0 + ordinal as f32 * 30.0).min(110.0)
                    }
                    .to_radians();
                    let (sin, cos) = angle.sin_cos();
                    minimum_firing_distance = u.range * 0.75;
                    let reach = (u.range * 0.82).max(radius + 24.0);
                    preferred = Point2::new(
                        f.position.x + (axis.0 * cos - axis.1 * sin) * reach,
                        f.position.z + (axis.0 * sin + axis.1 * cos) * reach,
                    );
                    firing_limit = Some((f.position, u.range * 0.98));
                }
            }
            requested.insert(u.id, preferred);
            if let Some(old) = self.stations.get(&u.id).filter(|old| {
                old.owner == p.owner
                    && old.epoch == p.epoch
                    && old.requested.distance(preferred) < 12.0
                    && firing_limit.is_none_or(|(f, r)| {
                        old.point.distance(f) <= r
                            && old.point.distance(f) >= minimum_firing_distance
                    })
                    && exclusion_zones
                        .iter()
                        .all(|(c, d)| old.point.distance(*c) >= *d)
            }) {
                preferred = old.point;
            }
            requests.push(SlotRequest {
                unit: u.id,
                preferred,
                radius,
                boundary_margin: radius.max(32.0),
                firing_limit,
                minimum_firing_distance,
                exclusion_zones,
                movement_limit,
                path_start: Some(u.position),
                fixed: false,
                forward_limit: held_units
                    .contains(&u.id)
                    .then_some((u.position, order.region.center)),
            });
        }
        // Cancels from navigation/arrival are stationary reservations. Never
        // allocate another unit into a latched survivor or a paced wait.
        for u in snapshot
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.0 && !requests.iter().any(|r| r.unit == u.id))
            .collect::<Vec<_>>()
        {
            let radius = snapshot
                .profiles
                .get(&u.definition)
                .map_or(16.0, |p| p.combat.radius.max(8.0));
            requests.push(SlotRequest {
                unit: u.id,
                preferred: u.position,
                radius,
                boundary_margin: radius.max(32.0),
                firing_limit: None,
                minimum_firing_distance: 0.0,
                exclusion_zones: vec![],
                movement_limit: None,
                path_start: None,
                fixed: true,
                forward_limit: None,
            });
        }
        let allocation = allocate_slots(&requests, order.region, snapshot.map_size, spacing);
        let travel_requests: Vec<_> = requests
            .iter()
            .filter_map(|r| {
                snapshot
                    .own(r.unit)
                    .map(|unit| crate::travel_separation::TravelRequest {
                        unit,
                        goal: allocation.positions.get(&r.unit).copied(),
                        radius: r.radius,
                        fixed: r.fixed
                            || held_units.contains(&r.unit)
                            || allocation
                                .positions
                                .get(&r.unit)
                                .is_none_or(|p| unit.position.distance(*p) <= 8.0),
                        exclusion_zones: &r.exclusion_zones,
                    })
            })
            .collect();
        let mut travel_waypoints = if focus.is_none() && !terminal {
            crate::travel_separation::steer_travel(
                &travel_requests,
                order.region,
                snapshot.map_size,
                spacing,
            )
        } else {
            BTreeMap::new()
        };
        // Extend the same avoidance bearing beyond its prediction horizon so
        // native braking does not treat every local adjustment as a final stop.
        travel_waypoints.retain(|id, point| {
            let r = requests
                .iter()
                .find(|r| r.unit == *id)
                .expect("travel request");
            let u = snapshot.own(*id).expect("own travel unit");
            let valid = |p: Point2| {
                order.region.contains(p)
                    && p.x >= r.radius
                    && p.z >= r.radius
                    && p.x <= snapshot.map_size.x - r.radius
                    && p.z <= snapshot.map_size.z - r.radius
                    && r.movement_limit.is_none_or(|(c, d)| p.distance(c) <= d)
                    && r.forward_limit.is_none_or(|(a, b)| {
                        (p.x - a.x) * (b.x - a.x) + (p.z - a.z) * (b.z - a.z) <= 0.001
                    })
                    && r.exclusion_zones.iter().all(|(c, d)| {
                        crate::formation_slots::segment_distance(u.position, p, *c) + 0.001
                            >= f64::from(*d).min(f64::from(u.position.distance(*c)))
                    })
            };
            let distance = u.position.distance(*point);
            if let Some(goal) = allocation.positions.get(id) {
                let length = (u.speed * 3.0 + spacing).min(u.position.distance(*goal));
                if length > distance && distance > 0.0 {
                    let extended = Point2::new(
                        u.position.x + (point.x - u.position.x) * length / distance,
                        u.position.z + (point.z - u.position.z) * length / distance,
                    );
                    if valid(extended) {
                        *point = extended;
                    }
                }
            }
            valid(*point)
        });
        let report = PositioningReport {
            phase: if superior {
                "screen_superior"
            } else if focus.is_some() {
                "surround"
            } else {
                "formation"
            },
            focus: focus.map(|c| c.id),
            travel_waypoints: travel_waypoints.iter().map(|(&id, &p)| (id, p)).collect(),
            minimum_spacing: spacing,
            enemy_to_own_power: ratio,
            blocked_units: allocation.unplaced.clone(),
            objective_conflict: match order.success {
                SuccessCondition::Reach { region }
                    if !terminal && movers.len() > 1 && region.radius * 2.0 < spacing =>
                {
                    Some("arrival_area_smaller_than_required_pair_spacing")
                }
                _ => None,
            },
            stations: allocation
                .positions
                .iter()
                .map(|(&id, &point)| (id, point))
                .collect(),
        };
        for p in &mut proposals {
            let CoreCommand::CombatIntent {
                unit,
                destination: Some(_),
                ..
            } = p.command
            else {
                continue;
            };
            let Some(u) = snapshot.own(unit).filter(|u| u.active) else {
                continue;
            };
            let Some(&point) = allocation.positions.get(&unit) else {
                p.command = CoreCommand::CancelOrders { unit };
                self.stations.remove(&unit);
                continue;
            };
            let previous = self.stations.get(&unit).filter(|old| {
                old.owner == p.owner && old.epoch == p.epoch && old.point.distance(point) < 12.0
            });
            let requested = previous.map_or(requested[&unit], |old| old.requested);
            let stopped = u.position.distance(point) <= 8.0
                || previous.is_some_and(|old| old.stopped && u.position.distance(point) <= 20.0);
            self.stations.insert(
                unit,
                Station {
                    point,
                    requested,
                    stopped,
                    owner: p.owner,
                    epoch: p.epoch,
                },
            );
            if stopped {
                p.command = CoreCommand::CancelOrders { unit };
            } else if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
                *destination = Some(travel_waypoints.get(&unit).copied().unwrap_or(point));
            }
        }
        (proposals, Some(report))
    }
    fn flank(&mut self, id: UnitId) -> (f32, usize) {
        if let Some(&slot) = self.flanks.get(&id) {
            return slot;
        }
        let left = self.flanks.values().filter(|(side, _)| *side < 0.0).count();
        let right = self.flanks.len() - left;
        let side = if left <= right { -1.0 } else { 1.0 };
        let ordinal = (0..)
            .find(|ordinal| {
                !self
                    .flanks
                    .values()
                    .any(|&(s, o)| s == side && o == *ordinal)
            })
            .expect("finite allocated slots");
        self.flanks.insert(id, (side, ordinal));
        (side, ordinal)
    }
}
fn direction(from: Point2, to: Point2) -> (f32, f32) {
    let d = from.distance(to);
    if d > 0.01 {
        ((to.x - from.x) / d, (to.z - from.z) / d)
    } else {
        (-1.0, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup(n: u64) -> (MissionOrder, ActorSnapshot, Vec<CommandProposal>) {
        let config = BotConfig {
            mission: MissionKind::Raid,
            region: Region {
                center: Point2::new(1000.0, 1000.0),
                radius: 950.0,
            },
            rally: Point2::new(200.0, 1000.0),
            ..Default::default()
        };
        let mut bot = HierarchyBot::new(config).unwrap();
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(2000.0, 2000.0));
        s.profiles.insert(
            "line".into(),
            UnitProfile {
                name: "line".into(),
                health: 500.0,
                cost: ResourceAmount::default(),
                build_time: 0.0,
                build_power: 0.0,
                speed: 50.0,
                range: 180.0,
                damage: 50.0,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 12.0,
                    nominal_dps: 50.0,
                    ..Default::default()
                },
            },
        );
        for i in 0..n {
            s.units.push(OwnUnit {
                id: UnitId(i + 1),
                definition: "line".into(),
                position: Point2::new(400.0, 800.0 + i as f32 * 80.0),
                health: 500.0,
                max_health: 500.0,
                active: true,
                role: UnitRole::Combat,
                range: 180.0,
                speed: 50.0,
            });
        }
        let output = bot.step(&s, &AdapterFeedback::default()).unwrap();
        let order = output.decision.mission.unwrap();
        let commands = (0..n)
            .map(|i| CommandProposal {
                id: ProposalId(i + 1),
                owner: ControllerId(11),
                epoch: 1,
                mission: Some(order.key()),
                valid_until: Tick(1000),
                command: CoreCommand::CombatIntent {
                    unit: UnitId(i + 1),
                    destination: Some(Point2::new(900.0, 1000.0)),
                    target: None,
                    pursuit: false,
                },
            })
            .collect();
        (order, s, commands)
    }
    fn points(commands: &[CommandProposal]) -> Vec<Point2> {
        commands
            .iter()
            .filter_map(|p| match p.command {
                CoreCommand::CombatIntent { destination, .. } => destination,
                _ => None,
            })
            .collect()
    }
    #[test]
    fn waiting_platoon_has_distinct_globally_spaced_destinations() {
        let (mut order, mut s, p) = setup(6);
        order.kind = MissionKind::Hold;
        let mut positioner = CombatPositioner::default();
        let (_, report) = positioner.process(
            &order,
            &s,
            p.clone(),
            false,
            &s.units.iter().map(|u| u.id).collect(),
            &BTreeSet::new(),
        );
        let report = report.unwrap();
        let points: Vec<_> = report.stations.iter().map(|(_, p)| *p).collect();
        assert_eq!(points.len(), 6);
        for (i, a) in points.iter().enumerate() {
            for b in &points[i + 1..] {
                assert!(a.distance(*b) >= 79.9, "{a:?} vs {b:?}");
            }
        }
        for u in &mut s.units {
            u.position = report
                .stations
                .iter()
                .find(|(id, _)| *id == u.id)
                .unwrap()
                .1;
        }
        s.tick = Tick(15);
        let (waiting, _) =
            positioner.process(&order, &s, p, false, &BTreeSet::new(), &BTreeSet::new());
        assert!(
            waiting
                .iter()
                .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
        );
    }
    #[test]
    fn near_station_kite_order_stops_and_remains_stopped() {
        let (mut order, mut s, mut p) = setup(1);
        order.kind = MissionKind::Hold;
        s.units[0].position = Point2::new(900.0, 1000.0);
        let mut positioner = CombatPositioner::default();
        let (first, _) = positioner.process(
            &order,
            &s,
            p.clone(),
            false,
            &s.units.iter().map(|u| u.id).collect(),
            &BTreeSet::new(),
        );
        assert!(matches!(first[0].command, CoreCommand::CancelOrders { .. }));
        s.tick = Tick(15);
        s.units[0].position.x += 3.0;
        if let CoreCommand::CombatIntent { destination, .. } = &mut p[0].command {
            *destination = Some(Point2::new(901.0, 1000.0));
        }
        let (second, _) = positioner.process(
            &order,
            &s,
            p,
            false,
            &s.units.iter().map(|u| u.id).collect(),
            &BTreeSet::new(),
        );
        assert!(matches!(
            second[0].command,
            CoreCommand::CancelOrders { .. }
        ));
    }
    #[test]
    fn useful_front_limited_support_station_does_not_retreat() {
        let (mut order, mut s, mut p) = setup(1);
        s.units[0].range = 710.0;
        s.units[0].position = Point2::new(470.0, 1000.0);
        let profile = s.profiles.get_mut("line").unwrap();
        profile.range = 710.0;
        profile.combat.front_limited = true;
        s.contacts.push(Contact {
            id: UnitId(99),
            position: Point2::new(1000.0, 1000.0),
            identity: Some("line".into()),
            health_fraction: Some(0.1),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        order.target = Some(UnitId(99));
        order.success = SuccessCondition::Destroy { target: UnitId(99) };
        if let CoreCommand::CombatIntent { destination, .. } = &mut p[0].command {
            *destination = Some(Point2::new(396.5, 1000.0));
        }
        let (commands, _) = CombatPositioner::default().process(
            &order,
            &s,
            p,
            false,
            &s.units.iter().map(|u| u.id).collect(),
            &BTreeSet::new(),
        );
        assert!(matches!(
            commands[0].command,
            CoreCommand::CancelOrders { .. }
        ));
    }
    #[test]
    fn comparable_enemy_is_approached_from_both_flanks_without_a_blob() {
        let (mut order, mut s, p) = setup(6);
        s.contacts.push(Contact {
            id: UnitId(99),
            position: Point2::new(1000.0, 1000.0),
            identity: Some("line".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        // At least one main member is exchanging range; detached scouts alone must not trigger this.
        for u in &mut s.units {
            u.position.x = 850.0;
        }
        order.target = Some(UnitId(99));
        order.success = SuccessCondition::Destroy { target: UnitId(99) };
        let (commands, report) = CombatPositioner::default().process(
            &order,
            &s,
            p,
            false,
            &s.units.iter().map(|u| u.id).collect(),
            &BTreeSet::new(),
        );
        let points = points(&commands);
        assert_eq!(points.len(), 6);
        assert!(points.iter().any(|p| p.z < 900.0));
        assert!(points.iter().any(|p| p.z > 1100.0));
        assert!(
            points
                .iter()
                .all(|p| p.distance(Point2::new(1000.0, 1000.0)) <= 180.0)
        );
        assert_eq!(report.unwrap().phase, "surround");
    }
    #[test]
    fn vastly_superior_wall_does_not_receive_a_charge() {
        let (mut order, mut s, p) = setup(6);
        let mut wall = s.profiles["line"].clone();
        wall.name = "wall".into();
        wall.health = 10000.0;
        wall.range = 710.0;
        wall.combat.nominal_dps = 500.0;
        s.profiles.insert("wall".into(), wall);
        for i in 0..4 {
            s.contacts.push(Contact {
                id: UnitId(90 + i),
                position: Point2::new(1000.0, 900.0 + i as f32 * 60.0),
                identity: Some("wall".into()),
                health_fraction: Some(1.0),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.0,
                position_error: 0.0,
            });
        }
        order.target = Some(UnitId(90));
        order.success = SuccessCondition::Destroy { target: UnitId(90) };
        let (commands, report) = CombatPositioner::default().process(
            &order,
            &s,
            p,
            false,
            &s.units.iter().map(|u| u.id).collect(),
            &BTreeSet::new(),
        );
        assert!(points(&commands).iter().all(|p| p.x < 800.0));
        assert_eq!(report.unwrap().phase, "screen_superior");
    }
    fn enemy(snapshot: &mut ActorSnapshot) {
        snapshot.contacts.push(Contact {
            id: UnitId(99),
            position: Point2::new(1000.0, 1000.0),
            identity: Some("line".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    #[test]
    fn casualty_does_not_reshuffle_displaced_waiting_stations() {
        let (mut order, mut s, mut proposals) = setup(6);
        order.kind = MissionKind::Hold;
        let eligible = s.units.iter().map(|u| u.id).collect();
        let mut positioner = CombatPositioner::default();
        let (_, first) = positioner.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &eligible,
            &BTreeSet::new(),
        );
        let before: BTreeMap<_, _> = first.unwrap().stations.into_iter().collect();
        for u in &mut s.units {
            u.position = before[&u.id];
        }
        s.units.remove(0);
        proposals.remove(0);
        s.tick = Tick(15);
        let (_, second) =
            positioner.process(&order, &s, proposals, false, &eligible, &BTreeSet::new());
        for (id, at) in second.unwrap().stations {
            assert_eq!(at, before[&id]);
        }
    }
    #[test]
    fn regroup_and_formation_authority_are_not_overridden_by_contact() {
        let (mut order, mut s, proposals) = setup(1);
        s.units[0].position = Point2::new(850.0, 1000.0);
        enemy(&mut s);
        let (commands, report) = CombatPositioner::default().process(
            &order,
            &s,
            proposals.clone(),
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        assert_eq!(commands, proposals);
        assert_eq!(report.unwrap().focus, None);
        order
            .deviations
            .retain(|d| *d != PermittedDeviation::ChangeFormation);
        let (commands, report) = CombatPositioner::default().process(
            &order,
            &s,
            proposals.clone(),
            false,
            &[UnitId(1)].into(),
            &BTreeSet::new(),
        );
        assert_eq!(commands, proposals);
        assert_eq!(report.unwrap().focus, None);
        order
            .deviations
            .retain(|d| *d != PermittedDeviation::Reposition);
        let (commands, report) = CombatPositioner::default().process(
            &order,
            &s,
            proposals.clone(),
            false,
            &[UnitId(1)].into(),
            &BTreeSet::new(),
        );
        assert_eq!(commands, proposals);
        assert!(report.is_none());
    }
    #[test]
    fn synchronized_wait_is_not_replaced_by_artillery_triggered_charge() {
        let (order, mut s, mut proposals) = setup(2);
        s.units[0].position = Point2::new(700.0, 1000.0);
        s.units[1].position = Point2::new(500.0, 1000.0);
        s.units[1].range = 710.0;
        enemy(&mut s);
        if let CoreCommand::CombatIntent { destination, .. } = &mut proposals[0].command {
            *destination = Some(s.units[0].position);
        }
        let eligible = [UnitId(1), UnitId(2)].into();
        let (commands, report) = CombatPositioner::default().process(
            &order,
            &s,
            proposals,
            false,
            &eligible,
            &[UnitId(1)].into(),
        );
        assert_eq!(report.unwrap().phase, "surround");
        match commands[0].command {
            CoreCommand::CancelOrders { .. } => {}
            CoreCommand::CombatIntent {
                destination: Some(p),
                ..
            } => assert!(p.x <= 700.001),
            _ => panic!("unexpected held command"),
        }
    }
    #[test]
    fn cancelled_survivor_reserves_its_space() {
        let (mut order, mut s, mut proposals) = setup(2);
        order.kind = MissionKind::Hold;
        s.units[0].position = Point2::new(900.0, 1000.0);
        proposals[0].command = CoreCommand::CancelOrders { unit: UnitId(1) };
        let (commands, _) = CombatPositioner::default().process(
            &order,
            &s,
            proposals,
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        let p = points(&commands)[0];
        assert!(p.distance(s.units[0].position) >= 79.99);
        assert!(matches!(
            commands[0].command,
            CoreCommand::CancelOrders { .. }
        ));
    }
    #[test]
    fn impossible_small_reach_reports_conflict_without_widening_goal() {
        let (mut order, s, mut proposals) = setup(2);
        order.kind = MissionKind::Withdraw;
        let region = Region {
            center: Point2::new(900.0, 1000.0),
            radius: 24.0,
        };
        order.success = SuccessCondition::Reach { region };
        for p in &mut proposals {
            if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
                *destination = Some(region.center);
            }
        }
        let (_, report) = CombatPositioner::default().process(
            &order,
            &s,
            proposals,
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        let report = report.unwrap();
        assert!(report.objective_conflict.is_some());
        assert_eq!(report.blocked_units.len(), 1);
        assert!(report.stations.iter().all(|(_, p)| region.contains(*p)));
    }
}
