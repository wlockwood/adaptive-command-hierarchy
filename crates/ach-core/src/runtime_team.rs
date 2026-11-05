//! Explicit subordinate binding for the existing persistent tactical pipeline.
use super::*;

#[derive(Clone)]
pub(crate) struct PlatoonBinding {
    pub assigned: BTreeSet<UnitId>,
    pub blocked: BTreeSet<UnitId>,
    pub members: BTreeMap<SquadId, Vec<UnitId>>,
    pub owners: BTreeMap<SquadId, ControllerId>,
    pub scout_owner: ControllerId,
}

impl HierarchyBot {
    pub(super) fn tactical_observation<'a>(
        &self,
        full: &'a ActorSnapshot,
        detached: &BTreeSet<UnitId>,
    ) -> std::borrow::Cow<'a, ActorSnapshot> {
        if self.binding.is_some() || detached.is_empty() {
            std::borrow::Cow::Borrowed(full)
        } else {
            std::borrow::Cow::Owned(platoon_snapshot_without_scouts(full, detached))
        }
    }
    pub(super) fn squad_owner(&self, id: SquadId) -> ControllerId {
        self.binding.as_ref().map_or_else(
            || ControllerId(10 + id.0),
            |binding| binding.owners.get(&id).copied().unwrap_or(ControllerId(0)),
        )
    }
    pub(super) fn scout_owner(&self) -> ControllerId {
        self.binding.as_ref().map_or(SCOUT_OWNER, |b| b.scout_owner)
    }

    pub(crate) fn subordinate(
        config: BotConfig,
        binding: PlatoonBinding,
        order: MissionOrder,
        snapshot: &ActorSnapshot,
        opening: bool,
    ) -> Result<Self, CoreError> {
        let mut bot = Self::new(config)?;
        bot.book = MissionBook::with_recipient(order.recipient);
        if opening {
            bot.book.set_opening_legal_targets(snapshot);
        } else {
            bot.book.set_legal_targets(snapshot);
        }
        match bot.book.apply(order, snapshot.tick).result {
            AckResult::Accepted => {}
            AckResult::Rejected(error) => return Err(error),
            _ => return Err(CoreError::InvalidInput),
        }
        bot.members = binding.members.clone();
        bot.squads = bot
            .members
            .keys()
            .map(|&id| (id, Default::default()))
            .collect();
        bot.binding = Some(binding);
        Ok(bot)
    }

    pub(crate) fn update_binding(&mut self, binding: PlatoonBinding) {
        let old = self.binding.as_ref().expect("subordinate binding");
        if old.assigned != binding.assigned {
            self.members
                .values_mut()
                .for_each(|members| members.retain(|id| binding.assigned.contains(id)));
            for (&squad, members) in &binding.members {
                for &unit in members {
                    if !old.assigned.contains(&unit) {
                        self.members.entry(squad).or_default().push(unit);
                        self.squads.entry(squad).or_default();
                    }
                }
            }
            for unit in old.assigned.difference(&binding.assigned) {
                self.scout.release(*unit);
                self.scout_home.remove(unit);
                self.scout_labels.remove(unit);
            }
            // Invalidate movement caches only for this changed context. Its
            // mission, planner, evidence, policy state and siblings survive.
            self.waypoint_settler = Default::default();
            self.combat_positioner = Default::default();
            self.withdrawal_navigator = Default::default();
            self.assault_navigator = Default::default();
            self.terrain_navigator = Default::default();
            self.approach_pacer = Default::default();
        }
        self.binding = Some(binding);
    }

    /// Borrow the single authoritative roster for the duration of tactical
    /// execution. The private compatibility roster remains empty between calls.
    /// Restore it on both success and error; no snapshot filtering or cloning.
    pub(crate) fn step_subordinate(
        &mut self,
        snapshot: &ActorSnapshot,
        feedback: &AdapterFeedback,
        roster: &mut Roster,
        next_id: &mut u64,
        final_observation: bool,
    ) -> Result<BotStep, CoreError> {
        let binding = self.binding.as_ref().ok_or(CoreError::AuthorityViolation)?;
        if binding.scout_owner.0 == 0
            || binding
                .members
                .keys()
                .any(|id| binding.owners.get(id).is_none_or(|owner| owner.0 == 0))
        {
            return Err(CoreError::AuthorityViolation);
        }
        std::mem::swap(&mut self.roster, roster);
        std::mem::swap(&mut self.next_proposal, next_id);
        let result = if final_observation {
            self.observe_final(snapshot, feedback)
                .map(|decision| BotStep {
                    commands: vec![],
                    decision,
                    policy_decision: None,
                })
        } else {
            self.step(snapshot, feedback)
        };
        std::mem::swap(&mut self.roster, roster);
        std::mem::swap(&mut self.next_proposal, next_id);
        result
    }
}

#[cfg(test)]
mod binding_checks {
    use super::*;
    #[test]
    fn bound_squad_without_global_owner_fails_explicitly() {
        let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
        bot.binding = Some(PlatoonBinding {
            assigned: BTreeSet::new(),
            blocked: BTreeSet::new(),
            members: BTreeMap::from([(SquadId(1), vec![])]),
            owners: BTreeMap::new(),
            scout_owner: ControllerId(1025),
        });
        let mut roster = Roster::default();
        let mut next = 0;
        assert_eq!(
            bot.step_subordinate(
                &ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 512.)),
                &AdapterFeedback::default(),
                &mut roster,
                &mut next,
                false
            )
            .unwrap_err(),
            CoreError::AuthorityViolation
        );
    }
}

#[cfg(test)]
mod observer_regression {
    use super::*;
    #[test]
    fn assigned_scout_remains_legal_observer_and_body_in_team_tactical_view() {
        let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 512.));
        s.units.push(OwnUnit {
            id: UnitId(7),
            definition: "scout".into(),
            position: Point2::new(200., 200.),
            health: 10.,
            max_health: 10.,
            active: true,
            role: UnitRole::Combat,
            range: 10.,
            speed: 60.,
        });
        s.own_sight_ranges.insert(UnitId(7), 450.);
        let detached = BTreeSet::from([UnitId(7)]);
        assert!(
            bot.tactical_observation(&s, &detached)
                .own(UnitId(7))
                .is_none(),
            "legacy qualified view stays filtered"
        );
        bot.binding = Some(PlatoonBinding {
            assigned: detached.clone(),
            blocked: BTreeSet::new(),
            members: BTreeMap::new(),
            owners: BTreeMap::new(),
            scout_owner: ControllerId(1024),
        });
        let view = bot.tactical_observation(&s, &detached);
        assert!(view.own(UnitId(7)).is_some());
        assert_eq!(view.own_sight_ranges.get(&UnitId(7)), Some(&450.));
        assert!(
            bot.members.is_empty(),
            "knowledge grants no member command rights"
        );
    }
}
