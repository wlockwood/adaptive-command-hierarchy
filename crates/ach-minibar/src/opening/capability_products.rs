//! Public catalog evidence for the bounded ordinary-ground supply integration.
use ach_core::UnitRole;
use ach_core::capability_supply::{Capability, ProductRequirements};
use minibar::{UnitDef, WeaponDef, WorldCatalog};

fn ordinary(weapon: &WeaponDef) -> bool {
    weapon.range.is_finite()
        && weapon.range > 0.
        && !weapon.manual_fire
        && !weapon.stockpile
        && !weapon.paralyzer
        && !weapon.is_shield
        && weapon.interceptor == 0
}

fn damaging_target(weapon: &WeaponDef, target: &UnitDef) -> bool {
    // Same exact tag intersection as native engine::weapon_can_target. Labels
    // such as LAND/NOTAIR are tags, not aliases or category expressions.
    let allowed = weapon.only_target_categories.is_empty()
        || weapon.only_target_categories.iter().any(|allowed| {
            target
                .strategic
                .target_categories
                .iter()
                .any(|category| category == allowed)
        });
    let damage = weapon.damage_against(&target.strategic.armor_class);
    allowed && damage.is_finite() && damage > 0.
}

fn product(definition: &UnitDef, targets: &[UnitDef]) -> ProductRequirements {
    let profile = crate::observation::profile(definition);
    let mut capabilities = vec![];
    let mut ranges = vec![];
    // These are source target categories, not a list of preferred unit names.
    // A scout remains recon even when its small weapon can damage ground units.
    let scout = definition
        .strategic
        .target_categories
        .iter()
        .any(|category| category == "GROUNDSCOUT");
    if scout {
        capabilities.push(Capability::Recon);
    } else if profile.role == UnitRole::Combat && profile.combat.ground_movement {
        // Positive evidence for at least one actual public catalog target in
        // this channel, not a promise of range/damage against every target.
        let range_for = |airborne| {
            definition
                .weapons
                .iter()
                .filter(|weapon| ordinary(weapon))
                .filter(|weapon| {
                    targets.iter().any(|target| {
                        target.flight.is_some() == airborne && damaging_target(weapon, target)
                    })
                })
                .map(|weapon| weapon.range)
                .max_by(f32::total_cmp)
        };
        if let Some(range) = range_for(false) {
            capabilities.push(Capability::GroundCombat);
            ranges.push((Capability::GroundCombat, range));
        }
        // Do not use a ground gun's maximum range to certify an AA request.
        if let Some(range) = range_for(true) {
            capabilities.push(Capability::AntiAir);
            ranges.push((Capability::AntiAir, range));
        }
    }
    ProductRequirements {
        definition: definition.name.clone(),
        capabilities: Some(capabilities),
        capability_ranges: ranges,
        // MiniBAR's modeled factory prerequisite is the active owned producer's
        // exact native build menu. It has no separate tech prerequisite system.
        // The advisor and final executor both recheck that producer/menu.
        required_active_definitions: Some(vec![]),
    }
}

/// Advisory positive capability evidence only, not future readiness or shots.
/// The caller restricts this public table to actual owned producer menus before
/// invoking the bounded advisor; absent definitions remain unknown.
pub fn source_capability_products(catalog: &WorldCatalog) -> Vec<ProductRequirements> {
    catalog
        .definitions()
        .iter()
        .map(|definition| product(definition, catalog.definitions()))
        .collect()
}

#[cfg(test)]
#[path = "capability_products_tests.rs"]
mod tests;
