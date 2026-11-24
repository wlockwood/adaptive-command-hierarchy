//! Independent, fail-closed checks for claims stronger than a referee objective.
//!
//! Version 1 accepts externally captured follow-on observations and attributed
//! kills. MiniBAR's ordinary WorldEvent stream does not carry an attacker on
//! a destruction event and ordinary episodes may stop at the objective deadline.
//! Therefore callers must not manufacture either kind of evidence from a bare
//! `SideOutcome`: absent evidence is `Unverified`, never a tactical success.
use ach_core::{MissionOrder, Point2, SuccessCondition, Tick, UnitId};
use std::collections::{BTreeMap, BTreeSet};

/// A claimed fully attributed loss, requiring independently established
/// longitudinal combat damage and assignment history. No native producer
/// currently establishes this stronger claim.
#[derive(Clone, Debug, PartialEq)]
pub struct AttributedCombatLoss {
    pub victim: UnitId,
    pub victim_side: u8,
    pub attacker: UnitId,
    pub attacker_side: u8,
    pub tick: Tick,
    pub position: Point2,
}

/// An observation of the sole known damage source in the lethal tick only.
/// Earlier damage and assignment at launch or impact are not established.
/// This type deliberately cannot be substituted for `AttributedCombatLoss`.
#[derive(Clone, Debug, PartialEq)]
pub struct LethalTickCombatLoss {
    pub victim: UnitId,
    pub victim_side: u8,
    pub attacker: UnitId,
    pub attacker_side: u8,
    pub tick: Tick,
    pub position: Point2,
}

/// Referee-only snapshot used to bind native combat deaths to their victim
/// role and side before MiniBAR removes those entities. This is not assignment
/// evidence and must not be supplied to an acting policy.
pub struct BeforeCombatStep {
    tick: u64,
    victims: BTreeMap<u64, (u8, bool)>,
}

impl BeforeCombatStep {
    pub fn capture(world: &minibar::World) -> Option<Self> {
        if !world.combat_enabled() { return None; }
        let mut victims = BTreeMap::new();
        for (id, entity) in world.entities.iter().filter(|(_, entity)| entity.is_active()) {
            let definition = world.catalog.get(entity.definition)?;
            victims.insert(id.to_raw(), (entity.owner, crate::observation::role(definition) == ach_core::UnitRole::Combat));
        }
        Some(Self { tick: world.tick, victims })
    }

    /// Capture native sole lethal-tick contributors from exactly one tick.
    /// Returns None if a combat death lacks a unique known source, if a combat
    /// entity was removed by another mechanism, or if the step cannot be bound.
    /// This does not establish raid assignment or attribute earlier damage.
    pub fn losses_after_step(&self, world: &minibar::World) -> Option<Vec<LethalTickCombatLoss>> {
        if !world.combat_enabled() || self.tick.checked_add(1) != Some(world.tick) { return None; }
        let mut deaths = BTreeSet::new();
        let mut result = Vec::new();
        for death in world.combat_deaths() {
            let &(side, combat) = self.victims.get(&death.key)?;
            if !combat { continue; }
            if side != death.side || !death.position.x.is_finite() || !death.position.z.is_finite() || !deaths.insert(death.key) { return None; }
            let (attacker, attacker_side) = death.sole_lethal_tick_source?;
            result.push(LethalTickCombatLoss {
                victim: UnitId(death.key), victim_side: side, attacker: UnitId(attacker), attacker_side,
                tick: Tick(world.tick), position: Point2::new(death.position.x, death.position.z),
            });
        }
        for event in &world.events {
            if let minibar::WorldEvent::EntityDestroyed { entity } = event {
                let &(_, combat) = self.victims.get(&entity.to_raw())?;
                if combat && !deaths.contains(&entity.to_raw()) { return None; }
            }
        }
        Some(result)
    }
}

/// A captured raid assignment, not merely another unit on the same team.
#[derive(Clone, Debug, PartialEq)]
pub struct AuthorizedRaidUnit {
    pub unit: UnitId,
    pub from: Tick,
    pub through: Tick,
}

/// A single observed tick in the post-objective continuation.
/// `safe_control` means friendly control *and* no hostile capable of attacking
/// the objective region, including from outside it. Unknown must remain None.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectFrame {
    pub tick: Tick,
    pub protected_health_fraction: Option<f32>,
    pub safe_control: Option<bool>,
}

/// Capture the named asset's actual health at the current simulator tick.
/// Missing identity/definition is unknown; callers must retain frames from a
/// deliberately extended episode for the complete contract window.
pub fn observe_protected_target(world: &minibar::World, side: u8, target: UnitId) -> EffectFrame {
    let health = world
        .entities
        .get(minibar::EntityId::from_raw(target.0))
        .filter(|unit| unit.owner == side)
        .and_then(|unit| {
            let max = f64::from(world.catalog.get(unit.definition)?.health);
            if !max.is_finite() || max <= 0.0 || !unit.health.is_finite() {
                return None;
            }
            Some(if unit.is_active() {
                (unit.health / max).clamp(0.0, 1.0) as f32
            } else {
                0.0
            })
        });
    EffectFrame {
        tick: Tick(world.tick),
        protected_health_fraction: health,
        safe_control: None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MissionEffectEvidence {
    /// None means source attribution was unavailable, even if a death occurred.
    pub attributed_losses: Option<Vec<AttributedCombatLoss>>,
    /// None means the raid's assignment history was not independently captured.
    pub authorized_raid_units: Option<Vec<AuthorizedRaidUnit>>,
    /// None means no sufficiently extended independently observed continuation.
    pub follow_on_frames: Option<Vec<EffectFrame>>,
}

/// Domain-specific acceptance parameters, selected before evaluation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissionEffectContractV1 {
    /// Number of ticks after the objective time to observe, at least one.
    pub follow_on_ticks: u64,
    /// Lowest acceptable protected asset health fraction, in (0, 1].
    pub minimum_asset_health_fraction: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MissionEffectAssessment {
    /// Supplied claims satisfy the checks; this is not a verified receipt.
    RequirementsSatisfied,
    Failed,
    /// Missing source attribution, continuation, a gap, or an invalid contract.
    Unverified,
}

/// Assess a stronger tactical claim without changing the legacy referee result.
/// Evidence is referee-only and must never be supplied to the policy actor.
pub fn assess_mission_effect_v1(
    side: u8,
    order: &MissionOrder,
    referee_success: bool,
    contract: MissionEffectContractV1,
    evidence: &MissionEffectEvidence,
) -> MissionEffectAssessment {
    use MissionEffectAssessment::{Failed, RequirementsSatisfied, Unverified};
    if side > 1
        || contract.follow_on_ticks == 0
        || !contract.minimum_asset_health_fraction.is_finite()
        || !(0.0 < contract.minimum_asset_health_fraction
            && contract.minimum_asset_health_fraction <= 1.0)
    {
        return Unverified;
    }
    if !referee_success {
        return Failed;
    }
    match order.success {
        // Current native evidence observes only lethal-tick sources; neither
        // complete damage history nor assignment at each contribution is
        // bound to a trusted receipt. Caller-supplied assertions cannot close
        // that gap, even if the final attacker is an authorized raider.
        SuccessCondition::Attrition { .. } => Unverified,
        SuccessCondition::ProtectUntil { tick, .. }
        | SuccessCondition::OccupyUntil { tick, .. } => {
            if tick > order.deadline {
                return Unverified;
            }
            let Some(end) = tick.0.checked_add(contract.follow_on_ticks) else {
                return Unverified;
            };
            let Some(frames) = evidence.follow_on_frames.as_ref() else {
                return Unverified;
            };
            // Reject duplicates as well as gaps, rather than allowing cherry-picked frames.
            let mut expected = Some(tick.0);
            for frame in frames
                .iter()
                .filter(|f| f.tick.0 >= tick.0 && f.tick.0 <= end)
            {
                if Some(frame.tick.0) != expected {
                    return Unverified;
                }
                match order.success {
                    SuccessCondition::ProtectUntil { .. } => {
                        match frame.protected_health_fraction {
                            Some(h) if h.is_finite() && (0.0..=1.0).contains(&h) => {
                                if h < contract.minimum_asset_health_fraction {
                                    return Failed;
                                }
                            }
                            _ => return Unverified,
                        }
                    }
                    SuccessCondition::OccupyUntil { .. } => match frame.safe_control {
                        Some(true) => (),
                        Some(false) => return Failed,
                        None => return Unverified,
                    },
                    _ => unreachable!(),
                }
                expected = if frame.tick.0 == end {
                    None
                } else {
                    Some(frame.tick.0 + 1)
                };
            }
            if expected.is_none() {
                RequirementsSatisfied
            } else {
                Unverified
            }
        }
        // A raw goal alone cannot establish stronger effects for other objectives.
        _ => Unverified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::{MissionId, MissionKind, Region};

    fn order() -> MissionOrder {
        let region = Region {
            center: Point2::new(10.0, 10.0),
            radius: 10.0,
        };
        let mut order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(20),
            region,
        );
        order.deadline = Tick(10);
        order
    }

    fn contract() -> MissionEffectContractV1 {
        MissionEffectContractV1 {
            follow_on_ticks: 2,
            minimum_asset_health_fraction: 0.5,
        }
    }

    #[test]
    fn targetless_raid_claims_remain_unverified_without_trusted_history() {
        let mut o = order();
        o.success = SuccessCondition::Attrition {
            region: o.region,
            min_enemy_losses: 1,
        };
        let mut e = MissionEffectEvidence::default();
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        e.attributed_losses = Some(vec![]);
        e.authorized_raid_units = Some(vec![]);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        let kill = AttributedCombatLoss {
            victim: UnitId(3),
            victim_side: 1,
            attacker: UnitId(2),
            attacker_side: 1,
            tick: Tick(5),
            position: Point2::new(10.0, 10.0),
        };
        e.attributed_losses = Some(vec![kill.clone()]);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        e.attributed_losses.as_mut().unwrap()[0].attacker_side = 0;
        e.authorized_raid_units = None;
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        e.authorized_raid_units = Some(vec![AuthorizedRaidUnit {
            unit: UnitId(999),
            from: Tick(0),
            through: Tick(10),
        }]);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        e.authorized_raid_units.as_mut().unwrap()[0].unit = UnitId(2);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        e.attributed_losses.as_mut().unwrap()[0].tick = Tick(11);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
    }

    #[test]
    fn defense_requires_healthy_target_through_full_follow_on_window() {
        let mut o = order();
        o.success = SuccessCondition::ProtectUntil {
            target: UnitId(5),
            tick: Tick(10),
        };
        let mut e = MissionEffectEvidence::default();
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
        e.follow_on_frames = Some(
            (10..=12)
                .map(|tick| EffectFrame {
                    tick: Tick(tick),
                    protected_health_fraction: Some(1.0),
                    safe_control: None,
                })
                .collect(),
        );
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::RequirementsSatisfied
        );
        e.follow_on_frames.as_mut().unwrap()[1].protected_health_fraction = Some(0.01);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Failed
        );
        e.follow_on_frames.as_mut().unwrap().remove(1);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
    }

    #[test]
    fn occupancy_needs_verified_control_against_external_threats_without_gaps() {
        let mut o = order();
        o.success = SuccessCondition::OccupyUntil {
            region: o.region,
            tick: Tick(10),
        };
        let mut e = MissionEffectEvidence {
            attributed_losses: None,
            authorized_raid_units: None,
            follow_on_frames: Some(
                (10..=12)
                    .map(|tick| EffectFrame {
                        tick: Tick(tick),
                        protected_health_fraction: None,
                        safe_control: Some(true),
                    })
                    .collect(),
            ),
        };
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::RequirementsSatisfied
        );
        e.follow_on_frames.as_mut().unwrap()[2].safe_control = Some(false);
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Failed
        );
        e.follow_on_frames.as_mut().unwrap()[2].safe_control = None;
        assert_eq!(
            assess_mission_effect_v1(0, &o, true, contract(), &e),
            MissionEffectAssessment::Unverified
        );
    }

    #[test]
    fn actual_asset_observation_tracks_damage_and_rejects_wrong_identity() {
        use minibar::{Vec2, placement::BuildFacing};
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-factory").unwrap();
        let target = world
            .spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East)
            .unwrap();
        let max = world.catalog.get(def).unwrap().health;
        world.entities.get_mut(target).unwrap().health = f64::from(max) * 0.25;
        let frame = observe_protected_target(&world, 0, UnitId(target.to_raw()));
        assert_eq!(frame.protected_health_fraction, Some(0.25));
        assert_eq!(
            observe_protected_target(&world, 1, UnitId(target.to_raw())).protected_health_fraction,
            None
        );
    }

    #[test]
    fn real_combat_capture_binds_victim_and_attacker_to_native_world_keys() {
        use minibar::{Vec2, placement::BuildFacing};
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-ranger").unwrap();
        let attacker = world.spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East).unwrap();
        let victim = world.spawn_active(1, def, Vec2::new(240.0, 200.0), BuildFacing::West).unwrap();
        world.entities.get_mut(victim).unwrap().health = 1.0;
        for _ in 0..90 {
            let before = BeforeCombatStep::capture(&world).unwrap();
            world.step();
            let losses = before.losses_after_step(&world).expect("single combat source is bound");
            if let Some(loss) = losses.iter().find(|loss| loss.victim == UnitId(victim.to_raw())) {
                assert_eq!(loss.attacker, UnitId(attacker.to_raw()));
                assert_eq!(loss.attacker_side, 0);
                assert_eq!(loss.victim_side, 1);
                assert!(before.losses_after_step(&world).is_some());
                world.step();
                assert!(before.losses_after_step(&world).is_none());
                return;
            }
        }
        panic!("expected a native combat loss");
    }

    #[test]
    fn final_hit_after_other_unit_did_prior_damage_cannot_verify_raid() {
        use minibar::{Vec2, placement::BuildFacing};
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-ranger").unwrap();
        let first = world.spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East).unwrap();
        let victim = world.spawn_active(1, def, Vec2::new(240.0, 200.0), BuildFacing::West).unwrap();
        world.entities.get_mut(victim).unwrap().health = 41.0;
        for _ in 0..90 {
            world.step();
            if world.entities.get(victim).is_some_and(|u| u.health <= 1.01) { break; }
        }
        assert!(world.entities.get(victim).is_some_and(|u| u.health > 0.0 && u.health <= 1.01));
        world.destroy_entity(first);
        let raider = world.spawn_active(0, def, Vec2::new(200.0, 220.0), BuildFacing::East).unwrap();
        for _ in 0..90 {
            let before = BeforeCombatStep::capture(&world).unwrap();
            world.step();
            let losses = before.losses_after_step(&world).expect("bound combat step");
            if let Some(loss) = losses.iter().find(|loss| loss.victim == UnitId(victim.to_raw())) {
                assert_eq!(loss.attacker, UnitId(raider.to_raw()));
                let mut o = order();
                o.region.center = loss.position;
                o.deadline = Tick(loss.tick.0 + 1);
                o.expires = Tick(loss.tick.0 + 1);
                o.success = SuccessCondition::Attrition { region: o.region, min_enemy_losses: 1 };
                let evidence = MissionEffectEvidence {
                    // Even a caller manually upgrading the observation into a
                    // purported full kill cannot establish missing history.
                    attributed_losses: Some(vec![AttributedCombatLoss {
                        victim: loss.victim, victim_side: loss.victim_side,
                        attacker: loss.attacker, attacker_side: loss.attacker_side,
                        tick: loss.tick, position: loss.position,
                    }]),
                    authorized_raid_units: Some(vec![AuthorizedRaidUnit {
                        unit: loss.attacker, from: Tick(0), through: Tick(u64::MAX),
                    }]),
                    follow_on_frames: None,
                };
                assert_eq!(assess_mission_effect_v1(0, &o, true, contract(), &evidence), MissionEffectAssessment::Unverified);
                return;
            }
        }
        panic!("expected raider's final hit");
    }
}
