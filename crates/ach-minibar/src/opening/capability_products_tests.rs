//! Pure catalog evidence tests: no World, queue or future delivery facts.
use super::*;

fn catalog() -> WorldCatalog {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/wind-inputs/catalog.json");
    WorldCatalog::new(
        minibar::catalog::load_catalog(&path)
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap()
}
fn pawn() -> UnitDef {
    catalog().get_by_name("armpw").unwrap().1.clone()
}
fn targets() -> Vec<UnitDef> {
    let mut ground = pawn();
    ground.name = "ground-target".into();
    ground.weapons.clear();
    ground.strategic.armor_class = "standard".into();
    ground.strategic.target_categories = vec!["SURFACE".into(), "NOTSUB".into()];
    let mut air = ground.clone();
    air.name = "air-target".into();
    air.strategic.armor_class = "vtol".into();
    air.strategic.target_categories = vec!["VTOL".into(), "NOTSUB".into()];
    air.flight = Some(minibar::model::FlightDef {
        cruise_altitude: 100.,
        minimum_speed: 1.,
        attack_run: false,
        hover: true,
        turn_radius: None,
    });
    vec![ground, air]
}
fn classify(mut subject: UnitDef, mut target_defs: Vec<UnitDef>) -> ProductRequirements {
    subject.name = "subject".into();
    target_defs.push(subject);
    let catalog = WorldCatalog::new(target_defs).unwrap();
    source_capability_products(&catalog)
        .into_iter()
        .find(|p| p.definition == "subject")
        .unwrap()
}
fn has(facts: &ProductRequirements, capability: Capability) -> bool {
    facts
        .capabilities
        .as_ref()
        .is_some_and(|caps| caps.contains(&capability))
}
fn range(facts: &ProductRequirements, capability: Capability) -> Option<f32> {
    facts
        .capability_ranges
        .iter()
        .find(|(cap, _)| *cap == capability)
        .map(|(_, value)| *value)
}

#[test]
fn actual_thirteen_definition_catalog_keeps_ordinary_ground_and_scout_baseline() {
    let facts = source_capability_products(&catalog());
    let mut ground = facts
        .iter()
        .filter(|p| has(p, Capability::GroundCombat))
        .map(|p| {
            (
                p.definition.as_str(),
                range(p, Capability::GroundCombat).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    ground.sort_by_key(|(name, _)| *name);
    assert_eq!(
        ground,
        vec![("armpw", 180.), ("armrock", 475.), ("armwar", 325.)]
    );
    assert!(facts.iter().all(|p| !has(p, Capability::AntiAir)));
    assert!(has(
        facts.iter().find(|p| p.definition == "armflea").unwrap(),
        Capability::Recon
    ));
    assert!(!has(
        facts.iter().find(|p| p.definition == "armck").unwrap(),
        Capability::GroundCombat
    ));
}

#[test]
fn paralyzer_only_does_not_claim_health_damage_capability() {
    let mut unit = pawn();
    unit.weapons[0].paralyzer = true;
    let facts = classify(unit, targets());
    assert!(!has(&facts, Capability::GroundCombat));
    assert!(!has(&facts, Capability::AntiAir));
}

#[test]
fn zero_default_with_air_armor_damage_is_aa_only_even_with_unrestricted_target_tags() {
    let mut unit = pawn();
    let w = &mut unit.weapons[0];
    w.damage = 0.;
    w.damage_by_armor = [("vtol".into(), 200.)].into();
    w.only_target_categories.clear();
    let facts = classify(unit, targets());
    assert!(!has(&facts, Capability::GroundCombat));
    assert!(has(&facts, Capability::AntiAir));
}

#[test]
fn explicit_ground_armor_zero_blocks_default_damage_for_that_ground_catalog() {
    let mut unit = pawn();
    unit.weapons[0].damage = 100.;
    unit.weapons[0].damage_by_armor = [("standard".into(), 0.)].into();
    unit.weapons[0].only_target_categories = vec!["SURFACE".into()];
    assert!(!has(&classify(unit, targets()), Capability::GroundCombat));
}

#[test]
fn native_exact_case_tags_cannot_be_replaced_with_semantic_aliases() {
    for tag in ["surface", "LAND"] {
        let mut unit = pawn();
        unit.weapons[0].only_target_categories = vec![tag.into()];
        let facts = classify(unit, targets());
        assert!(
            !has(&facts, Capability::GroundCombat),
            "unmatched native tag {tag}"
        );
        assert!(!has(&facts, Capability::AntiAir));
    }
}

#[test]
fn long_aa_mount_never_inflates_the_ground_range_channel() {
    let mut unit = pawn();
    let mut ground = unit.weapons[0].clone();
    ground.range = 100.;
    ground.only_target_categories = vec!["SURFACE".into()];
    let mut air = ground.clone();
    air.range = 1500.;
    air.only_target_categories = vec!["VTOL".into()];
    unit.weapons = vec![air, ground];
    let facts = classify(unit, targets());
    assert_eq!(range(&facts, Capability::GroundCombat), Some(100.));
    assert_eq!(range(&facts, Capability::AntiAir), Some(1500.));
}

#[test]
fn exact_source_scout_tag_takes_precedence_over_its_real_ground_weapon() {
    let flea = catalog().get_by_name("armflea").unwrap().1.clone();
    let facts = classify(flea, targets());
    assert_eq!(facts.capabilities, Some(vec![Capability::Recon]));
    assert!(facts.capability_ranges.is_empty());
    let mut ordinary = pawn();
    ordinary
        .strategic
        .target_categories
        .push("groundscout".into());
    let facts = classify(ordinary, targets());
    assert!(
        !has(&facts, Capability::Recon),
        "lowercase is not the exact exported source tag"
    );
    assert!(has(&facts, Capability::GroundCombat));
}

#[test]
fn unsupported_manual_stockpile_shield_and_interceptor_mounts_are_excluded() {
    for kind in 0..4 {
        let mut unit = pawn();
        match kind {
            0 => unit.weapons[0].manual_fire = true,
            1 => unit.weapons[0].stockpile = true,
            2 => unit.weapons[0].is_shield = true,
            _ => unit.weapons[0].interceptor = 1,
        }
        let facts = classify(unit, targets());
        assert!(!has(&facts, Capability::GroundCombat));
        assert!(!has(&facts, Capability::AntiAir));
    }
}

#[test]
fn airborne_product_never_becomes_ordinary_ground_supply() {
    let mut unit = targets().remove(1);
    unit.weapons = pawn().weapons;
    assert!(!has(&classify(unit, targets()), Capability::GroundCombat));
}
