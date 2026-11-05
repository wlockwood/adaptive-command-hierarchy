use crate::*;
use std::collections::BTreeMap;
pub struct ExecutionContext<'a> {
    pub roster: &'a Roster,
    pub expected_owner: ControllerId,
    pub mission: Option<MissionKey>,
    pub valid_until: Tick,
    pub next_id: &'a mut u64,
}
#[derive(Default)]
pub struct UnitExecutor;
impl UnitExecutor {
    pub fn propose(
        &self,
        out: &FormationOutput,
        c: &mut ExecutionContext<'_>,
    ) -> Vec<CommandProposal> {
        out.intents
            .iter()
            .filter_map(|i| {
                let token = c.roster.token(i.unit)?;
                if token.owner != c.expected_owner {
                    return None;
                }
                *c.next_id = c.next_id.checked_add(1)?;
                Some(CommandProposal {
                    id: ProposalId(*c.next_id),
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: c.mission,
                    valid_until: c.valid_until,
                    command: CoreCommand::CombatIntent {
                        unit: i.unit,
                        destination: Some(i.destination),
                        target: None,
                        pursuit: false,
                    },
                })
            })
            .collect()
    }
}

/// Applies waypoint stopping to native proposals when the caller has enabled
/// coordinated execution. This qualifies only the synthetic mover profile used
/// in tests; other mover and terrain combinations need separate validation.
#[derive(Default)]
pub struct UnitWaypointSettler {
    settled: BTreeMap<UnitId, Point2>,
}

impl UnitWaypointSettler {
    const ARRIVAL_RADIUS: f32 = 18.0;
    const GOAL_CHANGE_RADIUS: f32 = 4.0;
    const RESUME_RADIUS: f32 = 24.0;

    /// Replaces eligible near-waypoint movement with cancellation, preserving
    /// the proposal's owner, epoch, ID, mission and expiry. `snapshot` must be
    /// the current legal own-unit observation. Callers should omit Legacy runs.
    pub fn process(
        &mut self,
        commands: Vec<CommandProposal>,
        output: &FormationOutput,
        snapshot: &ActorSnapshot,
        mission: MissionKind,
    ) -> Vec<CommandProposal> {
        self.settled
            .retain(|unit, _| snapshot.own(*unit).is_some_and(|observed| observed.active));
        let can_settle = output.accepted == FormationMode::Hold || mission == MissionKind::Withdraw;
        commands
            .into_iter()
            .map(|mut proposal| {
                let CoreCommand::CombatIntent {
                    unit,
                    destination: Some(goal),
                    ..
                } = proposal.command
                else {
                    return proposal;
                };
                let Some(intent) = output.intents.iter().find(|intent| intent.unit == unit) else {
                    return proposal;
                };
                let Some(observed) = snapshot.own(unit).filter(|unit| unit.active) else {
                    self.settled.remove(&unit);
                    return proposal;
                };
                if !can_settle
                    || !goal.finite()
                    || !intent.destination.finite()
                    || !observed.position.finite()
                {
                    self.settled.remove(&unit);
                    return proposal;
                }
                let goal = intent.destination;
                let mut resumed = false;
                if let Some(previous_goal) = self.settled.get(&unit).copied() {
                    if previous_goal.distance(goal) > Self::GOAL_CHANGE_RADIUS {
                        self.settled.remove(&unit);
                    } else if observed.position.distance(goal) > Self::RESUME_RADIUS {
                        self.settled.remove(&unit);
                        resumed = true;
                    } else {
                        proposal.command = CoreCommand::CancelOrders { unit };
                        return proposal;
                    }
                }
                if !resumed && observed.position.distance(goal) <= Self::ARRIVAL_RADIUS {
                    self.settled.insert(unit, goal);
                    proposal.command = CoreCommand::CancelOrders { unit };
                }
                proposal
            })
            .collect()
    }
}

#[cfg(test)]
mod waypoint_settler_tests {
    use super::*;

    fn snapshot(tick: u64, units: &[(u64, Point2, bool)]) -> ActorSnapshot {
        ActorSnapshot {
            schema_version: 1,
            own_kinematics: Default::default(),
            own_ground_motion: Default::default(),
            own_static_occupancy: Default::default(),
            own_route_grid:None,
            own_ground_updates:Default::default(),
            own_sight_ranges: Default::default(),
            known_terrain: None,
            own_movement_classes: Default::default(),
            known_movement_classes: Default::default(),
            known_static_blockers: None,
            tick: Tick(tick),
            side: 0,
            map_size: Point2::new(200.0, 200.0),
            resources: ResourceAmount::default(),
            units: units
                .iter()
                .map(|(id, position, active)| OwnUnit {
                    id: UnitId(*id),
                    definition: "unit".into(),
                    position: *position,
                    health: 10.0,
                    max_health: 10.0,
                    active: *active,
                    role: UnitRole::Combat,
                    range: 10.0,
                    speed: 1.0,
                })
                .collect(),
            contacts: vec![],
            profiles: Default::default(),
        }
    }

    fn proposal(id: u64, unit: u64, destination: Point2) -> CommandProposal {
        CommandProposal {
            id: ProposalId(id),
            owner: ControllerId(12),
            epoch: 7,
            mission: Some(MissionKey {
                id: MissionId(3),
                revision: 2,
            }),
            valid_until: Tick(90),
            command: CoreCommand::CombatIntent {
                unit: UnitId(unit),
                destination: Some(destination),
                target: None,
                pursuit: false,
            },
        }
    }

    fn output(unit: u64, destination: Point2, accepted: FormationMode) -> FormationOutput {
        FormationOutput {
            intents: vec![FormationIntent {
                unit: UnitId(unit),
                destination,
                target: None,
            }],
            requested: accepted,
            accepted,
            quality: 1.0,
            blocker: None,
        }
    }

    #[test]
    fn hold_and_withdraw_cancel_at_goal_and_keep_a_stationary_latch() {
        let goal = Point2::new(100.0, 100.0);
        for mission in [MissionKind::Hold, MissionKind::Withdraw] {
            let mut settler = UnitWaypointSettler::default();
            let command = proposal(51, 4, goal);
            let settled = settler.process(
                vec![command.clone()],
                &output(4, goal, FormationMode::Hold),
                &snapshot(1, &[(4, Point2::new(118.0, 100.0), true)]),
                mission,
            );
            assert!(matches!(
                settled[0].command,
                CoreCommand::CancelOrders { unit: UnitId(4) }
            ));
            assert_eq!(settled[0].id, command.id);
            assert_eq!(settled[0].owner, command.owner);
            assert_eq!(settled[0].epoch, command.epoch);
            assert_eq!(settled[0].mission, command.mission);
            assert_eq!(settled[0].valid_until, command.valid_until);

            let still_settled = settler.process(
                vec![proposal(52, 4, goal)],
                &output(4, goal, FormationMode::Hold),
                &snapshot(2, &[(4, Point2::new(120.0, 100.0), true)]),
                mission,
            );
            assert!(matches!(
                still_settled[0].command,
                CoreCommand::CancelOrders { .. }
            ));
        }
    }

    #[test]
    fn displacement_beyond_latch_radius_resumes_the_formation_proposal() {
        let goal = Point2::new(100.0, 100.0);
        let mut settler = UnitWaypointSettler::default();
        settler.process(
            vec![proposal(1, 4, goal)],
            &output(4, goal, FormationMode::Hold),
            &snapshot(1, &[(4, goal, true)]),
            MissionKind::Hold,
        );
        let resumed = settler.process(
            vec![proposal(2, 4, goal)],
            &output(4, goal, FormationMode::Hold),
            &snapshot(2, &[(4, Point2::new(126.0, 100.0), true)]),
            MissionKind::Hold,
        );
        assert!(matches!(
            resumed[0].command,
            CoreCommand::CombatIntent { .. }
        ));
    }

    #[test]
    fn goal_change_over_four_units_invalidates_settled_state() {
        let old_goal = Point2::new(100.0, 100.0);
        let new_goal = Point2::new(130.0, 100.0);
        let mut settler = UnitWaypointSettler::default();
        settler.process(
            vec![proposal(1, 4, old_goal)],
            &output(4, old_goal, FormationMode::Hold),
            &snapshot(1, &[(4, old_goal, true)]),
            MissionKind::Withdraw,
        );
        let resumed = settler.process(
            vec![proposal(2, 4, new_goal)],
            &output(4, new_goal, FormationMode::Hold),
            &snapshot(2, &[(4, old_goal, true)]),
            MissionKind::Withdraw,
        );
        assert!(matches!(
            resumed[0].command,
            CoreCommand::CombatIntent { .. }
        ));
    }

    #[test]
    fn inactive_units_are_removed_from_the_settled_latch() {
        let goal = Point2::new(100.0, 100.0);
        let mut settler = UnitWaypointSettler::default();
        settler.process(
            vec![proposal(1, 4, goal)],
            &output(4, goal, FormationMode::Hold),
            &snapshot(1, &[(4, goal, true)]),
            MissionKind::Hold,
        );
        assert_eq!(settler.settled.len(), 1);
        settler.process(
            vec![],
            &output(4, goal, FormationMode::Hold),
            &snapshot(2, &[(4, goal, false)]),
            MissionKind::Hold,
        );
        assert!(settler.settled.is_empty());
    }

    #[test]
    fn processing_one_squad_keeps_other_live_units_latched() {
        let goal = Point2::new(100.0, 100.0);
        let mut settler = UnitWaypointSettler::default();
        settler.process(
            vec![proposal(1, 4, goal), proposal(2, 5, goal)],
            &FormationOutput {
                intents: vec![
                    FormationIntent {
                        unit: UnitId(4),
                        destination: goal,
                        target: None,
                    },
                    FormationIntent {
                        unit: UnitId(5),
                        destination: goal,
                        target: None,
                    },
                ],
                requested: FormationMode::Hold,
                accepted: FormationMode::Hold,
                quality: 1.0,
                blocker: None,
            },
            &snapshot(1, &[(4, goal, true), (5, goal, true)]),
            MissionKind::Hold,
        );
        let raid = settler.process(
            vec![proposal(3, 4, goal)],
            &output(4, goal, FormationMode::Hold),
            &snapshot(2, &[(4, goal, true), (5, goal, true)]),
            MissionKind::Raid,
        );
        assert!(matches!(
            raid[0].command,
            CoreCommand::CancelOrders { unit: UnitId(4) }
        ));
        assert_eq!(settler.settled.len(), 2);
    }

    #[test]
    fn orbit_charge_and_kite_proposals_are_unchanged() {
        for mode in [
            FormationMode::Orbit,
            FormationMode::Charge,
            FormationMode::Kite,
        ] {
            let goal = Point2::new(100.0, 100.0);
            let mut settler = UnitWaypointSettler::default();
            let original = proposal(1, 4, goal);
            let result = settler.process(
                vec![original.clone()],
                &output(4, goal, mode),
                &snapshot(1, &[(4, goal, true)]),
                MissionKind::Hold,
            );
            assert_eq!(result, vec![original]);
            assert!(settler.settled.is_empty());
        }
    }
}
