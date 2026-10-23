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
    /// Effective ground sight radii disclosed by the adapter for owned units.
    /// Missing is unknown; a present zero is a known zero radius.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_sight_ranges: BTreeMap<UnitId, f32>,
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
            own_sight_ranges: BTreeMap::new(),
        }
    }
    pub fn current_contacts(&self) -> impl Iterator<Item = &Contact> {
        self.contacts.iter().filter(|c| c.current())
    }
    pub fn profile_for_contact(&self, c: &Contact) -> Option<&UnitProfile> {
        self.profiles.get(c.identity.as_ref()?)
    }
    pub fn own(&self, id: UnitId) -> Option<&OwnUnit> {
        self.units.iter().find(|u| u.id == id)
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
        for (id, sight) in &self.own_sight_ranges {
            if !ids.contains(id) || !sight.is_finite() || *sight < 0.0 {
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
