//! Opt-in complete-group terrain execution request. Refusal remains unavailable.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoherentTerrainChoice {
    #[default]
    Default,
    Shortest,
    Safer,
    Station,
    Deterministic,
    Refuse,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CoherentTerrainExecution {
    pub choice: CoherentTerrainChoice,
    #[serde(default, skip_serializing_if="Option::is_none")]
    pub station_target_role: Option<StationTargetRole>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum StationTargetRole { OriginalObjectiveGroupV1 }


/// Public config can be adjusted between frames; the actual boundary rechecks
/// the same constraints before any policy or executor state advances.
pub(crate) fn validate(config: &crate::BotConfig) -> Result<(), crate::CoreError> {
    if config
        .coherent_terrain_execution
        .as_ref()
        .is_some_and(|request| {
            config.recover_progress_v1
                || config.platoon_policy == crate::PlatoonPolicy::Legacy
                || !config.combat_execution.coordinates_engagement()
                || !config.terrain_route_pin.is_off()
                || !config.terrain_station_choice.is_off()
                || config.terrain_refusal.is_some()
                || request.choice == CoherentTerrainChoice::Refuse
        })
    {
        return Err(crate::CoreError::InvalidInput);
    }
    if config.coherent_terrain_execution.as_ref().is_some_and(|r| r.station_target_role.is_some()
        && (!matches!(r.choice,CoherentTerrainChoice::Default|CoherentTerrainChoice::Station)
            || config.shared_fire_target != crate::SharedFireTarget::MissionTargetFirst
            || config.raid_maneuver_anchor != crate::RaidManeuverAnchor::ObservedObjectiveTempo
            || config.combat_execution != crate::CombatExecution::Coordinated)) {
        return Err(crate::CoreError::InvalidInput);
    }
    Ok(())
}
