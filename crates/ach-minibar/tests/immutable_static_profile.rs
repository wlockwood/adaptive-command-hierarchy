//! Pure catalog projection checks, no World.
#[test]
fn only_an_empty_immutable_static_weapon_list_gets_the_fact() {
    let mut factory = ach_minibar::fixtures::synthetic_factory();
    assert!(
        ach_minibar::observation::profile(&factory)
            .combat
            .immutable_unarmed_static
    );
    factory.weapons.push(minibar::WeaponDef {
        damage: 0.,
        reload: 1.,
        ..Default::default()
    });
    assert!(
        !ach_minibar::observation::profile(&factory)
            .combat
            .immutable_unarmed_static,
        "even a zero-base-damage mount may carry other effects"
    );
    factory.weapons[0]
        .damage_by_armor
        .insert("special".into(), 25.);
    assert!(
        !ach_minibar::observation::profile(&factory)
            .combat
            .immutable_unarmed_static
    );
    factory.weapons.clear();
    factory.strategic.is_mobile = true;
    assert!(
        !ach_minibar::observation::profile(&factory)
            .combat
            .immutable_unarmed_static
    );
    factory.strategic.is_mobile = false;
    factory.strategic.is_factory = false;
    factory.strategic.is_building = true;
    assert!(
        !ach_minibar::observation::profile(&factory)
            .combat
            .immutable_unarmed_static,
        "ordinary structure anchor is not yet certified"
    );
    factory.strategic.is_factory = true;
    factory.movement.max_speed = 1.;
    assert!(
        !ach_minibar::observation::profile(&factory)
            .combat
            .immutable_unarmed_static
    );
    let old: ach_core::CombatProfile = serde_json::from_str("{}").unwrap();
    assert!(!old.immutable_unarmed_static);
    assert!(
        !serde_json::to_string(&old)
            .unwrap()
            .contains("immutable_unarmed_static")
    );
}
