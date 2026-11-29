//! Squad proposals and ordered movement adapters for one execution tick.
use super::step::{StepFrame, TacticalTick};
use super::*;
use crate::squad_policy::{
    DEFERRED_ROLE_FEATURE_SCHEMA, OPENING_ROLE_FEATURE_SCHEMA, POST_CONTACT_FEATURE_SCHEMA,
    PostContactEvent, local_combat_inputs,
};
use crate::stage_profile::{Stage, scope};
struct ExecutionBatch {
    staged: Vec<CommandProposal>,
    approach_goals: BTreeMap<UnitId, Point2>,
    assignment_limits: BTreeMap<UnitId, Region>,
    delegated_formation: BTreeMap<UnitId, UnitId>,
}
impl HierarchyBot {
    pub(super) fn step_execution(
        &mut self,
        tick: TacticalTick<'_>,
        scouts: &[crate::scouting::ScoutAssignmentView],
        frame: &mut StepFrame,
    ) -> Result<(), CoreError> {
        let TacticalTick {
            order,
            full,
            terminal,
            ..
        } = tick;
        let _execution = scope(Stage::Execution);
        let batch = self.step_squad_commands(tick, frame)?;
        let staged = self.step_move_commands(tick, batch, frame)?;
        if !scouts.is_empty() && !terminal {
            let scouting = scope(Stage::Scout);
            let planned = self
                .scout
                .step(order, full, scouts, self.config.cadences.execution);
            drop(scouting);
            frame.events.extend(planned.events);
            for command in planned.commands {
                let Some(token) = self.roster.token(command.unit) else {
                    continue;
                };
                self.next_proposal = self
                    .next_proposal
                    .checked_add(1)
                    .ok_or(CoreError::InvalidInput)?;
                self.scheduler.submit(CommandProposal {
                    id: ProposalId(self.next_proposal),
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: Some(order.key()),
                    valid_until: order.expires,
                    command: match command.destination {
                        Some(destination) => CoreCommand::CombatIntent {
                            unit: command.unit,
                            destination: Some(destination),
                            target: None,
                            pursuit: false,
                        },
                        None => CoreCommand::CancelOrders { unit: command.unit },
                    },
                });
                frame.proposed += 1;
            }
        }
        for command in staged {
            self.scheduler.submit(command);
        }
        self.platoon.consume_reports(&frame.squad_reports);
        self.plan_context.mean_squad_quality =
            frame.squad_reports.iter().map(|r| r.quality).sum::<f32>()
                / frame.squad_reports.len().max(1) as f32;
        frame.events.push(event(
            Tier::Squad,
            "formation_execution",
            Some(order.key()),
            format!("{} persistent squads", self.members.len()),
        ));
        frame.events.push(event(
            Tier::Unit,
            "command_proposals",
            Some(order.key()),
            frame.proposed.to_string(),
        ));
        Ok(())
    }
    fn step_squad_commands(
        &mut self,
        tick: TacticalTick<'_>,
        frame: &mut StepFrame,
    ) -> Result<ExecutionBatch, CoreError> {
        let TacticalTick {
            order,
            snapshot: s,
            full,
            terminal,
        } = tick;
        // Detached scouts are neither formation peers nor stationary reservations.
        let mut staged = Vec::new();
        let mut approach_goals = BTreeMap::new();
        let mut assignment_limits = BTreeMap::new();
        let mut delegated_formation = BTreeMap::new();
        let squad_loop = scope(Stage::SquadLoop);
        for (&id, units) in &self.members {
            let directive = (self.config.platoon_policy != PlatoonPolicy::Legacy && !terminal)
                .then(|| self.plan_directives.get(&id))
                .flatten();
            let mut a = directive.map_or_else(
                || {
                    if self.config.combat_execution.coordinates_engagement() {
                        self.platoon
                            .assignment_observed(order, id, units.clone(), s)
                    } else {
                        self.platoon.assignment(order, id, units.clone())
                    }
                },
                |d| d.assignment.clone(),
            );
            let assigned = a.units.len();
            a.units.retain(|unit| {
                !self.refuge_tactics_gated(*unit)
                    && !self
                        .rescue_parent
                        .as_ref()
                        .is_some_and(|r| r.tactics_gated(*unit))
            });
            if assigned > 0 && a.units.is_empty() {
                if let Some(controller) = self.squads.get_mut(&id) {
                    controller.revoke_post_contact(s.tick);
                }
                continue;
            }
            if terminal {
                a.kind = if matches!(
                    order.kind,
                    MissionKind::Raid | MissionKind::Delay | MissionKind::Withdraw
                ) {
                    MissionKind::Withdraw
                } else {
                    MissionKind::Hold
                };
                a.expires = Tick(s.tick.0.saturating_add(30));
            }
            let controller = self.squads.entry(id).or_default();
            controller.selection_interval = self.config.cadences.squad;
            controller.selector = self.config.selector;
            if let Some(directive) = directive {
                controller.selector = match directive.mode {
                    FormationMode::Charge => SelectorPolicy::Charge,
                    FormationMode::Hold => SelectorPolicy::Hold,
                    FormationMode::Orbit => SelectorPolicy::Orbit,
                    FormationMode::Encircle => SelectorPolicy::Encircle,
                    FormationMode::Kite => SelectorPolicy::Kite,
                };
            }
            let selector_region = directive.and_then(|d| d.selector_region);
            let selector_allowed = self.config.platoon_policy == PlatoonPolicy::Legacy
                || directive.is_some_and(|d| d.selector_allowed)
                    && selector_region.is_none_or(|region| {
                        // Revoke the grant between parent polls when the contact leaves its post.
                        self.config.coherent_terrain_execution.is_none()
                            && (order.kind != MissionKind::Defend
                                || self.config.active_defense.is_off())
                            && crate::formations::formation_contact(&a, s).is_some_and(|contact| {
                                region.contains(contact.position)
                                    && crate::brains::platoon_plan::is_formation_threat(s, contact)
                            })
                    });
            let model = self.config.squad_model.as_ref().filter(|model| {
                !terminal
                    && selector_allowed
                    && (!matches!(
                        model.feature_schema.as_str(),
                        OPENING_ROLE_FEATURE_SCHEMA | DEFERRED_ROLE_FEATURE_SCHEMA | POST_CONTACT_FEATURE_SCHEMA
                    ) || directive.is_some())
                    && order
                        .deviations
                        .contains(&PermittedDeviation::ChangeFormation)
            });
            if let Some(region) = selector_region.filter(|_| model.is_some()) {
                a.region = region;
            }
            // Keep the planner's narrower movement authority through
            // slot displacement, travel steering and route replacement.
            if a.region != order.region {
                for unit in &a.units {
                    assignment_limits.insert(*unit, a.region);
                }
            }
            let before = self.config.squad_trace.then(|| controller.executor.state.clone()).flatten();
            let assignment_reset = self.config.squad_trace && (terminal || controller.executor.assignment_resets(&a));
            let mut authority_override = model.is_none_or(|m| m.feature_schema != POST_CONTACT_FEATURE_SCHEMA)
                && controller.revoke_post_contact(s.tick);
            let mut post_contact = authority_override.then_some(PostContactEvent::AuthorityLost);
            let (output, decision) = if terminal {
                (controller.fallback(&a, s), None)
            } else if let Some(model) = model {
                let seed = self.config.squad_sampling_seed.map(|seed| {
                    seed ^ id.0.rotate_left(17) ^ a.key.id.0.rotate_left(29)
                        ^ s.tick.0.rotate_left(43) ^ u64::from(s.side)
                });
                if let Some(state) = &before {
                    let legal = crate::squad_policy::lifecycle_legal(&a, s);
                    authority_override |= !legal[crate::squad_policy::action_index(state.accepted)]
                        || state.return_state.as_ref().is_some_and(|saved| {
                            !legal[crate::squad_policy::action_index(saved.accepted)]
                        });
                }
                let opening_only = model.feature_schema == OPENING_ROLE_FEATURE_SCHEMA;
                let role = directive.map(|d| d.role);
                let (output, decision) = if model.feature_schema == POST_CONTACT_FEATURE_SCHEMA {
                    // The scheduler will discard commands for members that
                    // have not acknowledged their transfer Reset yet.
                    let authorized_role = role.filter(|_| !self.binding.as_ref().is_some_and(|binding| {
                        a.units.iter().any(|unit| binding.blocked.contains(unit))
                    }));
                    let (out, decision, event) = controller.update_post_contact(
                        &a, s, model, authorized_role, seed,
                        &mut self.squad_post_contact_spent,
                    )?;
                    authority_override |= event.is_some_and(|e| e != PostContactEvent::Activated);
                    post_contact = event;
                    (out, decision)
                } else if model.feature_schema == DEFERRED_ROLE_FEATURE_SCHEMA {
                    let phase = &mut self.squad_deferred_choice;
                    controller.update_with_selection(&a, s, |context| {
                        phase.decide(model, context, role, s.tick, || {
                            local_combat_inputs(full, &a, order.region)
                        }, seed)
                    })?
                } else {
                    controller.update_learned_for_role(
                        &a,
                        s,
                        model,
                        role,
                        seed,
                        opening_only && self.squad_opening_choice_seen,
                    )?
                };
                if (opening_only || model.feature_schema == DEFERRED_ROLE_FEATURE_SCHEMA)
                    && !self.squad_opening_choice_seen
                    && decision.as_ref().is_some_and(|choice| {
                        choice.mask.iter().filter(|&&legal| legal).count() > 1
                    })
                {
                    // Replacing a learned opening scope cannot reopen the side's first choice.
                    self.squad_opening_choice_seen = true;
                    if opening_only {
                        self.squad_deferred_choice = crate::squad_policy::DeferredSquadChoice::Closed;
                    }
                }
                (output, decision)
            } else {
                authority_override |= controller.end_learned_authority(s.tick);
                (controller.update(&a, s), None)
            };
            if model.is_some() && self.config.platoon_policy != PlatoonPolicy::Legacy {
                delegated_formation.extend(output.formation.intents.iter().filter_map(
                    |intent| match intent.target {
                        Some(Target::Entity { unit }) => Some((intent.unit, unit)),
                        _ => None,
                    },
                ));
            }
            if self.config.squad_trace {
                let after = controller.executor.state.as_ref().expect("squad executed");
                let stable = !assignment_reset && !authority_override;
                let dwell_violation = stable && before.as_ref().is_some_and(|state| {
                    state.return_state.is_none() && state.accepted != after.accepted
                        && s.tick < state.dwell_until
                });
                let persistence_violation = stable && before.as_ref().is_some_and(|state| {
                    state.return_state.is_none() && state.accepted == after.accepted &&
                        (state.mode_started != after.mode_started || state.clockwise != after.clockwise
                            || state.slots.iter().any(|(id, slot)| {
                                a.units.contains(id) && after.slots.get(id) != Some(slot)
                            }))
                });
                let trace = crate::squad_policy::SquadExecutionTrace {
                    squad: id.0.to_string(),
                    tick: s.tick,
                    before: before.as_ref().map(|state| state.accepted),
                    accepted: after.accepted,
                    assignment_reset,
                    authority_override,
                    dwell_violation,
                    persistence_violation,
                    decision,
                    post_contact,
                };
                frame.events.push(event(Tier::Squad, "squad_policy", Some(a.key), plan_detail(&trace)?));
            }
            frame.squad_reports.push(output.report);
            let commands = UnitExecutor.propose(
                &output.formation,
                &mut ExecutionContext {
                    roster: &self.roster,
                    expected_owner: self.squad_owner(id),
                    mission: if terminal { None } else { Some(order.key()) },
                    valid_until: if terminal { a.expires } else { order.expires },
                    next_id: &mut self.next_proposal,
                },
            );
            let commands = if self.config.combat_execution.coordinates_engagement()
                && self.config.platoon_policy == PlatoonPolicy::Legacy
            {
                self.platoon.bound_defense_commands(order, s, commands)
            } else {
                commands
            };
            let commands = if self.config.platoon_policy != PlatoonPolicy::Legacy {
                let commands = if self.config.combat_execution.coordinates_engagement() {
                    commands
                } else {
                    self.waypoint_settler
                        .process(commands, &output.formation, s, a.kind)
                };
                let (commands, redirects) = if terminal {
                    (commands, vec![])
                } else {
                    self.assault_navigator.redirect_reported(
                        order,
                        s,
                        self.plan_intents
                            .get(&id)
                            .copied()
                            .unwrap_or(crate::ExecutionIntent::Assault),
                        commands,
                    )
                };
                for redirect in redirects {
                    frame.navigation_events.insert(
                        redirect.proposal_id,
                        DecisionEvent {
                            tier: Tier::Unit,
                            event: "assault_navigation".into(),
                            mission: Some(order.key()),
                            unit: Some(redirect.unit),
                            detail: plan_detail(&redirect)?,
                        },
                    );
                }
                let prior = commands.clone();
                let completed = self.book.state() == MissionStatus::Completed;
                let commands = self.withdrawal_navigator.redirect_with_approach(
                    order,
                    s,
                    completed,
                    self.config.withdrawal_approach,
                    commands,
                );
                for (old, new) in prior.iter().zip(&commands) {
                    if old.command != new.command {
                        let unit = new.command.unit();
                        frame.navigation_events.insert(
                            new.id,
                            DecisionEvent {
                                tier: Tier::Unit,
                                event: "withdrawal_navigation".into(),
                                mission: Some(order.key()),
                                unit: Some(unit),
                                detail: format!(
                                    "{}; rally {:?}; waypoint {:?}; actual {:?}",
                                    if completed {
                                        "post-arrival safety"
                                    } else {
                                        "rally approach"
                                    },
                                    order.rally,
                                    self.withdrawal_navigator.last_waypoint(unit),
                                    new.command
                                ),
                            },
                        );
                    }
                }
                commands
            } else {
                commands
            };
            frame.proposed += commands.len();
            if !terminal
                && matches!(
                    self.plan_intents.get(&id),
                    Some(
                        ExecutionIntent::Assault
                            | ExecutionIntent::Engage
                            | ExecutionIntent::Support
                    )
                )
            {
                for intent in &output.formation.intents {
                    approach_goals.insert(intent.unit, intent.destination);
                }
            }
            staged.extend(commands);
        }
        drop(squad_loop);
        Ok(ExecutionBatch {
            staged,
            approach_goals,
            assignment_limits,
            delegated_formation,
        })
    }
    fn step_move_commands(
        &mut self,
        tick: TacticalTick<'_>,
        batch: ExecutionBatch,
        frame: &mut StepFrame,
    ) -> Result<Vec<CommandProposal>, CoreError> {
        let TacticalTick {
            order,
            snapshot: s,
            terminal,
            ..
        } = tick;
        let ExecutionBatch {
            mut staged,
            approach_goals,
            assignment_limits,
            delegated_formation,
        } = batch;
        // Tactical movement adapters see the complete controlled roster
        // and batch after navigation. Coordinated spacing and authority
        // checks below still own the final issued commands.
        if !terminal {
            let controlled: Vec<_> = self.members.values().flatten().copied().collect();
            if order.kind == MissionKind::Defend && !self.config.active_defense.is_off() {
                // The existing defender planner faces from its parent
                // rally toward the asset when contacts are absent.
                // Supply that same legal avenue instead of map +X.
                let approaches: Vec<_> = order
                    .target
                    .and_then(|id| s.own(id))
                    .filter(|asset| asset.position.distance(order.rally) > 1.0)
                    .map(|asset| {
                        Point2::new(
                            2.0 * asset.position.x - order.rally.x,
                            2.0 * asset.position.z - order.rally.z,
                        )
                    })
                    .into_iter()
                    .collect();
                staged = self.active_defense.redirect(
                    order,
                    s,
                    &controlled,
                    &approaches,
                    self.config.active_defense,
                    staged,
                );
                let stations: Vec<_> = controlled
                    .iter()
                    .filter_map(|&id| {
                        self.active_defense.job(id).map(|job| {
                            serde_json::json!({
                                "unit": id.0.to_string(),
                                "job": job,
                                "requested_station": self.active_defense.last_station(id),
                            })
                        })
                    })
                    .collect();
                frame.events.push(event(
                    Tier::Platoon,
                    "active_defense",
                    Some(order.key()),
                    plan_detail(&stations)?,
                ));
            }
            if order.kind == MissionKind::Withdraw
                && !self.config.orderly_withdrawal.is_legacy()
                && !matches!(order.success, SuccessCondition::SettleFormation { .. })
            {
                staged = self.orderly_withdrawal.redirect(
                    order,
                    s,
                    &controlled,
                    false,
                    self.config.orderly_withdrawal,
                    staged,
                );
                if self.config.recover_progress_v1 {
                    frame
                        .progress_held
                        .extend(self.orderly_withdrawal.last_report().held.iter().copied());
                }
                frame.events.push(event(
                    Tier::Platoon,
                    "orderly_withdrawal",
                    Some(order.key()),
                    plan_detail(self.orderly_withdrawal.last_report())?,
                ));
            }
        }
        let pacing_enabled = self.config.combat_execution == CombatExecution::Synchronized
                    && self.config.platoon_policy != PlatoonPolicy::Legacy
                    && !terminal
                    && order.kind == MissionKind::Raid
                    && order.target.is_some_and(|target| matches!(order.success, SuccessCondition::Destroy { target: requested } if requested == target))
                    && order.deviations.contains(&PermittedDeviation::Reposition)
                    && matches!(self.plan_context.plan, Some(0 | 2));
        let (staged, pacing_note) =
            self.approach_pacer
                .pace(order, s, &approach_goals, staged, pacing_enabled);
        if let Some(detail) = pacing_note {
            frame.events.push(event(
                Tier::Platoon,
                "approach_pacing",
                Some(order.key()),
                detail,
            ));
        }
        let staged = if self.config.combat_execution.coordinates_engagement()
            && !matches!(order.success, SuccessCondition::SettleFormation { .. })
        {
            let held_units = self.approach_pacer.held_units().into_iter().collect();
            let mut engagement_units: BTreeSet<_> = self
                .members
                .iter()
                .filter(|(id, _)| {
                    self.config.platoon_policy == PlatoonPolicy::Legacy
                        || matches!(
                            self.plan_intents.get(id),
                            Some(
                                ExecutionIntent::Assault
                                    | ExecutionIntent::Engage
                                    | ExecutionIntent::Support
                            )
                        )
                })
                .flat_map(|(_, members)| members.iter().copied())
                .collect();
            let coherent_prepared = if !terminal {
                self.config
                    .coherent_terrain_execution
                    .as_ref()
                    .map(|request| {
                        self.prepare_coherent_terrain(
                            request,
                            order,
                            s,
                            staged.clone(),
                            &engagement_units,
                            &held_units,
                            assignment_limits.clone(),
                        )
                    })
                    .transpose()?
            } else {
                None
            };
            if coherent_prepared.is_none() {
                self.combat_positioner.configure(
                    self.config.travel_prediction == TravelPrediction::TurnAware,
                    self.config.station_ordering == StationOrdering::Approach,
                    // Pincer owns distinct flank staging destinations;
                    // Regroup owns assembly. Preserve both parent jobs.
                    self.config.travel_formation == TravelFormation::Line
                        && !matches!(self.plan_context.plan, Some(2 | 3)),
                );
                self.combat_positioner
                    .configure_navigation_guards(!self.config.terrain_navigation.is_off());
                self.combat_positioner
                    .configure_station_recovery(self.config.station_recovery);
                self.combat_positioner
                    .configure_terrain_positioning(self.config.terrain_positioning);
                self.combat_positioner
                    .configure_maneuver_anchor(self.config.raid_maneuver_anchor);
                self.combat_positioner
                    .configure_terrain_choice(self.config.terrain_station_choice);
                self.combat_positioner
                    .configure_target_sight(self.config.maintain_target_sight);
                self.combat_positioner.configure_surround_transit(
                    self.config.surround_transit,
                    self.config.cadences.execution,
                );
                self.combat_positioner
                    .set_assignment_limits(assignment_limits);
                let witness_roster = if self.config.ingress_witness_capture {
                    self.members.values().flatten().copied().collect()
                } else {
                    BTreeSet::new()
                };
                self.combat_positioner.configure_ingress_witnesses(
                    self.config.ingress_witness_capture,
                    witness_roster,
                );
            }
            let positioning = scope(Stage::CombatPositioning);
            let (commands, report) = if let Some(prepared) = coherent_prepared {
                let committed = prepared.commit(self, order, s)?;
                self.station_roles.install(committed.role.clone());
                frame.coherent_navigation = Some((committed.commands, committed.navigation));
                frame.coherent_record = Some(committed.record);
                (committed.positioned, committed.positioning)
            } else {
                engagement_units.extend(delegated_formation.keys().copied());
                self.combat_positioner.set_delegated_formation(delegated_formation);
                self.combat_positioner.process(
                    order,
                    s,
                    staged,
                    terminal,
                    &engagement_units,
                    &held_units,
                )
            };
            drop(positioning);
            if let Some(batch) = self.combat_positioner.take_ingress_witnesses() {
                frame.events.push(event(
                    Tier::Unit,
                    "ingress_witness",
                    Some(order.key()),
                    plan_detail(&batch)?,
                ));
            }
            frame.positioning_focus = report.as_ref().map(|report| report.focus);
            if let Some(report) = report {
                // Report execution quality against the stations actually issued,
                // rather than the superseded per-squad raw destinations.
                for squad in &mut frame.squad_reports {
                    let members = self.members.get(&squad.squad);
                    let (stations, settled) = report
                        .stations
                        .iter()
                        .filter(|(id, _)| members.is_some_and(|m| m.contains(id)))
                        .fold((0, 0), |(count, settled), (id, point)| {
                            (
                                count + 1,
                                settled
                                    + usize::from(
                                        s.own(*id)
                                            .is_some_and(|u| u.position.distance(*point) <= 8.0),
                                    ),
                            )
                        });
                    let blocked = report
                        .blocked_units
                        .iter()
                        .filter(|id| members.is_some_and(|m| m.contains(id)))
                        .count();
                    let count = stations + blocked;
                    if count > 0 {
                        squad.quality = settled as f32 / count as f32;
                        squad.blocker = if blocked > 0 {
                            Some(Blocker::NoRoute)
                        } else if squad.quality < 0.5 {
                            Some(Blocker::ExecutionDrift)
                        } else {
                            None
                        };
                    }
                }
                frame.events.push(event(
                    Tier::Unit,
                    "combat_positioning",
                    Some(order.key()),
                    plan_detail(&report)?,
                ));
            }
            commands
        } else {
            staged
        };
        let staged =
            self.refuge_formation_commands(order, s, staged, terminal, &mut frame.events)?;
        let mut formation_guards = match &order.success {
            SuccessCondition::SettleFormation { stations, .. } => Some(
                crate::brains::refuge_formation::movement_guards(s, stations),
            ),
            _ => None,
        };
        if let Some(guards) = formation_guards.as_mut() {
            self.refuge_escape_guards(order, s, &staged, guards);
        }
        let downstream_guards = formation_guards
            .as_ref()
            .unwrap_or_else(|| self.combat_positioner.navigation_guards());
        let staged = if let Some((commands, report)) = frame.coherent_navigation.take() {
            if let Some(report) = report
                && (!report.entries.is_empty() || report.unavailable.is_some())
            {
                frame.events.push(event(
                    Tier::Unit,
                    "terrain_navigation",
                    Some(order.key()),
                    plan_detail(&report)?,
                ));
            }
            commands
        } else if !terminal && !self.config.terrain_navigation.is_off() {
            self.terrain_navigator
                .configure_headroom_capture(self.config.terrain_headroom_capture);
            self.terrain_navigator.configure_route_capture(
                self.config.terrain_route_pin,
                self.config.terrain_selection_capture,
            );
            let held = self.approach_pacer.held_units().into_iter().collect();
            self.terrain_navigator
                .set_team_body_reservations(self.binding.is_some());
            self.terrain_navigator
                .set_combat_egress_recovery(self.config.terrain_combat_egress_recovery);
            self.terrain_navigator
                .set_engagement_focus(frame.positioning_focus.flatten());
            let navigating = scope(Stage::TerrainNavigation);
            let (commands, report) = self.terrain_navigator.process_with_guards(
                self.config.terrain_navigation,
                self.config.terrain_route_model.as_ref(),
                order,
                s,
                &self.roster,
                staged,
                &held,
                downstream_guards,
            );
            drop(navigating);
            if self.config.recover_progress_v1 {
                frame.progress_held.extend(
                    report
                        .entries
                        .iter()
                        .filter(|entry| {
                            matches!(
                                entry.status.as_str(),
                                "spacing_wait" | "spacing_wait_cascade"
                            )
                        })
                        .map(|entry| entry.unit),
                );
            }
            if !report.entries.is_empty()
                || report.unavailable.is_some()
                || report.producer_evidence.is_some()
            {
                frame.events.push(event(
                    Tier::Unit,
                    "terrain_navigation",
                    Some(order.key()),
                    plan_detail(&report)?,
                ));
            }
            commands
        } else {
            staged
        };
        let staged = if self.config.recover_progress_v1
            && !terminal
            && order.kind == MissionKind::Withdraw
            && !matches!(order.success, SuccessCondition::SettleFormation { .. })
        {
            frame.progress_held.extend(self.approach_pacer.held_units());
            frame.progress_held.extend(
                downstream_guards
                    .iter()
                    .filter_map(|(unit, guard)| guard.fixed.then_some(*unit)),
            );
            let (commands, recovery_events) = self.progress_recovery.process(
                order,
                s,
                &self.roster,
                staged,
                &frame.progress_held,
                &mut self.next_proposal,
            )?;
            for recovery in recovery_events {
                frame.events.push(DecisionEvent {
                    tier: Tier::Unit,
                    event: "progress_recovery".into(),
                    mission: Some(order.key()),
                    unit: Some(recovery.unit),
                    detail: plan_detail(&recovery)?,
                });
            }
            commands
        } else {
            staged
        };
        Ok(staged)
    }
}
