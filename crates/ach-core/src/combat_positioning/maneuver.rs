//! Prepare an objective-centered group while retaining ordinary fallback requests.
use super::*;

pub(super) struct ManeuverPreparation<'a> {
    pub maneuver_anchor: Option<ManeuverAnchorReport>,
    pub primary: Option<&'a Contact>,
    pub maneuver_legacy: Option<Vec<SlotRequest>>,
    pub maneuver_requested: Option<BTreeMap<UnitId, Point2>>,
}

impl CombatPositioner {
    pub(super) fn prepare_maneuver<'snapshot>(
        &mut self,
        batch: &PositioningBatch<'_, 'snapshot>,
        combat: &CombatAssessment<'snapshot>,
        range_context: &crate::combat_range::CombatRangeContext<'_>,
        witness_limit: Option<(UnitId, Point2, f32)>,
        requests: &mut Vec<SlotRequest>,
        requested: &mut BTreeMap<UnitId, Point2>,
    ) -> ManeuverPreparation<'snapshot> {
        let PositioningBatch {
            order,
            snapshot,
            proposals,
            movers,
            engagement_units,
            held_units,
            authorized,
            ..
        } = *batch;
        let CombatAssessment {
            focus,
            allowed,
            superior,
            ..
        } = *combat;
        let exchanging = |c: &&Contact| batch.exchanging(c);
        let mut maneuver_anchor = (self.maneuver_mode.observes_objective()
            && order.kind == MissionKind::Raid)
            .then(|| ManeuverAnchorReport {
                objective: None,
                combat_focus: focus.map(|f| f.id),
                applied: false,
                reason: ManeuverAnchorReason::UnsupportedScope,
            });
        let primary = if self.maneuver_mode.observes_objective()
            && allowed
            && order.kind == MissionKind::Raid
            && !superior
        {
            order
                .target
                .filter(|t| matches!(order.success,SuccessCondition::Destroy{target}if target==*t))
                .and_then(|id| {
                    snapshot.current_contacts().find(|c| {
                        c.id == id
                            && c.visibility == Visibility::LineOfSight
                            && c.age_seconds == 0.
                            && c.position_error == 0.
                            && c.health_fraction.is_some_and(|h| h > 0.)
                            && order.region.contains(c.position)
                            && snapshot.profile_for_contact(c).is_some()
                            && exchanging(c)
                    })
                })
        } else {
            None
        };
        if let Some(report) = maneuver_anchor.as_mut() {
            report.objective = primary.map(|p| p.id);
            if allowed && !superior {
                report.reason = if primary.is_some() {
                    if self.maneuver_mode == RaidManeuverAnchor::ObservedObjectiveTempo {
                        ManeuverAnchorReason::PreparedObjectiveTempo
                    } else {
                        ManeuverAnchorReason::Prepared
                    }
                } else {
                    ManeuverAnchorReason::PrimaryNotCurrentExactLos
                };
            }
        }
        let mut primary = primary.filter(|_| focus.is_some());
        if let Some(report) = maneuver_anchor.as_mut() {
            if report.objective.is_some() && focus.is_some_and(|f| Some(f.id) == report.objective) {
                report.reason = ManeuverAnchorReason::AlreadyCombatFocus;
            }
            if primary.is_some()
                && (engagement_units.iter().any(|id| {
                    snapshot.own(*id).is_some_and(|u| u.active && u.health > 0.)
                        && !movers.iter().any(|(u, _, _)| u.id == *id)
                }) || proposals.iter().any(|p| {
                    snapshot
                        .own(p.command.unit())
                        .is_some_and(|u| u.active && u.health > 0.)
                        && !movers.iter().any(|(u, _, _)| u.id == p.command.unit())
                }))
            {
                report.reason = ManeuverAnchorReason::IncompleteMovingGroup;
                primary = None;
            }
            if primary.is_some() && self.surround_transit {
                // An existing transit override can replace/extend the certified
                // station. Keep its real ordinary F pipeline until that separate
                // final waypoint has an equally complete bounded certificate.
                report.reason = ManeuverAnchorReason::UnsupportedTravelSteering;
                primary = None;
            }
            if primary.is_some()
                && movers.iter().any(|(u, _, _)| {
                    snapshot
                        .profiles
                        .get(&u.definition)
                        .is_some_and(|p| p.combat.range_envelope.is_some())
                })
            {
                report.reason = ManeuverAnchorReason::UnsupportedHeightEnvelope;
                primary = None;
            }
            if primary.is_some()
                && (witness_limit.is_some()
                    || !self.release_lanes.lanes.is_empty()
                    || (movers.len() > 64
                        || movers.iter().any(|(u, _, _)| {
                            held_units.contains(&u.id)
                                || !engagement_units.contains(&u.id)
                                || self.assignment_limits.contains_key(&u.id)
                        })))
            {
                report.reason = ManeuverAnchorReason::UnsupportedAssignmentOrWitness;
                primary = None;
            }
            if primary.is_some() && snapshot.known_terrain.is_none() {
                report.reason = ManeuverAnchorReason::MissingTerrain;
                primary = None;
            }
        }
        let mut maneuver_legacy = primary.map(|_| requests.clone());
        let mut maneuver_requested = primary.map(|_| requested.clone());
        let mut complete_maneuver_requests = true;
        if let Some(target) = primary {
            let key = (
                order.key(),
                target.id,
                (target.position.x.to_bits(), target.position.z.to_bits()),
                movers
                    .iter()
                    .map(|(u, _, p)| {
                        (
                            u.id,
                            (
                                p.owner,
                                p.epoch,
                                snapshot.own_movement_classes.get(&u.id).cloned(),
                            ),
                        )
                    })
                    .collect(),
            );
            if self.maneuver_context.as_ref() != Some(&key) {
                self.maneuver_context = Some(key);
                self.maneuver_flanks.clear();
                self.terrain_state.clear();
            }
            self.maneuver_flanks
                .retain(|id, _| movers.iter().any(|(u, _, _)| u.id == *id));
            let axis = direction(target.position, order.rally);
            // Reuse the exact bounded cohort helper on a separate table;
            // restore fire flanks before any later fire/eligibility consumer.
            let fire_flanks =
                std::mem::replace(&mut self.flanks, std::mem::take(&mut self.maneuver_flanks));
            self.prepare_flanks(
                movers.iter().map(|(u, _, _)| (u.id, u.position)).collect(),
                target.position,
                axis,
            );
            self.maneuver_flanks = std::mem::replace(&mut self.flanks, fire_flanks);
            for request in requests.iter_mut().filter(|r| !r.fixed) {
                let Some(own) = snapshot.own(request.unit) else {
                    continue;
                };
                let Some(profile) = snapshot.profiles.get(&own.definition) else {
                    continue;
                };
                let range = range_context
                    .primary_reach_at(own, own.position, target)
                    .filter(|r| *r > 0.)
                    .unwrap_or(own.range);
                if let (Some((point, minimum, maximum)), Some((combat, outer))) = (
                    firing_geometry(
                        own,
                        target,
                        axis,
                        range,
                        request.radius,
                        profile.combat.front_limited,
                        None,
                        self.maneuver_flanks
                            .get(&own.id)
                            .copied()
                            .unwrap_or((1., 0)),
                    ),
                    request.firing_limit,
                ) {
                    // Raid activation excludes assignment limits. Reuse its free
                    // movement disk for the COMPLETE secondary F outer/tempo cap.
                    let secondary =
                        if self.maneuver_mode == RaidManeuverAnchor::ObservedObjectiveTempo {
                            outer
                        } else {
                            outer.min(request.preferred.distance(combat) + 64.)
                        };
                    if self.objective_group_role {
                        if crate::terrain_positioning::SecondaryCompatibility::objective_safety(
                            request,
                            combat,
                            order.kind == MissionKind::Raid,
                        )
                        .is_none()
                        {
                            complete_maneuver_requests = false;
                        }
                    } else {
                        request.movement_limit = Some((combat, secondary));
                    }
                    request
                        .exclusion_zones
                        .push((combat, request.minimum_firing_distance));
                    request.preferred = point;
                    request.minimum_firing_distance = minimum;
                    request.firing_limit =
                        Some((maximum.0, maximum.1.min(point.distance(maximum.0) + 64.)));
                    request.allow_annulus_recovery &= supported_annulus_recovery(
                        own.id,
                        Some(target.id),
                        snapshot,
                        engagement_units,
                        held_units,
                        authorized,
                    );
                    requested.insert(request.unit, point);
                } else {
                    complete_maneuver_requests = false;
                }
            }
        }
        if !complete_maneuver_requests {
            // No member may keep an unrewritten F-only request in a claimed
            // P/F group. Restore the entire real ordinary executor before
            // terrain search or candidate certification can consume it.
            *requests = maneuver_legacy.take().expect("ordinary F requests");
            *requested = maneuver_requested.take().expect("ordinary F destinations");
            primary = None;
            if let Some(report) = maneuver_anchor.as_mut() {
                report.reason = ManeuverAnchorReason::UnsupportedRequestEnvelope;
            }
        }
        if maneuver_anchor.is_some() && primary.is_none() {
            self.maneuver_context = None;
            self.maneuver_flanks.clear();
            self.terrain_state.clear();
        }
        ManeuverPreparation {
            maneuver_anchor,
            primary,
            maneuver_legacy,
            maneuver_requested,
        }
    }
}
