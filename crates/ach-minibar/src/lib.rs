//! MiniBAR host for the Adaptive Command Hierarchy.
pub mod commands;
mod evaluation;
pub mod mission_effect_evidence;
mod evidence;
pub mod fixtures;
pub mod observation;
pub mod opening;
mod own_lifecycle;
pub mod replay;
pub mod route_execution;
pub mod route_headroom_capture;
pub mod runner;
mod side_host;
pub mod team;
mod team_evaluation;
pub mod team_host;
pub mod terrain_knowledge;
pub mod weapon_readiness;
pub mod refuge_host;
pub mod rescue_host;
pub use observation::*;
pub use runner::*;
#[derive(Debug)]
pub struct AdapterError(pub String);
impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for AdapterError {}
impl From<ach_core::CoreError> for AdapterError {
    fn from(e: ach_core::CoreError) -> Self {
        Self(e.to_string())
    }
}
pub fn err(e: impl std::fmt::Display) -> AdapterError {
    AdapterError(e.to_string())
}

struct OwnPoseHistory {
    side: u8,
    tick: ach_core::Tick,
    positions: std::collections::BTreeMap<ach_core::UnitId, ach_core::Point2>,
}

/// Stateful MiniBAR strategy. The host injects an owned-data supplement and
/// redacted acknowledgments before polling; `run_episode` supplies that host.
pub struct MiniBarStrategy {
    pub bot: ach_core::HierarchyBot,
    pub pending: commands::PendingActions,
    pub(crate) production_project: Option<(ach_core::JobId, minibar::construction::ProjectId)>,
    snapshot: Option<ach_core::ActorSnapshot>,
    previous_own_poses: Option<OwnPoseHistory>,
    refuge_drive_tracker:Option<observation::reserve_motion::DriveTracker>,
    known_terrain: Option<std::sync::Arc<ach_core::TerrainKnowledge>>,
    pub(crate) pre_step_los: Option<evidence::LegalContactFrame>,
    own_roster: Option<own_lifecycle::OwnRosterFrame>,
    feedback: ach_core::AdapterFeedback,
    refuge_intake: Option<ach_core::team::refuge_intake::RefugeIntake>,
    pub last: Option<ach_core::BotStep>,
    pub error: Option<AdapterError>,
}
impl MiniBarStrategy {
    pub fn new(bot: ach_core::HierarchyBot) -> Self {
        Self {
            bot,
            pending: commands::PendingActions::default(),
            production_project: None,
            snapshot: None,
            previous_own_poses: None,
            refuge_drive_tracker:None,
            known_terrain: None,
            pre_step_los: None,
            own_roster: None,
            feedback: ach_core::AdapterFeedback::default(),
            refuge_intake: None,
            last: None,
            error: None,
        }
    }
    pub fn supply_snapshot(&mut self, mut s: ach_core::ActorSnapshot) {
        self.refuge_intake=None;
        if self.bot.refuge_requires_settlement() {
            self.refuge_drive_tracker.get_or_insert_with(Default::default).observe(&mut s);
        }
        // This host supplies one snapshot per native World::step (30 Hz),
        // before polling even when no execution tier is due. Never substitute
        // the native target-prediction/drive velocity for realized displacement.
        let previous = self
            .previous_own_poses
            .take()
            .filter(|frame| frame.side == s.side && frame.tick.0.checked_add(1) == Some(s.tick.0));
        let current: std::collections::BTreeMap<_, _> = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.0 && u.position.finite())
            .map(|u| (u.id, u.position))
            .collect();
        for (id, motion) in &mut s.own_kinematics {
            motion.realized_velocity = current.get(id).and_then(|at| {
                let before = previous.as_ref()?.positions.get(id)?;
                let velocity =
                    ach_core::Point2::new((at.x - before.x) * 30.0, (at.z - before.z) * 30.0);
                velocity.finite().then_some(velocity)
            });
        }
        // A gap/reset starts a fresh history; missing/dead IDs are dropped.
        // Invalid supplements must not contaminate the next legal observation.
        if s.validate().is_ok() {
            self.known_terrain.clone_from(&s.known_terrain);
            self.previous_own_poses = Some(OwnPoseHistory {
                side: s.side,
                tick: s.tick,
                positions: current,
            });
        }
        // The legal own roster at the START of the native step this snapshot precedes (ACH-1222).
        self.own_roster = s
            .validate()
            .is_ok()
            .then(|| own_lifecycle::OwnRosterFrame::from_snapshot(&s));
        self.pre_step_los = (self.bot.config.destruction_evidence
            == ach_core::DestructionEvidence::Witnessed)
            .then(|| evidence::LegalContactFrame::from_snapshot(&s));
        self.snapshot = Some(s);
    }
    /// Opt-in current owned weapon-state intake. Call after supplying the exact current legal
    /// snapshot (including its public terrain/blocker supplement), before polling the strategy.
    /// Ordinary/default updates do not call World or infer readiness from role/range/DPS.
    #[allow(clippy::too_many_arguments)]
    pub fn supply_refuge_intake(&mut self,world:&minibar::World,table:&ach_core::armed_refuge::ArmedDefinitionTable,
        consumed_catalog_sha256:&str,sites:&[ach_core::armed_refuge::RefugeSite],spacing:f32,
        validity_ticks:u64,query_budget:usize) -> Result<weapon_readiness::ReadinessReport,AdapterError> {
        use ach_core::team::refuge_intake::RefugeIntake;
        self.refuge_intake=None;
        RefugeIntake::validate_template(table,sites,spacing,query_budget)?;
        let snapshot=self.snapshot.as_mut().ok_or_else(||err("supply current legal snapshot before refuge intake"))?;
        snapshot.validate()?;
        if snapshot.tick.0!=world.tick || table.catalog_sha256!=consumed_catalog_sha256 {
            return Err(err("refuge readiness tick or consumed catalog pin mismatch"));
        }
        observation::disclose_static_footprints(&world.catalog,snapshot)?;
        if self.bot.refuge_requires_settlement() {
            snapshot.own_static_occupancy=observation::own_static_occupancy::project(&world.catalog,&world.occupancy,snapshot)?;
            snapshot.own_route_grid=Some(observation::own_static_occupancy::route_grid(&world.occupancy,snapshot)?);
            snapshot.own_ground_updates=observation::own_static_occupancy::ground_updates(world,snapshot)?;
        }
        let report=weapon_readiness::own_weapon_readiness(world,snapshot.side,&weapon_readiness::ReadinessInputs {
            snapshot,table,consumed_catalog_sha256,validity_ticks});
        self.refuge_intake=Some(RefugeIntake::from_adapter(snapshot,table,sites,&report.facts,
            spacing,validity_ticks,query_budget)?);
        Ok(report)
    }
    /// Generate static armed-support candidates from the CURRENT owned cohort,
    /// physical footprints, pinned definitions and actual owned weapon readiness.
    pub fn supply_owned_refuge_intake(&mut self,world:&minibar::World,table:&ach_core::armed_refuge::ArmedDefinitionTable,
        consumed_catalog_sha256:&str,spacing:f32,validity_ticks:u64,query_budget:usize)
        ->Result<weapon_readiness::ReadinessReport,AdapterError> {
        self.refuge_intake=None;
        ach_core::team::refuge_intake::RefugeIntake::validate_template(table,&[],spacing,query_budget)?;
        let snapshot=self.snapshot.as_mut().ok_or_else(||err("supply current legal snapshot before owned refuge intake"))?;
        snapshot.validate()?;
        if snapshot.tick.0!=world.tick || table.catalog_sha256!=consumed_catalog_sha256 {
            return Err(err("owned refuge readiness tick or consumed catalog pin mismatch"));
        }
        observation::disclose_static_footprints(&world.catalog,snapshot)?;
        if self.bot.refuge_requires_settlement() {
            snapshot.own_static_occupancy=observation::own_static_occupancy::project(&world.catalog,&world.occupancy,snapshot)?;
            snapshot.own_route_grid=Some(observation::own_static_occupancy::route_grid(&world.occupancy,snapshot)?);
            snapshot.own_ground_updates=observation::own_static_occupancy::ground_updates(world,snapshot)?;
        }
        let mut cohort=self.bot.refuge_controlled_cohort();
        if self.bot.mission().is_none() {cohort=snapshot.units.iter().filter(|u|u.role==ach_core::UnitRole::Combat && u.active && u.health>0.).map(|u|u.id).collect();}
        cohort.retain(|id|snapshot.own(*id).is_some_and(|u|u.active && u.health>0.));cohort.sort();
        let report=weapon_readiness::own_weapon_readiness(world,snapshot.side,&weapon_readiness::ReadinessInputs {
            snapshot,table,consumed_catalog_sha256,validity_ticks});
        if !cohort.is_empty() {
            self.refuge_intake=Some(if self.bot.refuge_requires_settlement() {
                ach_core::team::refuge_intake::RefugeIntake::from_owned_support_settled(snapshot,table,&cohort,&report.facts,spacing,validity_ticks,query_budget)?
            }else {ach_core::team::refuge_intake::RefugeIntake::from_owned_support(snapshot,table,&cohort,
                &report.facts,spacing,validity_ticks,query_budget)?});
        }
        Ok(report)
    }
    fn step_bot(&mut self,snapshot:&ach_core::ActorSnapshot,feedback:&ach_core::AdapterFeedback)
        -> Result<ach_core::BotStep,ach_core::CoreError> {
        match self.refuge_intake.take() {
            Some(intake)=>self.bot.step_with_refuge(snapshot,feedback,&intake),
            None=>self.bot.step(snapshot,feedback),
        }
    }
    pub fn refuge_actor_snapshot(&self)->Option<&ach_core::ActorSnapshot> {
        self.bot.refuge_requires_settlement().then_some(())?;
        self.snapshot.as_ref()
    }
    pub fn supply_feedback(&mut self, mut f: ach_core::AdapterFeedback) {
        if let Some(tracker)=&mut self.refuge_drive_tracker {tracker.feedback(&f.commands);}
        // Commands/production retain their current replacement semantics.
        // Observation events survive delayed polls and final-observation delivery.
        self.feedback.destructions.append(&mut f.destructions);
        const MAX_PENDING_DESTRUCTIONS: usize = 1024;
        let overflow = self
            .feedback
            .destructions
            .len()
            .saturating_sub(MAX_PENDING_DESTRUCTIONS);
        self.feedback.destructions.drain(..overflow);
        f.destructions = std::mem::take(&mut self.feedback.destructions);
        // Own lifecycle facts survive delayed polls the same way, with the same bound.
        self.feedback.own_lifecycle.append(&mut f.own_lifecycle);
        let own_overflow = self
            .feedback
            .own_lifecycle
            .len()
            .saturating_sub(MAX_PENDING_DESTRUCTIONS);
        self.feedback.own_lifecycle.drain(..own_overflow);
        f.own_lifecycle = std::mem::take(&mut self.feedback.own_lifecycle);
        self.feedback = f;
    }
    /// Own-unit lifecycle events from the native step that just ran, certified only against the own roster
    /// this host legally knew before it (ACH-1222).
    pub fn own_lifecycle_feedback(
        &self,
        world: &minibar::World,
        side: u8,
    ) -> Vec<ach_core::OwnLifecycleEvent> {
        own_lifecycle::own_lifecycle_feedback(self.own_roster.as_ref(), world, side)
    }
    /// Consume the last engine acknowledgments and a final legal observation.
    /// This closes deadline reports without issuing a further engine order.
    pub fn finish(
        &mut self,
        world: &minibar::World,
        side: u8,
    ) -> Result<ach_core::DecisionRecord, AdapterError> {
        let mut snapshot = actor_snapshot(world, side)?;
        snapshot.known_terrain.clone_from(&self.known_terrain);
        Ok(self
            .bot
            .observe_final(&snapshot, &std::mem::take(&mut self.feedback))?)
    }
}
impl minibar::Strategy for MiniBarStrategy {
    fn update(&mut self, o: &minibar::StrategyObservation, emitter: &mut minibar::ActionEmitter) {
        let Some(snapshot) = self
            .snapshot
            .take()
            .filter(|s| s.tick.0 == o.tick && s.side == o.side)
        else {
            self.error = Some(err(
                "MiniBarStrategy host must supply the current legal snapshot before polling",
            ));
            return;
        };
        let feedback=std::mem::take(&mut self.feedback);
        match self.step_bot(&snapshot,&feedback) {
            Ok(out) => {
                for p in &out.commands {
                    if let Err(reason) = self
                        .bot
                        .roster
                        .authorize(p)
                        .map_err(err)
                        .and_then(|_| self.pending.emit(p, &snapshot, emitter))
                    {
                        self.pending.reject(p.id, reason.to_string());
                    } else if let Some(tracker)=&mut self.refuge_drive_tracker {
                        tracker.emitted(p,snapshot.tick);
                    }
                }
                self.last = Some(out);
            }
            Err(e) => self.error = Some(err(e)),
        }
    }
}

#[cfg(test)]
mod witnessed_host_tests {
    use super::*;
    use ach_core::*;

    #[test]
    fn pending_witnesses_accumulate_until_polled_and_remain_bounded() {
        let mut host = MiniBarStrategy::new(HierarchyBot::new(BotConfig::default()).unwrap());
        for victim in 1..=1040 {
            host.supply_feedback(AdapterFeedback {
                destructions: vec![WitnessedDestruction {
                    victim: UnitId(victim),
                    tick: Tick(victim),
                    position: Point2::new(100.0, 100.0),
                    pre_step_position: None,
                    role: UnitRole::Combat,
                }],
                ..Default::default()
            });
        }
        host.supply_feedback(AdapterFeedback::default());
        assert_eq!(host.feedback.destructions.len(), 1024);
        assert_eq!(
            host.feedback.destructions.first().unwrap().victim,
            UnitId(17)
        );
        assert_eq!(
            host.feedback.destructions.last().unwrap().victim,
            UnitId(1040)
        );
    }
}

#[cfg(test)]
mod own_motion_tests {
    use super::*;
    use ach_core::*;

    fn view(side: u8, tick: u64, units: &[(u64, f32, f32, bool)]) -> ActorSnapshot {
        let mut snapshot = ActorSnapshot::empty(side, Tick(tick), Point2::new(1000.0, 1000.0));
        for &(id, x, z, alive) in units {
            snapshot.units.push(OwnUnit {
                id: UnitId(id),
                definition: "own".into(),
                position: Point2::new(x, z),
                health: if alive { 10.0 } else { 0.0 },
                max_health: 10.0,
                active: alive,
                role: UnitRole::Combat,
                range: 10.0,
                speed: 100.0,
            });
            snapshot.own_kinematics.insert(
                UnitId(id),
                OwnKinematics {
                    heading: 0.0,
                    realized_velocity: Some(Point2::new(999.0, 999.0)),
                },
            );
        }
        snapshot
    }
    fn velocity(host: &MiniBarStrategy, id: u64) -> Option<Point2> {
        host.snapshot.as_ref().unwrap().own_kinematics[&UnitId(id)].realized_velocity
    }

    #[test]
    fn adjacent_tick_motion_measures_blocked_sideways_and_reverse_displacement_before_poll() {
        let mut host = MiniBarStrategy::new(HierarchyBot::new(BotConfig::default()).unwrap());
        host.supply_snapshot(view(0, 0, &[(1, 100.0, 100.0, true)]));
        assert_eq!(
            velocity(&host, 1),
            None,
            "first sample must replace supplied drive-like velocity"
        );
        host.supply_snapshot(view(0, 1, &[(1, 100.0, 100.0, true)]));
        assert_eq!(
            velocity(&host, 1),
            Some(Point2::new(0.0, 0.0)),
            "pinned position is observed stationary"
        );
        host.supply_snapshot(view(0, 2, &[(1, 100.0, 102.0, true)]));
        assert_eq!(
            velocity(&host, 1),
            Some(Point2::new(0.0, 60.0)),
            "sideways displacement must not become heading-aligned drive speed"
        );
        assert_eq!(
            host.snapshot.as_ref().unwrap().own_kinematics[&UnitId(1)].heading,
            0.0
        );
        host.supply_snapshot(view(0, 3, &[(1, 99.0, 102.0, true)]));
        assert_eq!(velocity(&host, 1), Some(Point2::new(-30.0, 0.0)));
    }

    #[test]
    fn native_idle_and_turning_mover_report_exact_adjacent_pose_delta() {
        let mut world = fixtures::test_world();
        let definition = world.catalog.id("fixture-ranger").unwrap();
        let unit = world
            .spawn_active(
                0,
                definition,
                minibar::Vec2::new(200.0, 200.0),
                minibar::placement::BuildFacing::East,
            )
            .unwrap();
        let id = unit.to_raw();
        let mut host = MiniBarStrategy::new(HierarchyBot::new(BotConfig::default()).unwrap());
        host.supply_snapshot(actor_snapshot(&world, 0).unwrap());
        assert_eq!(velocity(&host, id), None);
        world.step();
        host.supply_snapshot(actor_snapshot(&world, 0).unwrap());
        assert_eq!(velocity(&host, id), Some(Point2::new(0.0, 0.0)));
        world.enqueue_action(minibar::QueuedAction {
            side: 0,
            sequence: 1,
            apply_at_tick: world.tick,
            action: minibar::StrategyAction::Move {
                entities: vec![unit],
                destination: minibar::Vec2::new(200.0, 400.0),
                mode: minibar::OrderMode::Replace,
            },
        });
        let mut moved = false;
        for _ in 0..45 {
            let before = world.entities.get(unit).unwrap().position;
            world.step();
            let now = world.entities.get(unit).unwrap();
            let expected = Point2::new(
                (now.position.x - before.x) * 30.0,
                (now.position.z - before.z) * 30.0,
            );
            let standalone = actor_snapshot(&world, 0).unwrap();
            assert_eq!(standalone.own_kinematics[&UnitId(id)].heading, now.heading);
            assert_eq!(
                standalone.own_kinematics[&UnitId(id)].realized_velocity,
                None
            );
            host.supply_snapshot(standalone);
            assert_eq!(velocity(&host, id), Some(expected));
            moved |= expected.x.abs() + expected.z.abs() > 0.01;
        }
        assert!(moved, "native probe must include actual driven motion");
    }

    #[test]
    fn gaps_repeats_rollback_side_changes_and_casualties_reset_motion_history() {
        let mut host = MiniBarStrategy::new(HierarchyBot::new(BotConfig::default()).unwrap());
        for (side, tick, id, x, alive, expected) in [
            (0, 0, 1, 100.0, true, None),
            (0, 2, 1, 110.0, true, None),
            (0, 3, 1, 111.0, true, Some(30.0)),
            (0, 3, 1, 112.0, true, None),
            (0, 4, 1, 113.0, true, Some(30.0)),
            (0, 1, 1, 100.0, true, None),
            (0, 2, 1, 101.0, true, Some(30.0)),
            (1, 3, 1, 102.0, true, None),
            (0, 4, 1, 103.0, true, None),
            (0, 5, 0, 0.0, false, None),
            (0, 6, 1, 104.0, true, None),
            (0, 7, 1, 105.0, false, None),
            (0, 8, 1, 106.0, true, None),
            (0, 9, 2, 107.0, true, None),
            (0, 10, 2, 108.0, true, Some(30.0)),
        ] {
            let units = if id == 0 {
                vec![]
            } else {
                vec![(id, x, 100.0, alive)]
            };
            host.supply_snapshot(view(side, tick, &units));
            if id != 0 {
                assert_eq!(
                    velocity(&host, id),
                    expected.map(|x| Point2::new(x, 0.0)),
                    "side {side} tick {tick} id {id}"
                );
            }
        }
    }
}

#[cfg(test)]
mod refuge_host_tests;
