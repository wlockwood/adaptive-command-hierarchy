//! Referee-only destruction provenance. No actor/reward inputs or native stepping.
use super::{OpeningCasualty, OpeningReferee};
use ach_core::{Tick, UnitId};
use minibar::EntityRole;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn proven_neutral_entities(
    entities: impl IntoIterator<Item = (UnitId, u8, EntityRole)>,
) -> BTreeSet<UnitId> {
    entities
        .into_iter()
        .filter_map(|(id, owner, kind)| {
            (owner == u8::MAX && kind == EntityRole::Feature).then_some(id)
        })
        .collect()
}

pub(super) fn record_destruction(
    referee: &mut OpeningReferee,
    casualties: &mut BTreeMap<UnitId, OpeningCasualty>,
    neutral: &BTreeSet<UnitId>,
    unit: UnitId,
    tick: Tick,
    activated_this_step: bool,
) {
    referee
        .destructions
        .push(super::super::OpeningDestruction { unit, tick });
    if let Some(mut casualty) = casualties.remove(&unit) {
        // Preserve owned metadata even if a conflicting neutral proof exists.
        referee.destroyed_units.push(unit);
        casualty.tick = tick;
        casualty.was_active |= activated_this_step;
        referee.casualties.push(casualty);
    } else if neutral.contains(&unit) {
        referee
            .neutral_destructions
            .push(super::super::OpeningDestruction { unit, tick });
    } else {
        // Newborn/lost same-step frames and absent metadata stay fail-closed.
        referee.destroyed_units.push(unit);
        referee
            .unattributed_casualties
            .push(super::super::OpeningDestruction { unit, tick });
    }
}

#[cfg(test)]
mod pure_tests {
    use super::*;
    use ach_core::{PlatoonId, ResourceAmount, UnitRole};
    fn casualty(id: UnitId) -> OpeningCasualty {
        OpeningCasualty {
            tick: Tick(0),
            unit: id,
            side: 1,
            definition: "armmex".into(),
            role: UnitRole::Structure,
            source_cost: ResourceAmount::new(50., 500.),
            was_active: false,
            pre_step_platoon: Some(PlatoonId(7)),
        }
    }
    #[test]
    fn native_neutral_owner_and_feature_kind_are_both_required() {
        let ids = proven_neutral_entities([
            (UnitId(1), u8::MAX, EntityRole::Feature),
            (UnitId(2), 0, EntityRole::Feature),
            (UnitId(3), u8::MAX, EntityRole::Mobile),
            (UnitId(4), 2, EntityRole::Feature),
        ]);
        assert_eq!(ids, BTreeSet::from([UnitId(1)]));
    }
    #[test]
    fn known_wreck_preserves_full_destruction_without_priced_unit_loss() {
        let unit = UnitId(8_589_934_634);
        let neutral = BTreeSet::from([unit]);
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut BTreeMap::new(),
            &neutral,
            unit,
            Tick(7896),
            false,
        );
        assert_eq!(referee.destructions.len(), 1);
        assert_eq!(referee.destructions[0].unit, unit);
        assert_eq!(referee.neutral_destructions.len(), 1);
        assert!(
            referee.destroyed_units.is_empty()
                && referee.casualties.is_empty()
                && referee.unattributed_casualties.is_empty()
        );
    }
    #[test]
    fn owned_metadata_wins_and_preserves_source_cost_ownership_and_activation() {
        let unit = UnitId(4_294_967_338);
        let mut known = BTreeMap::from([(unit, casualty(unit))]);
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut known,
            &BTreeSet::from([unit]),
            unit,
            Tick(7816),
            true,
        );
        assert_eq!(referee.destroyed_units, vec![unit]);
        assert!(referee.neutral_destructions.is_empty());
        let loss = &referee.casualties[0];
        assert_eq!(loss.side, 1);
        assert_eq!(loss.tick, Tick(7816));
        assert!(loss.was_active);
        assert_eq!(loss.source_cost, ResourceAmount::new(50., 500.));
        assert_eq!(loss.pre_step_platoon, Some(PlatoonId(7)));
    }
    #[test]
    fn unknown_same_step_frame_and_reused_generation_remain_unattributed() {
        let old = UnitId(4_294_967_338);
        let newborn = UnitId(8_589_934_634);
        assert_eq!(
            minibar::EntityId::from_raw(old.0).slot(),
            minibar::EntityId::from_raw(newborn.0).slot()
        );
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut BTreeMap::new(),
            &BTreeSet::from([old]),
            newborn,
            Tick(10),
            false,
        );
        assert_eq!(referee.destroyed_units, vec![newborn]);
        assert_eq!(referee.unattributed_casualties[0].unit, newborn);
        assert!(referee.neutral_destructions.is_empty());
    }
    #[test]
    fn neutral_snapshot_is_current_and_does_not_survive_owner_transition() {
        let unit = UnitId(9);
        assert!(proven_neutral_entities([(unit, u8::MAX, EntityRole::Feature)]).contains(&unit));
        let next = proven_neutral_entities([(unit, 0, EntityRole::Mobile)]);
        let mut referee = OpeningReferee::default();
        record_destruction(
            &mut referee,
            &mut BTreeMap::new(),
            &next,
            unit,
            Tick(2),
            false,
        );
        assert_eq!(referee.unattributed_casualties.len(), 1);
    }
    #[test]
    fn old_referee_json_without_neutral_field_remains_compatible() {
        let value = serde_json::json!({"damage_events":0,"damage_received":[0,0],"destroyed_units":[],"destructions":[],
            "casualties":[],"unattributed_casualties":[],"native_combat_enabled":true});
        let referee: OpeningReferee = serde_json::from_value(value).unwrap();
        assert!(referee.neutral_destructions.is_empty());
        let roundtrip: OpeningReferee =
            serde_json::from_value(serde_json::to_value(referee).unwrap()).unwrap();
        assert!(roundtrip.neutral_destructions.is_empty() && roundtrip.native_combat_enabled);
    }
}
