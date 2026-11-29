//! Primary-mount reach using only actor-disclosed profiles and public heights.
//! Unknown enabled facts remain unknown; the nominal legacy gate is unchanged.
use crate::range_envelope::{PrimaryRangeEnvelope, TargetKind};
use crate::terrain::TerrainService;
use crate::{ActorSnapshot, Contact, OwnUnit, Point2};

/// Reuse for a positioning/allocator pass. Terrain validation and the public
/// maximum-height scan happen once here, never once per candidate position.
pub struct CombatRangeContext<'a> {
    snapshot: &'a ActorSnapshot,
    terrain: Option<TerrainService<'a>>,
    maximum_ground: Option<f32>,
}

impl<'a> CombatRangeContext<'a> {
    pub fn new(snapshot: &'a ActorSnapshot) -> Self {
        if snapshot
            .profiles
            .values()
            .all(|profile| profile.combat.range_envelope.is_none())
        {
            return Self {
                snapshot,
                terrain: None,
                maximum_ground: None,
            };
        }
        let map = snapshot
            .known_terrain
            .as_deref()
            .filter(|map| map.map_size == snapshot.map_size);
        let terrain = map.and_then(|map| map.service().ok());
        let maximum_ground = terrain
            .as_ref()
            .and_then(|_| map?.heights.values.iter().copied().max_by(f32::total_cmp));
        Self {
            snapshot,
            terrain,
            maximum_ground,
        }
    }

    fn envelope(&self, own: &OwnUnit) -> Option<PrimaryRangeEnvelope> {
        self.snapshot
            .profiles
            .get(&own.definition)?
            .combat
            .range_envelope
    }

    fn target_height(
        &self,
        own: &OwnUnit,
        target: &Contact,
        envelope: PrimaryRangeEnvelope,
    ) -> Option<f32> {
        // A contact error disk may straddle a cliff. Its center height cannot
        // certify reach for the target; retain unknown until area bounds exist.
        if target.position_error != 0.
            || !envelope.valid()
            || !self
                .snapshot
                .profiles
                .get(&own.definition)?
                .combat
                .ground_movement
        {
            return None;
        }
        let target_profile = self.snapshot.profile_for_contact(target)?;
        if !target_profile.combat.ground_movement {
            return None;
        }
        let offset = target_profile.combat.aim_height?;
        if !offset.is_finite() {
            return None;
        }
        let height = self.terrain.as_ref()?.elevation(target.position)? + offset;
        height.is_finite().then_some(height)
    }

    /// Reach from the candidate firing ground position to the disclosed unit's
    /// known aim point. Neither a missing aim point nor missing ground is zero.
    /// With no enabled envelope, returns the historical own-unit scalar range.
    pub fn primary_reach_at(
        &self,
        own: &OwnUnit,
        candidate: Point2,
        target: &Contact,
    ) -> Option<f32> {
        let Some(envelope) = self.envelope(own) else {
            return Some(own.range);
        };
        let target_y = self.target_height(own, target, envelope)?;
        let source_y = self.terrain.as_ref()?.elevation(candidate)? + envelope.mount_height;
        if !source_y.is_finite() {
            return None;
        }
        let reach = envelope.horizontal_reach(source_y, target_y, TargetKind::Unit);
        reach.is_finite().then_some(reach)
    }

    /// Reverse the reach query for a currently identified attacker and an
    /// own unit. An uncertain source height cannot establish incoming reach.
    pub(crate) fn contact_primary_reach(&self, source: &Contact, own: &OwnUnit) -> Option<f32> {
        let shooter = self.snapshot.profile_for_contact(source)?;
        let Some(envelope) = shooter.combat.range_envelope else {
            return Some(shooter.range);
        };
        let target = self.snapshot.profiles.get(&own.definition)?;
        if source.position_error != 0.
            || !envelope.valid()
            || !shooter.combat.ground_movement
            || !target.combat.ground_movement
        {
            return None;
        }
        let terrain = self.terrain.as_ref()?;
        let source_y = terrain.elevation(source.position)? + envelope.mount_height;
        let target_y = terrain.elevation(own.position)? + target.combat.aim_height?;
        if !source_y.is_finite() || !target_y.is_finite() {
            return None;
        }
        let reach = envelope.horizontal_reach(source_y, target_y, TargetKind::Unit);
        reach.is_finite().then_some(reach)
    }

    /// Conservative allocator circle for every public candidate ground height.
    /// It is a search bound, not a promise that each position can fire. The
    /// unit-target cylinder branch cannot receive a ballistic downhill bonus.
    pub fn maximum_primary_reach(&self, own: &OwnUnit, target: &Contact) -> Option<f32> {
        let Some(envelope) = self.envelope(own) else {
            return Some(own.range);
        };
        let target_y = self.target_height(own, target, envelope)?;
        let source_y = self.maximum_ground? + envelope.mount_height;
        if !source_y.is_finite() {
            return None;
        }
        if envelope.cylinder_targeting >= 0.01 {
            return Some(own.range.max(envelope.nominal_range));
        }
        let mut reach = envelope.horizontal_reach(source_y, target_y, TargetKind::Unit);
        // Explicit boosts below 0.5 make the first 100 modified downhill
        // height units nonmonotonic: -h * (1 - (1 - boost) * h / 100)
        // is smallest at h = 50 / (1 - boost). Include that virtual source
        // height as a conservative search bound even if outside the map's
        // public height interval. Actual station queries remain authoritative.
        if envelope.ballistic
            && (0.0..0.5).contains(&envelope.height_boost_factor)
            && envelope.height_mod > 0.0
        {
            let critical_difference = 50.0 / (1.0 - envelope.height_boost_factor);
            let critical_source_y = target_y + critical_difference / envelope.height_mod;
            if critical_source_y.is_finite() {
                reach = reach.max(envelope.horizontal_reach(
                    critical_source_y,
                    target_y,
                    TargetKind::Unit,
                ));
            }
        }
        reach.is_finite().then_some(own.range.max(reach))
    }
}

/// Convenience query. For batches, construct one [`CombatRangeContext`] and
/// reuse its methods to avoid repeating terrain validation and height scanning.
pub fn primary_reach_at(
    snapshot: &ActorSnapshot,
    own: &OwnUnit,
    candidate: Point2,
    target: &Contact,
) -> Option<f32> {
    CombatRangeContext::new(snapshot).primary_reach_at(own, candidate, target)
}

/// Convenience allocator-bound query; use [`CombatRangeContext`] for batches.
pub fn maximum_primary_reach(
    snapshot: &ActorSnapshot,
    own: &OwnUnit,
    target: &Contact,
) -> Option<f32> {
    CombatRangeContext::new(snapshot).maximum_primary_reach(own, target)
}
