//! Platoon decision and directive refresh, independent of command execution.
use super::step::{StepFrame, TacticalTick};
use super::*;
use crate::stage_profile::{Stage, scope};
impl HierarchyBot {
    pub(super) fn step_platoon_plan(
        &mut self,
        tick: TacticalTick<'_>,
        frame: &mut StepFrame,
    ) -> Result<(), CoreError> {
        let TacticalTick {
            order,
            snapshot: s,
            full,
            terminal,
        } = tick;
        let planning = scope(Stage::PlatoonPlan);
        if self.config.platoon_policy != PlatoonPolicy::Legacy && !terminal {
            let changed_members = self.plan_members_changed(s);
            if frame.initial
                || self.plan_mission != Some(order.key())
                || changed_members
                || s.tick.0.is_multiple_of(self.config.cadences.platoon)
            {
                if self.plan_mission != Some(order.key()) {
                    // A new parent revision revokes the previous plan's
                    // dwell. Expose a fresh decision state before inference.
                    self.plan_context = Default::default();
                    self.last_policy_tick = None;
                    self.last_policy_plan = None;
                }
                let requested = match self.config.platoon_policy {
                    PlatoonPolicy::Direct => Some(PlatoonPlanKind::Direct),
                    PlatoonPolicy::Screen => Some(PlatoonPlanKind::Screen),
                    PlatoonPolicy::Pincer => Some(PlatoonPlanKind::Pincer),
                    PlatoonPolicy::Regroup => Some(PlatoonPlanKind::Regroup),
                    PlatoonPolicy::Learned => {
                        // One mask governs greedy, sampled, teacher, trace and PPO.
                        let mask = crate::platoon_policy::action_mask_for_platoon(
                            order,
                            s,
                            &self.members,
                            self.plan_context,
                            self.config.raid_plan_mask,
                        );
                        let held_plan_masked_out = self.last_policy_plan.is_some_and(|plan| {
                            let idx = PlatoonPlanKind::ALL
                                .iter()
                                .position(|p| *p == plan)
                                .expect("known plan");
                            !mask[idx]
                        });
                        let should_query = match self.config.policy_decision_interval {
                            None => true,
                            Some(interval) => {
                                frame.initial
                                    || self.plan_mission != Some(order.key())
                                    || self
                                        .last_policy_tick
                                        .is_none_or(|t| s.tick.0.saturating_sub(t.0) >= interval)
                                    || held_plan_masked_out
                            }
                        };
                        if should_query {
                            let model = self
                                .config
                                .platoon_model
                                .as_ref()
                                .ok_or(CoreError::Missing)?;
                            let input = crate::platoon_policy::model_features(
                                model,
                                order,
                                full,
                                &self.members,
                                self.plan_context,
                            )?;
                            use crate::platoon_policy::{
                                PolicyBehavior, PolicyDecision, PolicyTeacher,
                            };
                            let desired_teacher = match self.config.policy_teacher {
                                PolicyTeacher::Direct if order.kind == MissionKind::Withdraw => 3,
                                PolicyTeacher::Direct => 0,
                                PolicyTeacher::Coordinated => {
                                    let expert = self.planner.clone().update_with_options(
                                        order,
                                        s,
                                        &self.members,
                                        None,
                                        self.config.combat_execution,
                                        self.config.engagement_readiness,
                                    );
                                    PlatoonPlanKind::ALL
                                        .iter()
                                        .position(|p| *p == expert.report.plan)
                                        .expect("expert plan")
                                }
                            };
                            let teacher_action = if mask[desired_teacher] {
                                desired_teacher
                            } else {
                                mask.iter().position(|m| *m).expect("valid policy mask")
                            };
                            let logits = model.logits(&input)?;
                            let (action, behavior, log_probability) =
                                if self.config.policy_teacher_rollout {
                                    (teacher_action, PolicyBehavior::Teacher, 0.0)
                                } else if self.config.policy_sampling.is_some() {
                                    let probabilities =
                                        crate::platoon_policy::probabilities(&logits, &mask)?;
                                    let action = crate::platoon_policy::sample_action(
                                        &probabilities,
                                        &mut self.policy_random,
                                    );
                                    (action, PolicyBehavior::Sampled, probabilities[action].ln())
                                } else {
                                    (model.choose(&input, &mask)?, PolicyBehavior::Greedy, 0.0)
                                };
                            let trace = PolicyDecision {
                                side: s.side,
                                tick: s.tick,
                                mission: order.key(),
                                inputs: input.to_vec(),
                                logits,
                                mask,
                                action,
                                log_probability,
                                teacher_action,
                                behavior,
                            };
                            if self.config.policy_trace {
                                frame.events.push(event(
                                    Tier::Platoon,
                                    "platoon_policy",
                                    Some(order.key()),
                                    plan_detail(&trace)?,
                                ));
                            }
                            frame.policy_decision = Some(trace);
                            let chosen = PlatoonPlanKind::ALL[action];
                            self.last_policy_tick = Some(s.tick);
                            self.last_policy_plan = Some(chosen);
                            Some(chosen)
                        } else {
                            self.last_policy_plan
                        }
                    }
                    _ => None,
                };
                let output = self.planner.update_with_options(
                    order,
                    s,
                    &self.members,
                    requested,
                    self.config.combat_execution,
                    self.config.engagement_readiness,
                );
                let report = &output.report;
                self.plan_intents = report
                    .squads
                    .iter()
                    .map(|sq| {
                        use crate::brains::platoon_plan::{
                            PlanStage as S, PlatoonPlanKind as P, SquadRole,
                        };
                        let intent = match (report.plan, report.stage, sq.role) {
                            (_, S::Withdraw | S::Expired, _) => ExecutionIntent::Withdraw,
                            (P::Regroup, _, _) => ExecutionIntent::Regroup,
                            (P::Direct | P::Pincer, S::Engaged, _) => ExecutionIntent::Engage,
                            (P::Direct, stage, SquadRole::Support) if stage != S::Commit => {
                                ExecutionIntent::Support
                            }
                            (P::Direct | P::Pincer, _, _) => ExecutionIntent::Assault,
                            _ => ExecutionIntent::Hold,
                        };
                        (sq.squad, intent)
                    })
                    .collect();
                for (&squad, &intent) in &self.plan_intents {
                    if let Some(units) = self.members.get(&squad) {
                        self.assault_navigator.set_intent(units, intent);
                    }
                }
                let stage = match report.stage {
                    PlanStage::Approach => 0,
                    PlanStage::Staging => 1,
                    PlanStage::Commit => 2,
                    PlanStage::Screen => 3,
                    PlanStage::Engaged => 4,
                    PlanStage::Assemble => 5,
                    PlanStage::Assembled => 6,
                    PlanStage::Withdraw => 7,
                    PlanStage::Expired => 8,
                };
                let plan = PlatoonPlanKind::ALL
                    .iter()
                    .position(|p| *p == report.plan)
                    .expect("known plan");
                let detail = plan_detail(report)?;
                if self.last_plan_detail.as_ref() != Some(&detail) {
                    frame.events.push(event(
                        Tier::Platoon,
                        "platoon_plan",
                        Some(order.key()),
                        detail.clone(),
                    ));
                    self.last_plan_detail = Some(detail);
                }
                self.plan_context.plan = Some(plan);
                self.plan_context.plan_started = report.started;
                self.plan_context.stage = Some(stage);
                self.plan_context.stage_started = report.stage_started;
                self.plan_directives = output
                    .directives
                    .into_iter()
                    .map(|d| (d.assignment.squad, d))
                    .collect();
                self.plan_mission = Some(order.key());
            }
        }
        drop(planning);
        Ok(())
    }
}
