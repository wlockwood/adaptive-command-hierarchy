//! Explicit MiniBAR public-definition observation migration. No entity reads.
use crate::{AdapterError, err};
use ach_core::{ActorSnapshot, static_footprint::StaticFootprint};
use serde::{Deserialize, Serialize};

/// This is Native MiniBAR's centered-square Factory contract only. It is not
/// a full BAR, arbitrary static placement, facing, or occupancy disclosure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationProfile {
    #[default]
    Legacy,
    NativeCenteredSquareFactories,
}
impl ObservationProfile {
    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

/// Add original PUBLIC definition dimensions to already-known profiles only.
/// Native World::spawn_active reports the snapped center for static Factories;
/// a valid square has the same bounds for every legal cardinal BuildFacing.
/// No enemy entity, placement grid, facing, position or health is consulted.
/// Unsupported/missing dimensions remain unknown. Existing truthful fields
/// remain intact; source-identity contradictions reject the whole batch.
pub fn apply_observation_profile(
    catalog: &minibar::WorldCatalog,
    snapshot: &mut ActorSnapshot,
    profile: ObservationProfile,
) -> Result<(), AdapterError> {
    if profile.is_legacy() {
        return Ok(());
    }
    snapshot.validate()?;
    if snapshot.profiles.len() > 4096 {
        return Err(err("public Factory profile inventory bound exceeded"));
    }
    let mut additions = Vec::new();
    for (name, known) in &snapshot.profiles {
        let (_, definition) = catalog.get_by_name(name).ok_or_else(|| {
            err("known observation definition absent from consumed Native catalog")
        })?;
        if known.name != definition.name || known.role != super::role(definition) {
            return Err(err(
                "known observation definition identity/role differs from consumed Native catalog",
            ));
        }
        let [x, z] = definition.strategic.footprint;
        let dimensions = StaticFootprint::from_catalog_cells(x.into(), z.into());
        let supported = definition.strategic.is_factory
            && definition.strategic.is_building
            && !definition.strategic.is_mobile
            && definition.flight.is_none()
            && definition.movement.max_speed == 0.
            && x == z
            && dimensions.is_some();
        if supported {
            // Bind only the source-invariant native circle/anchor-critical facts.
            // Height-aware range/aim supplements and unrelated truthful modes
            // are deliberately not compared with this Legacy base projection.
            let source = super::profile(definition);
            if known.combat.radius != source.combat.radius
                || known.speed != source.speed
                || known.combat.ground_movement != source.combat.ground_movement
                || known.combat.immutable_unarmed_static != source.combat.immutable_unarmed_static
            {
                return Err(err(
                    "known Factory circle/anchor-critical facts differ from consumed Native definition",
                ));
            }
        }
        if let Some(existing) = known.combat.static_footprint {
            if dimensions != Some(existing) {
                return Err(err(
                    "existing public footprint contradicts consumed Native definition",
                ));
            }
            continue;
        }
        if supported {
            additions.push((
                name.clone(),
                dimensions.expect("supported square dimensions"),
            ));
        }
    }
    for (name, dimensions) in additions {
        snapshot
            .profiles
            .get_mut(&name)
            .expect("validated existing profile")
            .combat
            .static_footprint = Some(dimensions);
    }
    Ok(())
}

#[cfg(test)]
#[path = "observation_profile_tests.rs"]
mod tests;
