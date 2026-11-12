use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    LineOfSight,
    Radar,
    Sonar,
    Ghost,
    Remembered,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub id: UnitId,
    pub position: Point2,
    pub identity: Option<String>,
    pub health_fraction: Option<f32>,
    pub visibility: Visibility,
    pub age_seconds: f32,
    pub position_error: f32,
}
impl Contact {
    pub fn current(&self) -> bool {
        matches!(
            self.visibility,
            Visibility::LineOfSight | Visibility::Radar | Visibility::Sonar
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitRole {
    Combat,
    Factory,
    Builder,
    /// Stationary, non-producing structure (a radar tower, or an armed static
    /// defense that fires on its own): never a platoon member, never given
    /// movement orders and never a mobile-combat loss or arrival obligation.
    Structure,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitProfile {
    pub name: String,
    pub health: f32,
    pub cost: ResourceAmount,
    pub build_time: f64,
    pub build_power: f64,
    pub speed: f32,
    pub range: f32,
    pub damage: f32,
    pub role: UnitRole,
    pub build_options: Vec<String>,
    /// Optional physical facts. Zero values mean unknown for legacy profiles.
    #[serde(default, skip_serializing_if = "CombatProfile::is_default")]
    pub combat: CombatProfile,
}
/// Simulator-independent physical facts for deterministic tactical execution.
/// These are nominal catalog values, not estimates of damage actually delivered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CombatProfile {
    pub radius: f32,
    /// Sum of standard damage * burst * projectiles / reload across weapons.
    pub nominal_dps: f32,
    /// Largest native weapon impact radius, in world distance units.
    pub splash_radius: f32,
    pub turn_rate_degrees: f32,
    pub reverse_speed: f32,
    /// Explicitly known native ground/surface kinematics. False also covers
    /// unknown legacy profiles; aircraft must not use a ground-drive forecast.
    #[serde(skip_serializing_if = "false_fact")]
    pub ground_movement: bool,
    /// Nominal catalog acceleration and braking in world units/second squared.
    #[serde(skip_serializing_if = "zero_fact")]
    pub acceleration: f32,
    #[serde(skip_serializing_if = "zero_fact")]
    pub braking: f32,
    #[serde(skip_serializing_if = "false_fact")]
    pub turn_in_place: bool,
    /// Native turn-in-place gate in degrees; zero means unknown for old profiles.
    #[serde(skip_serializing_if = "zero_fact")]
    pub turn_in_place_angle_limit: f32,
    /// Primary damaging weapon has a fixed mount, restricted firing cone or physical yaw limit.
    pub front_limited: bool,
    /// Fastest damaging shot's launch-to-impact seconds at maximum range;
    /// zero means hitscan or unknown, never a safe slow shot.
    #[serde(skip_serializing_if = "zero_fact")]
    pub shot_flight_seconds: f32,
    /// Strongest damaging mount is an unguided, non-hitscan Cannon with gravity.
    #[serde(skip_serializing_if = "false_fact")]
    pub primary_ballistic: bool,
    /// Native enforced high arc for that primary ballistic mount.
    #[serde(skip_serializing_if = "false_fact")]
    pub primary_high_trajectory: bool,
    /// Height-aware reach facts for the strongest damaging mount. Present only
    /// when that mount uses the height-aware range model, so every historical
    /// catalog profile is unchanged and an older reader rejects the unknown
    /// block. The scalar `UnitProfile::range` is never replaced by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range_envelope: Option<crate::range_envelope::PrimaryRangeEnvelope>,
    /// Native unit aim point above public ground (collision mid-height), when
    /// disclosed by an adapter using height-aware range. Missing is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim_height: Option<f32>,
    /// Catalog footprint (cells) of a non-mobile building, when an adapter discloses it. The scalar `radius` is a
    /// movement/collision circle that does not enclose a rectangular footprint; missing is unknown, never "none".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub static_footprint: Option<crate::static_footprint::StaticFootprint>,
    /// Adapter-certified stationary definition with a complete EMPTY weapon
    /// list and immutable definition for the full entity identity. Absence is
    /// unknown; this says nothing about death effects, production or body shape.
    #[serde(skip_serializing_if = "false_fact")]
    pub immutable_unarmed_static: bool,
}
impl CombatProfile {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
    fn valid(&self) -> bool {
        [
            self.radius,
            self.nominal_dps,
            self.splash_radius,
            self.turn_rate_degrees,
            self.reverse_speed,
            self.acceleration,
            self.braking,
            self.turn_in_place_angle_limit,
            self.shot_flight_seconds,
        ]
        .into_iter()
        .all(|v| v.is_finite() && v >= 0.0)
            && self.range_envelope.is_none_or(|envelope| envelope.valid())
            && self.aim_height.is_none_or(f32::is_finite)
            && self.static_footprint.is_none_or(|f| f.valid())
    }
}
fn zero_fact(value: &f32) -> bool {
    *value == 0.0
}
fn false_fact(value: &bool) -> bool {
    !*value
}

/// Legal own-unit pose and optional realized motion over the preceding native
/// 1/30-second observation interval. Absent velocity is unknown, not stationary.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnKinematics {
    /// Hull heading in radians; forward is (cos(heading), sin(heading)).
    pub heading: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realized_velocity: Option<Point2>,
}
/// Signed native drive-speed bounds, independent of collision-constrained
/// realized displacement. Missing bounds remain unknown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriveSpeedInterval {
    pub lower: f32,
    pub upper: f32,
}
/// Optional own-only native locomotion supplement. `braking_only` certifies
/// the observed native no-route/no-pursuit state, including exclusion of
/// automatic acquisition. It alone does not prove stationary drive.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnGroundMotion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive_speed: Option<DriveSpeedInterval>,
    /// Current public native own route head. It is not a reconstruction of a
    /// preceding drive command and does not determine internal drive speed.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub route_destination:Option<Point2>,
    pub braking_only: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnUnit {
    pub id: UnitId,
    pub definition: String,
    pub position: Point2,
    pub health: f32,
    pub max_health: f32,
    pub active: bool,
    pub role: UnitRole,
    pub range: f32,
    pub speed: f32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorSnapshot {
    pub schema_version: u32,
    pub tick: Tick,
    pub side: u8,
    pub map_size: Point2,
    pub resources: ResourceAmount,
    pub units: Vec<OwnUnit>,
    pub contacts: Vec<Contact>,
    pub profiles: BTreeMap<String, UnitProfile>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_kinematics: BTreeMap<UnitId, OwnKinematics>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_ground_motion: BTreeMap<UnitId, OwnGroundMotion>,
    /// Current complete native occupied-cell bounds for already disclosed OWN static units.
    /// Absent entries are unknown; nominal collision circles keep their reported centers.
    #[serde(default,skip_serializing_if="BTreeMap::is_empty")]
    pub own_static_occupancy:BTreeMap<UnitId,crate::OwnStaticOccupancy>,
    /// Explicit native same-cell/direct-goal router contract; absent is unknown.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub own_route_grid:Option<crate::OwnRouteGrid>,
    #[serde(default,skip_serializing_if="BTreeMap::is_empty")]
    pub own_ground_updates:BTreeMap<UnitId,crate::OwnGroundUpdate>,
    /// Effective ground sight radii disclosed by the adapter for owned units.
    /// Missing is unknown; a present zero is a known zero radius.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_sight_ranges: BTreeMap<UnitId, f32>,
    /// Immutable public map facts. Missing means unknown, not flat/open terrain.
    /// Native adapters validate the shared map once before polling; tactical
    /// services validate their immutable borrowed context before geometry queries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_terrain: Option<std::sync::Arc<TerrainKnowledge>>,
    /// Actual movement classes of owned units; absent entries remain unknown.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_movement_classes: BTreeMap<UnitId, String>,
    /// Catalog movement classes for legally known definitions (owned units,
    /// build options and disclosed contact identities). Absence means unknown.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub known_movement_classes: BTreeMap<String, String>,
    /// Immutable public map feature footprints (ACH-1219). Absent is UNKNOWN (legacy), never "no blockers".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_static_blockers:
        Option<std::sync::Arc<crate::static_blockers::StaticBlockerInventory>>,
}
impl ActorSnapshot {
    pub fn empty(side: u8, tick: Tick, map_size: Point2) -> Self {
        Self {
            schema_version: 1,
            tick,
            side,
            map_size,
            resources: ResourceAmount::default(),
            units: vec![],
            contacts: vec![],
            profiles: BTreeMap::new(),
            own_kinematics: BTreeMap::new(),
            own_ground_motion: BTreeMap::new(),
            own_static_occupancy:BTreeMap::new(),
            own_route_grid:None,
            own_ground_updates:BTreeMap::new(),
            own_sight_ranges: BTreeMap::new(),
            known_terrain: None,
            own_movement_classes: BTreeMap::new(),
            known_movement_classes: BTreeMap::new(),
            known_static_blockers: None,
        }
    }
    pub fn current_contacts(&self) -> impl Iterator<Item = &Contact> {
        self.contacts.iter().filter(|c| c.current())
    }
    pub fn profile_for_contact(&self, c: &Contact) -> Option<&UnitProfile> {
        self.profiles.get(c.identity.as_ref()?)
    }
    pub fn own(&self, id: UnitId) -> Option<&OwnUnit> {
        crate::stage_profile::count(crate::stage_profile::Counter::OwnLookups, 1);
        // Valid observations have unique IDs and sources usually order them.
        // A binary-search hit is the actual current unit even in a reordered
        // public vector. On a miss, scan so arbitrary ordering remains valid.
        self.units.binary_search_by_key(&id, |u| u.id).ok()
            .and_then(|index| self.units.get(index))
            .filter(|unit| unit.id == id)
            .or_else(|| self.units.iter().find(|u| u.id == id))
    }
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(CoreError::UnsupportedSchema);
        }
        let in_map = |p: Point2| {
            p.finite()
                && p.x >= 0.0
                && p.z >= 0.0
                && p.x <= self.map_size.x
                && p.z <= self.map_size.z
        };
        if self.side > 1
            || !self.map_size.finite()
            || self.map_size.x <= 0.0
            || self.map_size.z <= 0.0
            || !self.resources.valid()
        {
            return Err(CoreError::InvalidInput);
        }
        let mut ids = std::collections::BTreeSet::new();
        for u in &self.units {
            if !ids.insert(u.id)
                || !in_map(u.position)
                || !u.health.is_finite()
                || !u.max_health.is_finite()
                || u.health < 0.0
                || u.max_health <= 0.0
                || u.health > u.max_health + 0.01
                || !u.range.is_finite()
                || u.range < 0.0
                || !u.speed.is_finite()
                || u.speed < 0.0
            {
                return Err(CoreError::InvalidInput);
            }
        }
        if self.own_ground_updates.len()>4096 || self.own_ground_updates.iter().any(|(id,f)|!f.valid_for(self,*id)){return Err(CoreError::InvalidInput);}
        if self.own_route_grid.is_some_and(|g|!g.valid_for(self.map_size)){return Err(CoreError::InvalidInput);}
        if self.own_static_occupancy.len()>4096 || self.own_static_occupancy.iter().any(|(id,f)|!f.valid_for(self,*id)) {
            return Err(CoreError::InvalidInput);
        }
        for (id, sight) in &self.own_sight_ranges {
            if !ids.contains(id) || !sight.is_finite() || *sight < 0.0 {
                return Err(CoreError::InvalidInput);
            }
        }
        if self
            .known_terrain
            .as_ref()
            .is_some_and(|terrain| terrain.schema_version != 1 || terrain.map_size != self.map_size)
        {
            return Err(CoreError::InvalidInput);
        }
        if let Some(blockers) = &self.known_static_blockers {
            if blockers.map_size != self.map_size {
                return Err(CoreError::InvalidInput);
            }
            blockers.validate()?;
        }
        for (id, class) in &self.own_movement_classes {
            if !ids.contains(id) || class.trim().is_empty() {
                return Err(CoreError::InvalidInput);
            }
        }
        for (name, class) in &self.known_movement_classes {
            if !self.profiles.contains_key(name) || class.trim().is_empty() {
                return Err(CoreError::InvalidInput);
            }
        }
        for (id, motion) in &self.own_kinematics {
            if !ids.contains(id)
                || !motion.heading.is_finite()
                || motion
                    .realized_velocity
                    .is_some_and(|velocity| !velocity.finite())
            {
                return Err(CoreError::InvalidInput);
            }
        }
        for (id, motion) in &self.own_ground_motion {
            if !ids.contains(id) || motion.route_destination.is_some_and(|p|!p.finite()) || motion.drive_speed.is_some_and(|speed| {
                !speed.lower.is_finite() || !speed.upper.is_finite() || speed.lower>speed.upper
            }) { return Err(CoreError::InvalidInput); }
        }
        for c in &self.contacts {
            if !ids.insert(c.id)
                || !c.position.finite()
                || c.health_fraction
                    .is_some_and(|h| !h.is_finite() || !(0.0..=1.0).contains(&h))
                || !c.age_seconds.is_finite()
                || c.age_seconds < 0.0
                || !c.position_error.is_finite()
                || c.position_error < 0.0
            {
                return Err(CoreError::InvalidInput);
            }
        }
        for p in self.profiles.values() {
            if !p.health.is_finite()
                || p.health <= 0.0
                || !p.cost.valid()
                || !p.build_time.is_finite()
                || p.build_time < 0.0
                || !p.build_power.is_finite()
                || p.build_power < 0.0
                || !p.speed.is_finite()
                || p.speed < 0.0
                || !p.range.is_finite()
                || p.range < 0.0
                || !p.damage.is_finite()
                || p.damage < 0.0
                || !p.combat.valid()
            {
                return Err(CoreError::InvalidInput);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "observation_lookup_tests.rs"]
mod lookup_tests;
