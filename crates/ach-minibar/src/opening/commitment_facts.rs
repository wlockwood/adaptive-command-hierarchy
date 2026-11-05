//! Actor-legal priority facts, not safety or interception certificates.
//! Child of construction_risk_facts: reuse its validated public height bounds.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug)]
pub struct CommitmentAsset {
    pub unit: UnitId,
    pub approach_radius: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommitmentExposureKind {
    ObservedQuiet,
    Threatened,
    Uncertain,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommitmentExposure {
    pub kind: CommitmentExposureKind,
    pub contact: Option<UnitId>,
    pub reason: String,
}
fn exposure(
    kind: CommitmentExposureKind,
    contact: Option<UnitId>,
    reason: &str,
) -> CommitmentExposure {
    CommitmentExposure {
        kind,
        contact,
        reason: reason.into(),
    }
}
fn valid_reach_source(unit: &UnitDef) -> bool {
    [
        unit.movement.max_speed,
        unit.movement.radius,
        unit.movement.height,
        unit.strategic.build_distance,
    ]
    .into_iter()
    .all(|v| v.is_finite() && v >= 0.)
        && unit.movement.collision_mid_y.is_none_or(f32::is_finite)
        && unit.weapons.iter().all(|w| {
            [
                w.damage,
                w.range,
                w.reload,
                w.area_of_effect,
                w.projectile_speed,
                w.projectile_gravity,
            ]
            .into_iter()
            .all(|v| v.is_finite() && v >= 0.)
                && w.damage_by_armor
                    .values()
                    .all(|v| v.is_finite() && *v >= 0.)
                && w.firing_origin
                    .is_none_or(|o| o.into_iter().all(f32::is_finite))
                && w.height_mod.is_none_or(|v| v.is_finite() && v >= 0.)
                && w.cylinder_targeting
                    .is_none_or(|v| v.is_finite() && (0.0..=128.0).contains(&v))
                && w.height_boost_factor.is_none_or(f32::is_finite)
        })
}
impl ConstructionRiskObserver {
    /// All-mount reach plus finite stale-contact travel and one supply interval
    /// of lookahead. No native query, occlusion test or future coverage credit.
    pub fn commitment_exposure(
        &self,
        s: &ActorSnapshot,
        assets: &[CommitmentAsset],
    ) -> Result<BTreeMap<UnitId, CommitmentExposure>, CoreError> {
        s.validate()?;
        if assets.len() > 32
            || assets.iter().map(|a| a.unit).collect::<BTreeSet<_>>().len() != assets.len()
            || assets
                .iter()
                .any(|a| a.unit.0 == 0 || !a.approach_radius.is_finite() || a.approach_radius < 0.)
        {
            return Err(CoreError::InvalidInput);
        }
        let uncertain = |contact, reason: &str| {
            assets
                .iter()
                .map(|a| {
                    (
                        a.unit,
                        exposure(CommitmentExposureKind::Uncertain, contact, reason),
                    )
                })
                .collect()
        };
        if !self.valid
            || s.contacts.len() > 128
            || s.map_size != Point2::new(self.map.width, self.map.depth)
        {
            return Ok(uncertain(None, "public_source_or_contact_bound"));
        }
        let mut out = assets
            .iter()
            .map(|a| {
                (
                    a.unit,
                    exposure(
                        CommitmentExposureKind::ObservedQuiet,
                        None,
                        "no_observed_threat_within_source_bound",
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for asset in assets {
            if !s.own(asset.unit).is_some_and(|u| u.active && u.health > 0.) {
                out.insert(
                    asset.unit,
                    exposure(CommitmentExposureKind::Uncertain, None, "asset_unavailable"),
                );
                continue;
            }
            // Validate the own source even when there are no enemy contacts.
            // Empty observations cannot make missing/malformed identity quiet.
            let own = s.own(asset.unit).expect("validated live asset above");
            let source = self.catalog.get_by_name(&own.definition).map(|(_, d)| d);
            if source
                .is_none_or(|d| !valid_reach_source(d) || d.strategic.target_categories.is_empty())
            {
                out.insert(
                    asset.unit,
                    exposure(
                        CommitmentExposureKind::Uncertain,
                        None,
                        "unknown_asset_source_or_taxonomy",
                    ),
                );
            }
        }
        // A known remembered source is not made globally unknown merely for
        // being old. Its source speed expands its possible-position disk.
        for contact in &s.contacts {
            let Some(source) = contact
                .identity
                .as_ref()
                .and_then(|name| self.catalog.get_by_name(name))
                .map(|(_, d)| d)
            else {
                return Ok(uncertain(Some(contact.id), "anonymous_or_unknown_source"));
            };
            if source.weapons.len() > 64 {
                return Ok(uncertain(Some(contact.id), "weapon_bound"));
            }
            if !valid_reach_source(source) {
                return Ok(uncertain(Some(contact.id), "malformed_source_reach"));
            }
            let damaging = source
                .weapons
                .iter()
                .any(|w| w.damage > 0. || w.damage_by_armor.values().any(|d| *d > 0.));
            let reclaim = source.strategic.is_builder;
            if !damaging && !reclaim {
                continue;
            }
            let speed = source.movement.max_speed;
            let travel = speed * (contact.age_seconds + 1.) + contact.position_error;
            if !speed.is_finite()
                || speed < 0.
                || !travel.is_finite()
                || travel < 0.
                || source.flight.is_some()
            {
                return Ok(uncertain(
                    Some(contact.id),
                    "unsupported_source_motion_or_flight",
                ));
            }
            if source.weapons.iter().any(|w| {
                (w.damage > 0. || w.damage_by_armor.values().any(|d| *d > 0.))
                    && (w.manual_fire || w.stockpile || w.is_shield || w.interceptor != 0)
            }) {
                return Ok(uncertain(Some(contact.id), "unsupported_damaging_mount"));
            }
            let source_body = source.movement.radius.max(
                (source.strategic.footprint[0] as f32).hypot(source.strategic.footprint[1] as f32)
                    * 8.,
            );
            if reclaim
                && (!source.strategic.build_distance.is_finite()
                    || source.strategic.build_distance < 0.
                    || !source_body.is_finite())
            {
                return Ok(uncertain(Some(contact.id), "unknown_builder_reach"));
            }
            for asset in assets {
                let Some(own) = s.own(asset.unit) else {
                    continue;
                };
                let Some(target) = self.catalog.get_by_name(&own.definition).map(|(_, d)| d) else {
                    out.insert(
                        asset.unit,
                        exposure(
                            CommitmentExposureKind::Uncertain,
                            None,
                            "unknown_asset_source",
                        ),
                    );
                    continue;
                };
                if !valid_reach_source(target) || target.strategic.target_categories.is_empty() {
                    out.insert(
                        asset.unit,
                        exposure(
                            CommitmentExposureKind::Uncertain,
                            None,
                            "unknown_asset_source_or_taxonomy",
                        ),
                    );
                    continue;
                }
                if out[&asset.unit].kind == CommitmentExposureKind::Uncertain {
                    continue;
                }
                let target_body = target.movement.radius.max(
                    (target.strategic.footprint[0] as f32)
                        .hypot(target.strategic.footprint[1] as f32)
                        * 8.,
                );
                let target_y = self.min_height + target.movement.collision_mid_y();
                let mut reach = if reclaim {
                    source.strategic.build_distance + source_body
                } else {
                    0.
                };
                let mut potential = reclaim;
                for weapon in &source.weapons {
                    if !automatic(weapon)
                        || !(weapon.only_target_categories.is_empty()
                            || weapon.only_target_categories.iter().any(|allowed| {
                                target.strategic.target_categories.contains(allowed)
                            }))
                        || weapon.damage_against(&target.strategic.armor_class) <= 0.
                    {
                        continue;
                    }
                    potential = true;
                    // Same conservative all-public-height reach used by the
                    // existing construction risk observer, including splash.
                    reach = reach.max(self.range_bound(source, weapon, target_y));
                }
                let bound = reach + travel + target_body + asset.approach_radius;
                if !bound.is_finite() || bound < 0. {
                    return Ok(uncertain(Some(contact.id), "nonfinite_reach_bound"));
                }
                if potential && contact.position.distance(own.position) <= bound {
                    out.insert(
                        asset.unit,
                        exposure(
                            CommitmentExposureKind::Threatened,
                            Some(contact.id),
                            "source_reach_motion_and_uncertainty",
                        ),
                    );
                }
            }
        }
        Ok(out)
    }
}
