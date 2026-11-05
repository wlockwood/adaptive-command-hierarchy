//! Explicit parent callback results applied before this host emits native commands.
use crate::*;
use ach_core::{team::*, *};

pub struct RescueHostRequest {
    pub source: PlatoonId,
    pub evidence: rescue_evidence::CapturedRescueEvidence,
    pub response: rescue_parent::ParentResponse,
    pub child: RescueGroupOrder,
    pub residual: RescueGroupOrder,
}
pub type RescueParentCallback = Box<
    dyn FnMut(&TeamRuntime, &ActorSnapshot) -> Result<Option<RescueHostRequest>, AdapterError>
        + Send,
>;

/// Actual Operations cadence -> captured input -> decision -> checked atomic
/// transaction. Every recorded stage is performed here before native dispatch.
pub(crate) fn apply_operations_parent(
    bot: &mut TeamRuntime,
    s: &ActorSnapshot,
    step: &mut TeamStep,
    parent: &mut rescue_parent_policy::RescueOperationsParent,
) -> Result<(), AdapterError> {
    use rescue_parent_policy::RescuePolicyDecision::*;
    if parent.is_finished() {
        return Ok(());
    }
    let delegation = parent.delegation().clone();
    // Once split, the source exists only as the immutable original obligation;
    // no fresh assessment may manufacture another authorization for it.
    if bot
        .rescue_reports()
        .iter()
        .any(|r| r.authorization == delegation.authorization)
    {
        return Ok(());
    }
    let evidence = match bot.rescue_capture(delegation.source, s) {
        Ok(e) => e,
        Err(error) => {
            parent.retire_unresolved();
            step.decision.operations.push(DecisionEvent {tier:Tier::Operations,event:"rescue_parent_input_unavailable".into(),
                mission:None,unit:None,detail:format!("authorization={}; current full named capture unavailable: {error:?}; retain original legal orders without release",delegation.authorization.0)});
            return Ok(());
        }
    };
    let Some(evaluation) = parent.evaluate(&evidence)? else {
        return Ok(());
    };
    let mission = Some(evidence.active().key());
    step.decision.operations.push(DecisionEvent {
        tier: Tier::Operations,
        event: "rescue_assessment_consumed".into(),
        mission,
        unit: None,
        detail: serde_json::to_string(&evaluation.assessment).map_err(err)?,
    });
    let event = match evaluation.decision {
        RetainEscort => "rescue_parent_retain_escort",
        Pending => "rescue_parent_pending",
        ReleaseNamed => "rescue_parent_release_named",
        RetainUnresolved => "rescue_parent_retain_unresolved",
    };
    step.decision.operations.push(DecisionEvent {
        tier: Tier::Operations,
        event: event.into(),
        mission,
        unit: None,
        detail: format!(
            "authorization={}; latest_review_tick={}; {}",
            delegation.authorization.0, evaluation.latest_review_tick.0, evaluation.reason
        ),
    });
    if let Some(response) = evaluation.response {
        apply_parent_request(
            bot,
            s,
            step,
            RescueHostRequest {
                source: delegation.source,
                evidence,
                response,
                child: delegation.child,
                residual: delegation.residual,
            },
        )?;
    }
    Ok(())
}

/// The callback is actual parent input. A plan alone never calls this path.
/// All authoritative checks and both real worker accepts precede publication.
pub(crate) fn apply_parent_request(
    bot: &mut TeamRuntime,
    s: &ActorSnapshot,
    step: &mut TeamStep,
    request: RescueHostRequest,
) -> Result<(), AdapterError> {
    let authorization = request.response.authorization_id;
    bot.prepare_survivor_release(
        request.source,
        s,
        &request.evidence,
        request.response,
        request.child,
        request.residual,
    )?
    .commit();
    // Original proposals were computed before the transfer. They cannot enter
    // native dispatch under retired tokens, even in the commit's own step.
    step.commands
        .retain(|proposal| bot.roster().authorize(proposal).is_ok());
    for platoon in &mut step.decision.platoons {
        platoon
            .decision
            .issued
            .retain(|proposal| bot.roster().authorize(proposal).is_ok());
    }
    step.commands
        .extend(bot.take_prepared_rescue_controls(s.tick)?);
    step.decision
        .transfers
        .extend(bot.take_rescue_transfers(s.tick)?);
    step.decision.assignments = bot.rescue_current_assignments(s)?;
    step.decision.rescue = Some(bot.rescue_reports());
    step.decision.operations.push(DecisionEvent {tier:Tier::Operations,event:"rescue_split_committed".into(),
        mission:None,unit:None,detail:format!("authorization={}; actual child/residual workers and ownership committed; native resets issued; no arrival implied",authorization.0)});
    Ok(())
}
