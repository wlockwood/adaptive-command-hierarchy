//! Select and renew one authorized observer without changing combat focus.
use super::*;

pub(super) struct SightSelection<'a> {
    pub sight_focus: Option<&'a Contact>,
    pub witness_limit: Option<(UnitId, Point2, f32)>,
    pub sight_conflict: Option<&'static str>,
}

impl CombatPositioner {
    pub(super) fn select_sight_witness<'snapshot>(
        &mut self,
        batch: &PositioningBatch<'_, 'snapshot>,
        combat: &CombatAssessment<'snapshot>,
    ) -> SightSelection<'snapshot> {
        let PositioningBatch {
            order,
            snapshot,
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
            longest,
            own_power,
        } = *combat;
        let exchanging = |c: &&Contact| batch.exchanging(c);
        let mut sight_conflict = None;
        let observer_cap = |u: &OwnUnit, f: &Contact| {
            if u.role != UnitRole::Combat
                || u.speed <= 0.0
                || u.range <= 0.0
                || !engagement_units.contains(&u.id)
                || held_units.contains(&u.id)
                || !authorized.contains(&u.id)
            {
                return None;
            }
            let sight = *snapshot.own_sight_ranges.get(&u.id)?;
            if !sight.is_finite() || sight <= 16.0 + f.position_error {
                return None;
            }
            let maximum = (sight - 16.0 - f.position_error).min(u.range * 0.98);
            let radius = snapshot
                .profiles
                .get(&u.definition)
                .map_or(16.0, |p| p.combat.radius.max(8.0));
            let minimum = (u.range * 0.75).max(radius + 24.0);
            (maximum.is_finite() && maximum >= minimum + 0.02).then_some(maximum)
        };

        // Search geometry never becomes the platoon's current combat focus:
        // it must not alter axes, flank state, line staging, or travel modes.
        let retained_sight_focus = self.sight_witness.as_ref().and_then(|job| {
            snapshot.contacts.iter().find(|contact| {
                order.target == Some(job.target)
                    && contact.id == job.target
                    && (contact.current()
                        || matches!(
                            contact.visibility,
                            Visibility::Ghost | Visibility::Remembered
                        ))
                    && contact.position_error <= 64.0
                    && order.region.contains(contact.position)
                    && exchanging(contact)
                    && movers.iter().any(|(unit, _, _)| {
                        unit.id == job.unit && observer_cap(unit, contact).is_some()
                    })
            })
        });
        let sight_focus = retained_sight_focus.or(focus).or_else(|| {
            if !self.maintain_target_sight || !allowed || order.kind != MissionKind::Raid {
                return None;
            }
            order.target.and_then(|id| snapshot.contacts.iter().find(|c| {
                c.id == id && matches!(c.visibility, Visibility::Ghost | Visibility::Remembered)
                    && c.position_error <= 64.0 && order.region.contains(c.position) && exchanging(c)
            }))
        }).filter(|f| {
            self.maintain_target_sight
                && allowed
                && !superior
                && order.kind == MissionKind::Raid
                && order.target == Some(f.id)
                && matches!(order.success, SuccessCondition::Destroy { target } if target == f.id)
                && f.health_fraction != Some(0.0)
                && snapshot.profile_for_contact(f).is_some_and(|p| {
                    p.role == UnitRole::Factory
                        && p.speed == 0.0
                        && p.range == 0.0
                        && p.damage == 0.0
                })
                // Keep the existing superiority guard local to a remembered
                // search location; global focus and its report stay current.
                && (focus.is_some_and(|current| current.id == f.id) || own_power > 0.0 && snapshot.current_contacts()
                    .filter(|c| c.position.distance(f.position) <= longest.max(600.0))
                    .filter_map(|c| snapshot.profile_for_contact(c).filter(|p| p.role == UnitRole::Combat)
                        .map(|p| (p.health * c.health_fraction.unwrap_or(1.0) * p.combat.nominal_dps).sqrt()))
                    .sum::<f32>() <= own_power * 2.0)
        });
        let witness_limit = if let Some(f) = sight_focus {
            let cap = |u: &OwnUnit| observer_cap(u, f);
            let current_permission = |p: &CommandProposal| {
                p.mission == Some(order.key()) && snapshot.tick <= p.valid_until
            };
            let latched = self
                .sight_witness
                .as_ref()
                .filter(|w| w.target == f.id)
                .and_then(|w| {
                    movers
                        .iter()
                        .find(|(u, _, p)| {
                            u.id == w.unit
                                && p.owner == w.owner
                                && p.epoch == w.epoch
                                && current_permission(p)
                                && cap(u).is_some()
                        })
                        // A fresh valid proposal may renew the same physical job.
                        // Validate its current mission/engagement permission; an
                        // obsolete token never supplies that permission itself.
                        .or_else(|| {
                            movers.iter().find(|(u, _, p)| {
                                u.id == w.unit && current_permission(p) && cap(u).is_some()
                            })
                        })
                });
            let independent_observer = snapshot.units.iter().any(|u| {
                u.active
                    && u.health > 0.0
                    && snapshot.own_sight_ranges.get(&u.id).is_some_and(|sight| {
                        *sight > 16.0 + f.position_error
                            && u.position.distance(f.position) + f.position_error <= *sight - 16.0
                    })
            });
            // Do not send an extra long-range unit forward while an existing
            // authorized member is already approaching its ordinary firing
            // station inside sight. The intervention is only needed when the
            // unchanged station geometry would leave every observer outside.
            // Only current-focus execution actually assigns the ordinary
            // firing ring. A ghost can count only a real prior assignment
            // that still matches this proposal's ordinary goal.
            let planned_observer = if f.current() {
                movers.iter().any(|(u, _, p)| {
                    if u.role != UnitRole::Combat
                        || u.speed <= 0.0
                        || u.range <= 0.0
                        || !current_permission(p)
                        || !engagement_units.contains(&u.id)
                        || held_units.contains(&u.id)
                    {
                        return false;
                    }
                    let Some(sight) = snapshot
                        .own_sight_ranges
                        .get(&u.id)
                        .filter(|s| s.is_finite())
                    else {
                        return false;
                    };
                    let facts = snapshot.profiles.get(&u.definition).map(|p| &p.combat);
                    let radius = facts.map_or(16.0, |p| p.radius.max(8.0));
                    let distance = u.position.distance(f.position);
                    let ordinary_radius = if facts.is_some_and(|p| p.front_limited)
                        && distance >= u.range * 0.55
                        && distance <= u.range * 0.94
                    {
                        self.stations
                            .get(&u.id)
                            .filter(|old| old.point.distance(u.position) <= 24.0)
                            .map_or(distance, |old| old.point.distance(f.position))
                    } else {
                        (u.range * 0.82).max(radius + 24.0)
                    };
                    ordinary_radius + f.position_error <= *sight - 16.0
                })
            } else {
                let latched_witness = self
                    .sight_witness
                    .as_ref()
                    .filter(|w| w.target == f.id)
                    .map(|w| w.unit);
                movers.iter().any(|(u, raw, p)| {
                    if u.role != UnitRole::Combat
                        || u.speed <= 0.0
                        || u.range <= 0.0
                        || !current_permission(p)
                        || !engagement_units.contains(&u.id)
                        || held_units.contains(&u.id)
                        || latched_witness == Some(u.id)
                    {
                        return false;
                    }
                    let Some(sight) = snapshot
                        .own_sight_ranges
                        .get(&u.id)
                        .filter(|s| s.is_finite())
                    else {
                        return false;
                    };
                    let Some(old) = self.stations.get(&u.id).filter(|old| {
                        old.owner == p.owner
                            && old.epoch == p.epoch
                            && old.requested.distance(*raw) < 12.0
                    }) else {
                        return false;
                    };
                    old.point.distance(f.position) + f.position_error <= *sight - 16.0
                })
            };
            let chosen = latched.or_else(|| {
                if independent_observer || planned_observer {
                    return None;
                }
                movers
                    .iter()
                    .filter(|(u, _, p)| current_permission(p) && cap(u).is_some())
                    .min_by(|(a, _, _), (b, _, _)| {
                        (a.position.distance(f.position) - cap(a).unwrap())
                            .max(0.0)
                            .total_cmp(
                                &(b.position.distance(f.position) - cap(b).unwrap()).max(0.0),
                            )
                            .then_with(|| a.id.cmp(&b.id))
                    })
            });
            if let Some((u, _, p)) = chosen {
                self.sight_witness = Some(SightWitness {
                    unit: u.id,
                    target: f.id,
                    owner: p.owner,
                    epoch: p.epoch,
                });
                Some((u.id, f.position, cap(u).expect("eligible witness")))
            } else {
                self.sight_witness = None;
                if !independent_observer && !planned_observer {
                    sight_conflict = Some("target_sight_no_legal_observer_annulus");
                }
                None
            }
        } else {
            self.sight_witness = None;
            None
        };
        SightSelection {
            sight_focus,
            witness_limit,
            sight_conflict,
        }
    }
}
