//! Conservative risk inputs from the actor view and immutable public sources.
//! Expected cover is qualified potential, never a claim about shots or kills.
use super::{RiskCover, RiskPoint, RiskThreat};
use ach_core::*;
use minibar::{
    CompiledMap, UnitDef, WeaponDef, WorldCatalog,
    range_envelope::{TargetKind, horizontal_reach},
};
use std::sync::Arc;

#[path = "commitment_facts.rs"]
mod commitment_facts;
pub use commitment_facts::{CommitmentAsset, CommitmentExposure, CommitmentExposureKind};

const MAX_CONTACTS: usize = 128;
const MAX_OWN: usize = 512;
const MAX_COVER_UNITS: usize = 32;
const MAX_WEAPONS: usize = 64;
const MAX_COVER_CHECKS: usize = 4096;

#[derive(Clone, Debug)]
pub struct ConstructionRiskObservation {
    pub threats: Vec<RiskThreat>,
    pub threat_salvo_bounds: Vec<f64>,
    pub cover: Vec<RiskCover>,
    pub self_dps: f64,
    pub self_range: f32,
    pub anonymous_range_bound: f32,
    pub anonymous_worst_dps_bound: f64,
    pub anonymous_health_bound: f64,
    pub anonymous_salvo_bound: f64,
    pub cover_checks: usize,
    pub cover_budget_exhausted: bool,
}
#[derive(Clone, Copy)]
struct FireBox {
    id: Option<UnitId>,
    min: Point2,
    max: Point2,
    bottom: f32,
    top: f32,
}
struct HeightCell {
    min: Point2,
    max: Point2,
    top: f32,
}

pub struct ConstructionRiskObserver {
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
    heights: Vec<HeightCell>,
    features: Vec<FireBox>,
    min_height: f32,
    max_height: f32,
    anonymous_range: f32,
    anonymous_dps: f64,
    anonymous_health: f64,
    anonymous_salvo: f64,
    valid: bool,
}
impl ConstructionRiskObserver {
    pub fn new(map: Arc<CompiledMap>, catalog: Arc<WorldCatalog>) -> Self {
        let grid = &map.heights;
        let decoded = grid
            .samples
            .iter()
            .map(|sample| grid.offset + f32::from(*sample) * grid.scale)
            .collect::<Vec<_>>();
        let min_height = decoded.iter().copied().fold(f32::INFINITY, f32::min);
        let max_height = decoded.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let valid = map.width.is_finite()
            && map.depth.is_finite()
            && map.width > 0.
            && map.depth > 0.
            && grid.cols >= 2
            && grid.rows >= 2
            && grid.cols as usize * grid.rows as usize == decoded.len()
            && decoded.len() <= 1_048_576
            && decoded.iter().all(|h| h.is_finite())
            && grid.step_x.is_finite()
            && grid.step_x > 0.
            && grid.step_z.is_finite()
            && grid.step_z > 0.
            && catalog.definitions().len() <= 4096
            && catalog
                .definitions()
                .iter()
                .all(|d| d.weapons.len() <= MAX_WEAPONS)
            && map.static_blockers.len() <= 2048;
        let mut heights = vec![];
        if valid {
            for row in 0..grid.rows - 1 {
                for col in 0..grid.cols - 1 {
                    let index = (row * grid.cols + col) as usize;
                    let top = [
                        decoded[index],
                        decoded[index + 1],
                        decoded[index + grid.cols as usize],
                        decoded[index + grid.cols as usize + 1],
                    ]
                    .into_iter()
                    .fold(f32::NEG_INFINITY, f32::max);
                    heights.push(HeightCell {
                        min: Point2::new(
                            if col == 0 {
                                0.
                            } else {
                                grid.origin_x + col as f32 * grid.step_x
                            },
                            if row == 0 {
                                0.
                            } else {
                                grid.origin_z + row as f32 * grid.step_z
                            },
                        ),
                        max: Point2::new(
                            if col + 2 == grid.cols {
                                map.width
                            } else {
                                grid.origin_x + (col + 1) as f32 * grid.step_x
                            },
                            if row + 2 == grid.rows {
                                map.depth
                            } else {
                                grid.origin_z + (row + 1) as f32 * grid.step_z
                            },
                        ),
                        top,
                    });
                }
            }
        }
        let features = if valid {
            map.static_blockers
                .iter()
                .filter(|b| b.blocks_fire)
                .map(|b| FireBox {
                    id: None,
                    min: Point2::new(b.min_x, b.min_z),
                    max: Point2::new(b.max_x, b.max_z),
                    bottom: b.y.min(map.ground_height(b.x, b.z)),
                    top: if b.fire_height > 0. {
                        b.y + b.fire_height
                    } else {
                        f32::MAX
                    },
                })
                .collect()
        } else {
            vec![]
        };
        let mut observer = Self {
            map,
            catalog,
            heights,
            features,
            min_height,
            max_height,
            anonymous_range: 0.,
            anonymous_dps: 0.,
            anonymous_health: 1.,
            anonymous_salvo: 0.,
            valid,
        };
        observer.prepare_bounds();
        observer
    }

    fn prepare_bounds(&mut self) {
        if !self.valid {
            return;
        }
        let ground = self
            .catalog
            .definitions()
            .iter()
            .filter(|d| d.flight.is_none())
            .collect::<Vec<_>>();
        let max_flank = ground.iter().map(|d| max_flank(d)).fold(1., f64::max);
        let lowest_aim = ground
            .iter()
            .map(|d| d.movement.collision_mid_y())
            .fold(0., f32::min);
        for unit in self.catalog.definitions() {
            self.anonymous_health = self.anonymous_health.max(f64::from(unit.health));
            let mut dps = 0.;
            let mut salvo = 0.;
            for weapon in &unit.weapons {
                if !automatic(weapon) || !ground.iter().any(|d| compatible(weapon, d)) {
                    continue;
                }
                if weapon.reload <= 0. {
                    self.valid = false;
                    return;
                }
                let damage = weapon
                    .damage_by_armor
                    .values()
                    .copied()
                    .fold(weapon.damage, f32::max)
                    .max(0.);
                let alpha = f64::from(damage)
                    * f64::from(weapon.burst)
                    * f64::from(weapon.projectiles)
                    * max_flank;
                salvo += alpha;
                dps += alpha / f64::from(weapon.reload);
                self.anonymous_range = self.anonymous_range.max(self.range_bound(
                    unit,
                    weapon,
                    self.min_height + lowest_aim,
                ));
            }
            self.anonymous_dps = self.anonymous_dps.max(dps);
            self.anonymous_salvo = self.anonymous_salvo.max(salvo);
        }
        self.valid = self.anonymous_range.is_finite()
            && self.anonymous_dps.is_finite()
            && self.anonymous_salvo.is_finite()
            && self.anonymous_health.is_finite();
    }

    /// The source can stand at any public height when its position is uncertain.
    /// Unit-cylinder and position/ballistic reach are both bounded, plus splash
    /// and the muzzle's possible horizontal offset from the contact center.
    fn range_bound(&self, unit: &UnitDef, weapon: &WeaponDef, target_y: f32) -> f32 {
        let origin = weapon
            .firing_origin
            .unwrap_or([0., unit.movement.collision_mid_y(), 0.]);
        let source_y = self.max_height + origin[1];
        horizontal_reach(weapon, source_y, target_y, TargetKind::Position)
            .max(horizontal_reach(
                weapon,
                source_y,
                target_y,
                TargetKind::Unit,
            ))
            .max(weapon.range)
            + weapon.area_of_effect.max(0.)
            + origin[0].hypot(origin[2])
    }

    pub fn observe(
        &self,
        s: &ActorSnapshot,
        builder: UnitId,
        project_definition: &str,
        site: Point2,
    ) -> Result<ConstructionRiskObservation, CoreError> {
        if !self.valid
            || s.contacts.len() > MAX_CONTACTS
            || s.units.len() > MAX_OWN
            || !site.finite()
            || site.clamp(s.map_size) != site
            || s.map_size != Point2::new(self.map.width, self.map.depth)
        {
            return Err(CoreError::InvalidInput);
        }
        s.validate()?;
        let own = s
            .own(builder)
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
            .ok_or(CoreError::InvalidTarget)?;
        let builder_def = self
            .catalog
            .get_by_name(&own.definition)
            .ok_or(CoreError::UnknownIdentity)?
            .1;
        let project = self
            .catalog
            .get_by_name(project_definition)
            .ok_or(CoreError::UnknownIdentity)?
            .1;
        if builder_def.flight.is_some() || !project.strategic.is_building {
            return Err(CoreError::InvalidTarget);
        }
        let mut out = ConstructionRiskObservation {
            threats: vec![],
            threat_salvo_bounds: vec![],
            cover: vec![],
            self_dps: 0.,
            self_range: 0.,
            anonymous_range_bound: self.anonymous_range,
            anonymous_worst_dps_bound: self.anonymous_dps,
            anonymous_health_bound: self.anonymous_health,
            anonymous_salvo_bound: self.anonymous_salvo,
            cover_checks: 0,
            cover_budget_exhausted: false,
        };
        let mut targets = vec![];
        let mut uncertain = false;
        for contact in s.current_contacts() {
            let Some(definition) = contact
                .identity
                .as_ref()
                .and_then(|name| self.catalog.get_by_name(name))
                .map(|(_, d)| d)
            else {
                out.threats.push(RiskThreat::Anonymous {
                    position: point(contact.position),
                    position_error: contact.position_error,
                });
                out.threat_salvo_bounds.push(self.anonymous_salvo);
                uncertain = true;
                continue;
            };
            let mut dps = 0.;
            let mut salvo = 0.;
            let mut range = 0_f32;
            for weapon in &definition.weapons {
                if !automatic(weapon) {
                    continue;
                }
                let mut damage = 0_f64;
                let mut target_y = f32::INFINITY;
                for (target, position) in [(builder_def, own.position), (project, site)] {
                    if compatible(weapon, target) {
                        damage = damage.max(
                            f64::from(weapon.damage_against(&target.strategic.armor_class))
                                * max_flank(target),
                        );
                        target_y = target_y.min(
                            self.map.ground_height(position.x, position.z)
                                + target.movement.collision_mid_y(),
                        );
                    }
                }
                if damage <= 0. {
                    continue;
                }
                if weapon.reload <= 0. {
                    return Err(CoreError::InvalidInput);
                }
                let alpha = damage * f64::from(weapon.burst) * f64::from(weapon.projectiles);
                salvo += alpha;
                dps += alpha / f64::from(weapon.reload);
                range =
                    range.max(self.range_bound(definition, weapon, target_y.min(self.min_height)));
            }
            if dps <= 0. && salvo <= 0. {
                continue;
            }
            let health = f64::from(definition.health)
                * f64::from(contact.health_fraction.filter(|h| *h > 0.).unwrap_or(1.));
            out.threats.push(RiskThreat::Known {
                position: point(contact.position),
                position_error: contact.position_error,
                range,
                dps,
                health,
            });
            out.threat_salvo_bounds.push(salvo);
            if contact.visibility != Visibility::LineOfSight
                || contact.position_error > 0.
                || contact.age_seconds > 1. / 30.
                || definition.flight.is_some()
                || definition.weapons.iter().any(|w| w.is_shield)
            {
                uncertain = true;
            }
            targets.push((contact, definition));
        }
        if out.threats.iter().any(|t|matches!(t,RiskThreat::Known{range,dps,health,..} if !range.is_finite()||!dps.is_finite()||!health.is_finite()||*health<=0.))
            ||out.threat_salvo_bounds.iter().any(|s|!s.is_finite()){return Err(CoreError::InvalidInput);}
        if uncertain || targets.is_empty() {
            return Ok(out);
        }
        let boxes = self.fire_boxes(s);
        let mut funds = s.resources;
        let mut candidates = s
            .units
            .iter()
            .filter(|u| u.active && u.health / u.max_health >= 0.8)
            .collect::<Vec<_>>();
        candidates.sort_by_key(|u| (u.id != builder, u.id));
        candidates.truncate(MAX_COVER_UNITS);
        for candidate in candidates {
            let Some(definition) = self
                .catalog
                .get_by_name(&candidate.definition)
                .map(|(_, d)| d)
            else {
                continue;
            };
            let Some(heading) = s.own_kinematics.get(&candidate.id).map(|k| k.heading) else {
                continue;
            };
            let mut dps = 0.;
            let mut range = f32::INFINITY;
            for weapon in &definition.weapons {
                if !automatic(weapon)
                    || weapon.stockpile
                    || weapon.paralyzer
                    || weapon.reload <= 0.
                    || weapon.turret_yaw_speed.is_some_and(|v| v > 0.)
                    || weapon.turret_pitch_speed.is_some_and(|v| v > 0.)
                {
                    continue;
                }
                let cost = ResourceAmount::new(
                    f64::from(weapon.metal_cost)
                        * f64::from(weapon.burst)
                        * f64::from(weapon.projectiles),
                    f64::from(weapon.energy_cost)
                        * f64::from(weapon.burst)
                        * f64::from(weapon.projectiles),
                );
                if !funds.covers(cost) {
                    continue;
                }
                let mut minimum_dps = f64::INFINITY;
                let mut minimum_range = f32::INFINITY;
                let mut qualifies = true;
                for (contact, target) in &targets {
                    if out.cover_checks >= MAX_COVER_CHECKS {
                        out.cover.clear();
                        out.self_dps = 0.;
                        out.self_range = 0.;
                        out.cover_budget_exhausted = true;
                        return Ok(out);
                    }
                    out.cover_checks += 1;
                    let Some(reach) = self.cover_weapon(
                        s, candidate, definition, heading, weapon, contact, target, &boxes,
                    ) else {
                        qualifies = false;
                        break;
                    };
                    minimum_dps = minimum_dps.min(
                        f64::from(weapon.damage_against(&target.strategic.armor_class))
                            * min_flank(target)
                            * f64::from(weapon.burst)
                            * f64::from(weapon.projectiles)
                            / f64::from(weapon.reload),
                    );
                    minimum_range = minimum_range.min(reach);
                }
                if qualifies && minimum_dps > 0. && minimum_dps.is_finite() {
                    funds = ResourceAmount::new(
                        (funds.metal - cost.metal).max(0.),
                        (funds.energy - cost.energy).max(0.),
                    );
                    dps += minimum_dps;
                    range = range.min(minimum_range);
                }
            }
            if dps > 0. && range.is_finite() {
                if candidate.id == builder {
                    out.self_dps = dps;
                    out.self_range = range;
                } else {
                    out.cover.push(RiskCover {
                        position: point(candidate.position),
                        range,
                        dps,
                    });
                }
            }
        }
        Ok(out)
    }

    #[expect(clippy::too_many_arguments, reason = "The firing gate binds one source weapon, own pose, target, and intervening geometry.")]
    fn cover_weapon(
        &self,
        s: &ActorSnapshot,
        own: &OwnUnit,
        definition: &UnitDef,
        heading: f32,
        weapon: &WeaponDef,
        contact: &Contact,
        target: &UnitDef,
        boxes: &[FireBox],
    ) -> Option<f32> {
        if !compatible(weapon, target) || weapon.damage_against(&target.strategic.armor_class) <= 0.
        {
            return None;
        }
        let local = weapon
            .firing_origin
            .unwrap_or([0., definition.movement.collision_mid_y(), 0.]);
        let origin = Point2::new(
            own.position.x + heading.cos() * local[2] - heading.sin() * local[0],
            own.position.z + heading.sin() * local[2] + heading.cos() * local[0],
        );
        let source_y = self.map.ground_height(own.position.x, own.position.z) + local[1];
        let target_y = self
            .map
            .ground_height(contact.position.x, contact.position.z)
            + target.movement.collision_mid_y();
        let reach = (horizontal_reach(weapon, source_y, target_y, TargetKind::Unit)
            - local[0].hypot(local[2]))
        .max(0.);
        if own.position.distance(contact.position) > reach {
            return None;
        }
        let dx = contact.position.x - origin.x;
        let dz = contact.position.z - origin.z;
        let dy = target_y - source_y;
        let yaw = (dz.atan2(dx) - heading)
            .sin()
            .atan2((dz.atan2(dx) - heading).cos())
            .abs();
        if weapon
            .turret_yaw_limit_degrees
            .is_some_and(|limit| yaw > limit.to_radians())
            || (!weapon.turret && yaw > weapon.fire_tolerance.max(0.001))
        {
            return None;
        }
        let half = if weapon.turret {
            weapon.max_angle_difference.map(|a| a.to_radians() * 0.5)
        } else {
            Some(weapon.fire_tolerance.max(0.001))
        };
        if let Some(half) = half {
            let axis = if weapon.turret {
                weapon.main_direction.unwrap_or([0., 0., 1.])
            } else {
                [0., 0., 1.]
            };
            let world = [
                axis[2] * heading.cos() - axis[0] * heading.sin(),
                axis[1],
                axis[2] * heading.sin() + axis[0] * heading.cos(),
            ];
            let length = (dx * dx + dy * dy + dz * dz).sqrt();
            let axis_length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
            if length <= 0.
                || axis_length <= 0.
                || (dx * world[0] + dy * world[1] + dz * world[2]) / (length * axis_length)
                    < half.cos()
            {
                return None;
            }
        }
        if !origin.finite()
            || origin.clamp(s.map_size) != origin
            || !self.terrain_line_clear(origin, contact.position, source_y, target_y)
        {
            return None;
        }
        if boxes
            .iter()
            .filter(|body| body.id != Some(own.id) && body.id != Some(contact.id))
            .any(|body| {
                interval(origin, contact.position, body.min, body.max).is_some_and(|(a, b)| {
                    let lo = height(source_y, target_y, a).min(height(source_y, target_y, b));
                    let hi = height(source_y, target_y, a).max(height(source_y, target_y, b));
                    lo <= body.top && hi >= body.bottom
                })
            })
        {
            return None;
        }
        Some(reach)
    }

    fn terrain_line_clear(&self, from: Point2, to: Point2, source_y: f32, target_y: f32) -> bool {
        let grid = &self.map.heights;
        let cols = grid.cols - 1;
        let rows = grid.rows - 1;
        let col0 = ((((from.x.min(to.x) - grid.origin_x) / grid.step_x).ceil() - 1.).max(0.)
            as u32)
            .min(cols - 1);
        let row0 = ((((from.z.min(to.z) - grid.origin_z) / grid.step_z).ceil() - 1.).max(0.)
            as u32)
            .min(rows - 1);
        let col1 = ((((from.x.max(to.x) - grid.origin_x) / grid.step_x).floor()).max(0.) as u32)
            .min(cols - 1);
        let row1 = ((((from.z.max(to.z) - grid.origin_z) / grid.step_z).floor()).max(0.) as u32)
            .min(rows - 1);
        for row in row0..=row1 {
            for col in col0..=col1 {
                let cell = &self.heights[(row * cols + col) as usize];
                if interval(from, to, cell.min, cell.max).is_some_and(|(a, b)| {
                    cell.top
                        >= height(source_y, target_y, a).min(height(source_y, target_y, b)) - 0.001
                }) {
                    return false;
                }
            }
        }
        true
    }

    fn fire_boxes(&self, s: &ActorSnapshot) -> Vec<FireBox> {
        let mut boxes = self.features.clone();
        let mut append = |id, definition: &UnitDef, position: Point2, error: f32| {
            if !definition.strategic.is_building || !definition.movement.blocks_fire {
                return;
            }
            let half = (definition.strategic.footprint[0].max(definition.strategic.footprint[1])
                as f32
                * 8.)
                .max(definition.movement.radius)
                + error;
            let ground = self.map.ground_height(position.x, position.z);
            let (bottom, top) = definition.movement.collision_vertical_bounds(ground);
            boxes.push(FireBox {
                id: Some(id),
                min: Point2::new(position.x - half, position.z - half),
                max: Point2::new(position.x + half, position.z + half),
                bottom: bottom.min(ground),
                top,
            });
        };
        for own in &s.units {
            if let Some((_, definition)) = self.catalog.get_by_name(&own.definition) {
                append(own.id, definition, own.position, 0.);
            }
        }
        for contact in s.current_contacts() {
            if let Some((_, definition)) = contact
                .identity
                .as_ref()
                .and_then(|name| self.catalog.get_by_name(name))
            {
                append(
                    contact.id,
                    definition,
                    contact.position,
                    contact.position_error,
                );
            }
        }
        boxes
    }
}

fn point(p: Point2) -> RiskPoint {
    RiskPoint::new(p.x, p.z)
}
fn automatic(w: &WeaponDef) -> bool {
    w.range > 0.
        && !w.manual_fire
        && !w.is_shield
        && w.interceptor == 0
        && (w.damage > 0. || w.damage_by_armor.values().any(|d| *d > 0.))
}
fn compatible(w: &WeaponDef, target: &UnitDef) -> bool {
    w.only_target_categories.is_empty()
        || w.only_target_categories.iter().any(|allowed| {
            target
                .strategic
                .target_categories
                .iter()
                .any(|category| allowed.eq_ignore_ascii_case(category))
        })
}
fn max_flank(d: &UnitDef) -> f64 {
    if d.strategic.flanking.mode == 0 {
        1.
    } else {
        f64::from(
            d.strategic
                .flanking
                .max_damage
                .max(d.strategic.flanking.min_damage),
        )
        .max(1.)
    }
}
fn min_flank(d: &UnitDef) -> f64 {
    if d.strategic.flanking.mode == 0 {
        1.
    } else {
        f64::from(
            d.strategic
                .flanking
                .min_damage
                .min(d.strategic.flanking.max_damage),
        )
        .clamp(0., 1.)
    }
}
fn height(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn interval(a: Point2, b: Point2, min: Point2, max: Point2) -> Option<(f32, f32)> {
    let mut enter = 0_f32;
    let mut leave = 1_f32;
    for (start, delta, lo, hi) in [
        (a.x, b.x - a.x, min.x, max.x),
        (a.z, b.z - a.z, min.z, max.z),
    ] {
        if delta == 0. {
            if start < lo || start > hi {
                return None;
            }
        } else {
            let x = (lo - start) / delta;
            let y = (hi - start) / delta;
            enter = enter.max(x.min(y));
            leave = leave.min(x.max(y));
            if enter > leave {
                return None;
            }
        }
    }
    Some((enter, leave))
}
