//! Public extractor-site itinerary driven exclusively by legal observations.
use minibar::entity::EntityId;
use minibar::model::Vec2;
use minibar::strategy::{ObservationVisibility, StrategyObservation};
use minibar::world::WitnessedDestruction;
use std::collections::BTreeSet;

const SITE_RADIUS: f32 = 64.0;
const EMPTY_DWELL_TICKS: u64 = 300;

pub struct RaidItinerary {
    remaining: Vec<Vec2>,
    extractor_definition: String,
    seen_extractors: BTreeSet<EntityId>,
    visible_extractors: Vec<Vec2>,
    empty_since: Option<u64>,
}

impl RaidItinerary {
    pub fn new(mut sites: Vec<Vec2>, first: Vec2, extractor_definition: String) -> Self {
        let mut ordered = Vec::with_capacity(sites.len());
        let mut previous = first;
        while !sites.is_empty() {
            let next = sites
                .iter()
                .enumerate()
                .min_by(|(ai, a), (bi, b)| {
                    previous
                        .distance_squared(**a)
                        .total_cmp(&previous.distance_squared(**b))
                        .then_with(|| ai.cmp(bi))
                })
                .map(|(index, _)| index)
                .unwrap();
            previous = sites.remove(next);
            ordered.push(previous);
        }
        Self {
            remaining: ordered,
            extractor_definition,
            seen_extractors: BTreeSet::new(),
            visible_extractors: Vec::new(),
            empty_since: None,
        }
    }

    pub fn observe(
        &mut self,
        tick: u64,
        position: Vec2,
        _weapon_range: f32,
        observation: &StrategyObservation,
        deaths: &[WitnessedDestruction],
    ) {
        let Some(site) = self.goal() else {
            return;
        };
        // A teammate may clear a later site before this unit changes legs.
        // Consume that legal proof now rather than losing it with the queue.
        self.remaining.retain(|candidate| {
            *candidate == site
                || !deaths.iter().any(|death| {
                    death.tick <= tick
                        && death.definition == self.extractor_definition
                        && candidate.distance_squared(death.position) <= SITE_RADIUS * SITE_RADIUS
                })
        });
        // This queue already contains only legally disclosed hostile deaths.
        // Identity proves a previously seen target; position also permits a
        // teammate's witnessed kill before this actor ever reached the site.
        if deaths.iter().any(|death| {
            death.tick <= tick
                && death.definition == self.extractor_definition
                && (self.seen_extractors.contains(&death.victim)
                    || site.distance_squared(death.position) <= SITE_RADIUS * SITE_RADIUS)
        }) {
            self.advance();
            return;
        }
        self.visible_extractors.clear();
        let mut ghost_at_site = false;
        for contact in &observation.entities {
            if contact.side == observation.side {
                continue;
            }
            let matches_site = contact.definition.as_deref()
                == Some(self.extractor_definition.as_str())
                && site.distance_squared(contact.position) <= SITE_RADIUS * SITE_RADIUS;
            match contact.visibility {
                ObservationVisibility::LineOfSight if matches_site => {
                    self.seen_extractors.insert(contact.id);
                    self.visible_extractors.push(contact.position);
                }
                ObservationVisibility::Ghost
                    if matches_site || self.seen_extractors.contains(&contact.id) =>
                {
                    ghost_at_site = true;
                }
                _ => {}
            }
        }
        // Absence from an observation is not destruction. In particular, a
        // previously identified extractor stays uncleared when LOS or even
        // its ghost record disappears temporarily.
        if !self.seen_extractors.is_empty()
            || !self.visible_extractors.is_empty()
            || ghost_at_site
            || position.distance_squared(site) > SITE_RADIUS * SITE_RADIUS
        {
            self.empty_since = None;
            return;
        }
        let since = *self.empty_since.get_or_insert(tick);
        if tick.saturating_sub(since) >= EMPTY_DWELL_TICKS {
            self.advance();
        }
    }

    pub fn goal(&self) -> Option<Vec2> {
        self.remaining.first().copied()
    }

    pub fn transit_required(&self, position: Vec2, weapon_range: f32) -> bool {
        let Some(site) = self.goal() else {
            return false;
        };
        let range = if weapon_range.is_finite() {
            weapon_range.max(0.0)
        } else {
            0.0
        };
        if self
            .visible_extractors
            .iter()
            .any(|target| position.distance_squared(*target) <= range * range)
        {
            return false;
        }
        position.distance_squared(site) > SITE_RADIUS * SITE_RADIUS
    }

    fn advance(&mut self) {
        if !self.remaining.is_empty() {
            self.remaining.remove(0);
        }
        self.seen_extractors.clear();
        self.visible_extractors.clear();
        self.empty_since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minibar::entity::EntityId;
    use minibar::strategy::{
        ObservationVisibility, ObservedEntity, ResourceObservation, StrategyEntityKind,
    };

    fn point(x: f32, z: f32) -> Vec2 {
        Vec2::new(x, z)
    }

    fn observation(entities: Vec<ObservedEntity>) -> StrategyObservation {
        let resources = ResourceObservation {
            stored: 0.0,
            capacity: 0.0,
            income_per_second: 0.0,
            expense_per_second: 0.0,
        };
        StrategyObservation {
            tick: 0,
            side: 1,
            map_size: point(4096.0, 4096.0),
            metal: resources,
            energy: resources,
            entities,
            fire_intents: Vec::new(),
            resource_sites: Vec::new(),
        }
    }

    fn extractor(visibility: ObservationVisibility) -> ObservedEntity {
        ObservedEntity {
            id: EntityId::new(7, 0),
            side: 0,
            definition: Some("armmex".into()),
            kind: StrategyEntityKind::Structure,
            position: point(0.0, 0.0),
            health_fraction: None,
            visibility,
            age_seconds: 0.0,
            position_error: 0.0,
            reclaim_resources: None,
            reclaim_time: None,
        }
    }

    fn itinerary() -> RaidItinerary {
        RaidItinerary::new(
            vec![point(1000.0, 0.0), point(0.0, 0.0), point(100.0, 0.0)],
            point(2.0, 0.0),
            "armmex".into(),
        )
    }

    #[test]
    fn witnessed_future_site_loss_is_retained_after_switching_sites() {
        let mut raid = itinerary();
        let later = WitnessedDestruction {
            victim: EntityId::new(10, 0),
            tick: 10,
            position: point(100.0, 0.0),
            definition: "armmex".into(),
        };
        raid.observe(10, point(0.0, 0.0), 300.0, &observation(vec![]), &[later]);
        assert_eq!(raid.goal(), Some(point(0.0, 0.0)));
        let current = WitnessedDestruction {
            victim: EntityId::new(9, 0),
            tick: 20,
            position: point(0.0, 0.0),
            definition: "armmex".into(),
        };
        raid.observe(20, point(0.0, 0.0), 300.0, &observation(vec![]), &[current]);
        assert_eq!(raid.goal(), Some(point(1000.0, 0.0)));
    }

    #[test]
    fn known_site_is_not_completed_by_ghost_or_temporary_contact_loss() {
        let mut raid = itinerary();
        raid.observe(
            0,
            point(0.0, 0.0),
            300.0,
            &observation(vec![extractor(ObservationVisibility::LineOfSight)]),
            &[],
        );
        raid.observe(
            300,
            point(1000.0, 0.0),
            300.0,
            &observation(vec![extractor(ObservationVisibility::Ghost)]),
            &[],
        );
        raid.observe(900, point(0.0, 0.0), 300.0, &observation(vec![]), &[]);
        raid.observe(1500, point(0.0, 0.0), 300.0, &observation(vec![]), &[]);
        assert_eq!(raid.goal(), Some(point(0.0, 0.0)));
    }

    #[test]
    fn witnessed_death_advances_to_nearest_remaining_public_site_from_anywhere() {
        let mut raid = itinerary();
        let death = WitnessedDestruction {
            victim: EntityId::new(9, 0),
            tick: 30,
            position: point(0.0, 0.0),
            definition: "armmex".into(),
        };
        raid.observe(
            30,
            point(3000.0, 0.0),
            300.0,
            &observation(vec![]),
            &[death],
        );
        assert_eq!(raid.goal(), Some(point(100.0, 0.0)));
    }

    #[test]
    fn empty_public_site_requires_a_continuous_300_tick_visit() {
        let mut raid = itinerary();
        let empty = observation(vec![]);
        raid.observe(0, point(0.0, 0.0), 300.0, &empty, &[]);
        raid.observe(299, point(0.0, 0.0), 300.0, &empty, &[]);
        assert_eq!(raid.goal(), Some(point(0.0, 0.0)));
        raid.observe(300, point(0.0, 0.0), 300.0, &empty, &[]);
        assert_eq!(raid.goal(), Some(point(100.0, 0.0)));
    }

    #[test]
    fn visible_extractor_in_weapon_range_is_shooting_instead_of_transit() {
        let mut raid = itinerary();
        raid.observe(
            0,
            point(200.0, 0.0),
            300.0,
            &observation(vec![extractor(ObservationVisibility::LineOfSight)]),
            &[],
        );
        assert!(!raid.transit_required(point(200.0, 0.0), 300.0));
        assert!(raid.transit_required(point(500.0, 0.0), 300.0));
    }

    #[test]
    fn all_sites_done_have_no_goal_or_transit() {
        let mut raid = RaidItinerary::new(vec![point(0.0, 0.0)], point(0.0, 0.0), "armmex".into());
        raid.observe(0, point(0.0, 0.0), 300.0, &observation(vec![]), &[]);
        raid.observe(300, point(0.0, 0.0), 300.0, &observation(vec![]), &[]);
        assert_eq!(raid.goal(), None);
        assert!(!raid.transit_required(point(1000.0, 0.0), 300.0));
    }
}
