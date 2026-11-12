//! Versioned actor policy: legal contacts and optional public-terrain itineraries.
use super::config::{Config, Mission};
use super::itinerary::RaidItinerary;
use super::navigation::PublicTerrainRoutes;
use minibar::strategy::{ObservationVisibility, StrategyEntityKind};
use minibar::{CompiledMap, EntityId, OrderMode, QueuedAction, StrategyAction, Vec2, World};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub struct AttackController {
    enhanced: bool,
    campaign: bool,
    routes: Option<PublicTerrainRoutes>,
    itineraries: BTreeMap<EntityId, RaidItinerary>,
    goals: BTreeMap<EntityId, Option<Vec2>>,
    last_moves: BTreeMap<EntityId, Vec2>,
    last_targets: BTreeMap<EntityId, Option<EntityId>>,
    stopped: BTreeSet<EntityId>,
    route_errors: BTreeSet<String>,
    sequence: u64,
}

pub fn renew_route(has_order: bool, waypoints: usize, distance: f32, radius: f32) -> bool {
    !has_order || (waypoints == 0 && distance > radius + 8.0)
}

pub fn local_destination(position: Vec2, waypoint: Vec2) -> Vec2 {
    let segment = waypoint - position;
    let distance = segment.length();
    if distance <= 8.0 {
        waypoint
    } else {
        position + segment * (8.0 / distance)
    }
}

fn campaign_destination(position: Vec2, waypoint: Vec2) -> Vec2 {
    let segment = waypoint - position;
    let distance = segment.length();
    if distance <= 64.0 {
        waypoint
    } else {
        position + segment * (64.0 / distance)
    }
}

fn keep_campaign_destination(
    old_goal: Option<Vec2>,
    goal: Option<Vec2>,
    target: Option<Vec2>,
    position: Vec2,
    has_route: bool,
) -> bool {
    goal.is_some()
        && old_goal == goal
        && has_route
        && target.is_some_and(|target| position.distance_squared(target) > 8.0 * 8.0)
}

pub fn should_refresh_fire(
    enhanced: bool,
    desired: Option<EntityId>,
    cached: Option<Option<EntityId>>,
    actual: Option<EntityId>,
) -> bool {
    if enhanced {
        actual != desired
    } else {
        cached != Some(desired)
    }
}


impl AttackController {
    pub fn new(c: &Config, map: Arc<CompiledMap>, attackers: &[EntityId]) -> Self {
        let first = Vec2::new(c.attack_goal[0], c.attack_goal[1]);
        let mut itineraries = BTreeMap::new();
        if c.enhanced_attacker && matches!(c.mission, Mission::ProtectExtractors) {
            let sites: Vec<_> = c
                .protected_nodes
                .iter()
                .filter_map(|&index| map.metal_nodes.get(index))
                .map(|node| Vec2::new(node.x, node.z))
                .collect();
            for &id in attackers {
                itineraries.insert(
                    id,
                    RaidItinerary::new(sites.clone(), first, c.extractor_definition.clone()),
                );
            }
        }
        let goals = attackers
            .iter()
            .map(|&id| {
                let goal = itineraries
                    .get(&id)
                    .map_or(Some(first), RaidItinerary::goal);
                (id, goal)
            })
            .collect();
        Self {
            enhanced: c.enhanced_attacker,
            campaign: c.campaign_attacker,
            routes: c.enhanced_attacker.then(|| PublicTerrainRoutes::new(map)),
            itineraries,
            goals,
            last_moves: BTreeMap::new(),
            last_targets: BTreeMap::new(),
            stopped: BTreeSet::new(),
            route_errors: BTreeSet::new(),
            sequence: 0,
        }
    }

    pub fn update(
        &mut self,
        w: &mut World,
        c: &Config,
        attackers: &[EntityId],
    ) -> Result<(), String> {
        let observation = w.observation(1).map_err(|error| error.to_string())?;
        // Drain this side's legally witnessed events once, then share the same
        // evidence with every actor. The legacy policy never consumes this queue.
        let deaths = if self.enhanced {
            w.take_witnessed_destructions(1)
        } else {
            Vec::new()
        };
        for &id in attackers {
            let Some(entity) = w.entities.get(id) else {
                continue;
            };
            if entity.owner != 1 || !entity.is_active() {
                continue;
            }
            let position = entity.position;
            let definition = w
                .catalog
                .get(entity.definition)
                .ok_or_else(|| format!("missing own attacker definition {}", id.to_raw()))?;
            let radius = definition.movement.radius;
            let range = definition
                .weapons
                .iter()
                .map(|weapon| weapon.range)
                .fold(0.0_f32, f32::max);
            let goal = if let Some(itinerary) = self.itineraries.get_mut(&id) {
                itinerary.observe(w.tick, position, range, &observation, &deaths);
                itinerary.goal()
            } else {
                Some(Vec2::new(c.attack_goal[0], c.attack_goal[1]))
            };
            let old_goal = self.goals.insert(id, goal).flatten();
            let target = observation
                .entities
                .iter()
                .filter(|contact| {
                    contact.side != observation.side
                        && contact.visibility == ObservationVisibility::LineOfSight
                        && matches!(
                            contact.kind,
                            StrategyEntityKind::Structure
                                | StrategyEntityKind::Wall
                                | StrategyEntityKind::Factory
                        )
                })
                .min_by(|a, b| {
                    position
                        .distance_squared(a.position)
                        .total_cmp(&position.distance_squared(b.position))
                        .then_with(|| a.id.cmp(&b.id))
                })
                .map(|contact| contact.id);
            let keep_destination = self.campaign
                && keep_campaign_destination(
                    old_goal,
                    goal,
                    self.last_moves.get(&id).copied(),
                    position,
                    !w.planned_route(id).is_empty(),
                );
            let destination = if keep_destination {
                None
            } else if let Some(goal) = goal {
                if let Some(routes) = &mut self.routes {
                    match routes.destination(id.to_raw(), definition, position, goal) {
                        Ok(destination) => Some(if self.campaign {
                            campaign_destination(position, destination)
                        } else {
                            local_destination(position, destination)
                        }),
                        Err(error) => {
                            self.route_errors
                                .insert(format!("attacker {}: {error}", id.to_raw()));
                            continue;
                        }
                    }
                } else {
                    Some(goal)
                }
            } else if self.stopped.insert(id) {
                // A single replacing move clears the old route after completion.
                Some(position)
            } else {
                None
            };
            if let Some(destination) = destination {
                let changed = self
                    .last_moves
                    .get(&id)
                    .is_some_and(|previous| previous.distance_squared(destination) > 0.01 * 0.01);
                if changed
                    || renew_route(
                        self.last_moves.contains_key(&id),
                        w.planned_route(id).len(),
                        position.distance(destination),
                        radius,
                    )
                    || goal.is_none()
                {
                    self.sequence += 1;
                    w.enqueue_action(QueuedAction {
                        side: 1,
                        sequence: self.sequence,
                        apply_at_tick: w.tick,
                        action: StrategyAction::Move {
                            entities: vec![id],
                            destination,
                            mode: OrderMode::Replace,
                        },
                    });
                    self.last_moves.insert(id, destination);
                }
            }
            if should_refresh_fire(
                self.enhanced,
                target,
                self.last_targets.get(&id).copied(),
                w.fire_target(id),
            ) {
                self.sequence += 1;
                w.enqueue_action(QueuedAction {
                    side: 1,
                    sequence: self.sequence,
                    apply_at_tick: w.tick,
                    action: StrategyAction::SetFireTarget {
                        entities: vec![id],
                        target,
                    },
                });
                self.last_targets.insert(id, target);
            }
        }
        Ok(())
    }

    pub fn goal(&self, id: EntityId) -> Option<Vec2> {
        self.goals.get(&id).copied().flatten()
    }

    pub fn transit_required(&self, id: EntityId, position: Vec2, range: f32) -> bool {
        self.itineraries
            .get(&id)
            .map_or(self.goal(id).is_some(), |itinerary| {
                itinerary.transit_required(position, range)
            })
    }

    pub fn errors(&self) -> Vec<String> {
        self.route_errors.iter().cloned().collect()
    }
}

#[cfg(test)]
mod controller_tests {
    use super::*;

    #[test]
    fn local_steering_is_at_most_eight_elmos_along_the_safe_segment() {
        let start = Vec2::new(12.0, 20.0);
        let destination = local_destination(start, Vec2::new(42.0, 60.0));
        assert!((destination.x - 16.8).abs() < 0.0001);
        assert!((destination.z - 26.4).abs() < 0.0001);
        assert!((start.distance(destination) - 8.0).abs() < 0.0001);
    }

    #[test]
    fn local_steering_never_overshoots_close_or_coincident_waypoints() {
        let start = Vec2::new(12.0, 20.0);
        assert_eq!(
            local_destination(start, Vec2::new(15.0, 24.0)),
            Vec2::new(15.0, 24.0)
        );
        assert_eq!(local_destination(start, start), start);
    }

    #[test]
    fn campaign_destination_is_stable_until_near_arrival_or_route_change() {
        let target = Vec2::new(64.0, 0.0);
        let goal = Some(Vec2::new(1000.0, 0.0));
        for x in [0.0, 8.0, 16.0, 48.0] {
            assert!(keep_campaign_destination(
                goal,
                goal,
                Some(target),
                Vec2::new(x, 0.0),
                true
            ));
        }
        assert!(!keep_campaign_destination(
            goal,
            goal,
            Some(target),
            Vec2::new(56.0, 0.0),
            true
        ));
        assert!(!keep_campaign_destination(
            goal,
            goal,
            Some(target),
            Vec2::new(0.0, 0.0),
            false
        ));
        assert!(!keep_campaign_destination(
            None,
            goal,
            Some(target),
            Vec2::new(0.0, 0.0),
            true
        ));
    }

    #[test]
    fn campaign_lookahead_is_on_the_validated_leg_and_never_cuts_a_turn() {
        let start = Vec2::new(10.0, 20.0);
        let turn = Vec2::new(10.0, 52.0);
        assert_eq!(campaign_destination(start, turn), turn);
        assert_eq!(
            campaign_destination(start, Vec2::new(110.0, 20.0)),
            Vec2::new(74.0, 20.0)
        );
    }

    #[test]
    fn enhanced_fire_preference_restores_a_native_cleared_target() {
        let target = Some(EntityId::new(7, 0));
        assert!(should_refresh_fire(true, target, Some(target), None));
        assert!(!should_refresh_fire(true, target, None, target));
        assert!(should_refresh_fire(true, None, Some(None), target));
    }

    #[test]
    fn legacy_fire_preference_preserves_cached_request_protocol() {
        let target = Some(EntityId::new(7, 0));
        assert!(!should_refresh_fire(false, target, Some(target), None));
        assert!(should_refresh_fire(false, target, None, target));
        assert!(should_refresh_fire(false, None, None, None));
    }
}
