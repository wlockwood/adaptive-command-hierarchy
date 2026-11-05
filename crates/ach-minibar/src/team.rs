//! Resolve scenario spawn names through the side's legal initial snapshot.
use crate::{AdapterError, err};
use ach_core::{
    ActorSnapshot, BotConfig, MissionKind, PlatoonId, Region, ResourceAmount, UnitId, UnitRole,
    team::{AllocationPolicy, PlatoonSpec, TeamConfig},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamScenario {
    pub schema_version: u32,
    pub platoons: Vec<ScenarioPlatoon>,
    pub reserve: Vec<String>,
    pub reserve_region: Region,
    pub allocation: AllocationPolicy,
    pub operations_interval: u64,
    pub budget: ResourceAmount,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioPlatoon {
    pub id: PlatoonId,
    pub settings: BotConfig,
    pub members: Vec<String>,
    pub target_name: Option<String>,
    pub priority: u8,
    pub objective_region: Region,
    pub assembly_region: Region,
    pub desired_combat_value: f64,
}

impl TeamScenario {
    /// Naming an enemy does not disclose it: target position and availability
    /// must come from a current legal contact, never hidden world state.
    pub fn resolve(
        &self,
        names: &BTreeMap<String, (u8, UnitId)>,
        snapshot: &ActorSnapshot,
    ) -> Result<TeamConfig, AdapterError> {
        snapshot.validate()?;
        require_map_center("reserve_region", self.reserve_region, snapshot)?;
        let mut assigned = BTreeSet::new();
        let mut platoons = Vec::with_capacity(self.platoons.len());
        for platoon in &self.platoons {
            for (name, region) in [
                ("objective_region", platoon.objective_region),
                ("assembly_region", platoon.assembly_region),
            ] {
                require_map_center(
                    &format!("platoon {} {name}", platoon.id.0),
                    region,
                    snapshot,
                )?;
            }
            if platoon.settings.target.is_some() {
                return Err(err(format!(
                    "platoon {} settings.target must be empty; use target_name",
                    platoon.id.0
                )));
            }
            if !matches!(
                platoon.settings.mission,
                MissionKind::Raid | MissionKind::Defend
            ) {
                return Err(err(format!(
                    "platoon {} uses unsupported team mission {:?}; only Raid and Defend are supported",
                    platoon.id.0, platoon.settings.mission
                )));
            }
            let members = resolve_members(&platoon.members, names, snapshot, &mut assigned)?;
            let target_name = platoon
                .target_name
                .as_deref()
                .ok_or_else(|| err(format!("platoon {} requires target_name", platoon.id.0)))?;
            let &(target_side, target) = named(names, target_name)?;
            let position = match platoon.settings.mission {
                MissionKind::Raid => {
                    if target_side != 1 - snapshot.side {
                        return Err(err(format!("Raid target {target_name:?} must be hostile")));
                    }
                    snapshot
                        .current_contacts()
                        .find(|contact| contact.id == target)
                        .map(|contact| contact.position)
                        .ok_or_else(|| {
                            err(format!(
                                "Raid target {target_name:?} requires a current legal contact"
                            ))
                        })?
                }
                MissionKind::Defend => {
                    if target_side != snapshot.side {
                        return Err(err(format!("Defend target {target_name:?} must be owned")));
                    }
                    snapshot
                        .own(target)
                        .filter(|unit| {
                            unit.active
                                && unit.health > 0.0
                                && unit.role != UnitRole::Combat
                                && unit.speed == 0.0
                        })
                        .map(|unit| unit.position)
                        .ok_or_else(|| {
                            err(format!(
                                "Defend target {target_name:?} must be a living active stationary own noncombat asset"
                            ))
                        })?
                }
                _ => unreachable!("team mission checked above"),
            };
            if !platoon.objective_region.contains(position) {
                return Err(err(format!(
                    "platoon {} target {target_name:?} is outside its objective_region",
                    platoon.id.0
                )));
            }
            let mut settings = platoon.settings.clone();
            settings.target = Some(target);
            platoons.push(PlatoonSpec {
                id: platoon.id,
                settings,
                members,
                priority: platoon.priority,
                objective_region: platoon.objective_region,
                assembly_region: platoon.assembly_region,
                desired_combat_value: platoon.desired_combat_value,
            });
        }
        let reserve = resolve_members(&self.reserve, names, snapshot, &mut assigned)?;
        for unit in snapshot
            .units
            .iter()
            .filter(|unit| unit.active && unit.health > 0.0 && unit.role == UnitRole::Combat)
        {
            if !assigned.contains(&unit.id) {
                return Err(err(format!(
                    "own living combat unit {} is missing a platoon or reserve assignment",
                    unit.id.0
                )));
            }
        }
        let config = TeamConfig {
            schema_version: self.schema_version,
            platoons,
            reserve,
            reserve_region: self.reserve_region,
            allocation: self.allocation,
            operations_interval: self.operations_interval,
            budget: self.budget,
        };
        config
            .validate()
            .map_err(|error| err(format!("invalid team configuration: {error}")))?;
        Ok(config)
    }
}

fn require_map_center(
    name: &str,
    region: Region,
    snapshot: &ActorSnapshot,
) -> Result<(), AdapterError> {
    if !region.center.finite() || region.center.clamp(snapshot.map_size) != region.center {
        return Err(err(format!("{name} center must be inside the map")));
    }
    Ok(())
}

fn named<'a>(
    names: &'a BTreeMap<String, (u8, UnitId)>,
    name: &str,
) -> Result<&'a (u8, UnitId), AdapterError> {
    if name.trim().is_empty() {
        return Err(err("team spawn name must not be empty"));
    }
    names
        .get(name)
        .ok_or_else(|| err(format!("unknown team spawn name {name:?}")))
}

fn resolve_members(
    members: &[String],
    names: &BTreeMap<String, (u8, UnitId)>,
    snapshot: &ActorSnapshot,
    assigned: &mut BTreeSet<UnitId>,
) -> Result<Vec<UnitId>, AdapterError> {
    members
        .iter()
        .map(|name| {
            let &(side, id) = named(names, name)?;
            if side != snapshot.side {
                return Err(err(format!("team member {name:?} must be owned")));
            }
            if !snapshot.own(id).is_some_and(|unit| {
                unit.active && unit.health > 0.0 && unit.role == UnitRole::Combat
            }) {
                return Err(err(format!(
                    "team member {name:?} must be a living active own combat unit"
                )));
            }
            if !assigned.insert(id) {
                return Err(err(format!(
                    "duplicate team assignment for {name:?} (unit {})",
                    id.0
                )));
            }
            Ok(id)
        })
        .collect()
}
