//! Current actor-legal occupancy of an already disclosed owned static body.
use crate::*;
use serde::{Deserialize, Serialize};

/// Current OWN native combat status. Alive ground combatants execute exactly
/// one native movement update per adapter physics frame; stun resets drive to
/// zero, while disabled/powered-off/builder control becomes braking. Missing
/// status cannot certify execution or contract a retained drive interval.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnGroundUpdate {
    pub observed_at: Tick,
    pub combat_time: f32,
    pub definition: String,
    pub alive: bool,
    pub active: bool,
    pub enabled: bool,
    pub powered: bool,
    pub building: bool,
    pub stunned: bool,
}
impl OwnGroundUpdate {
    pub fn valid_for(&self, s: &ActorSnapshot, id: UnitId) -> bool {
        self.combat_time.is_finite()
            && self.combat_time >= 0.
            && self.observed_at == s.tick
            && s.own(id)
                .is_some_and(|u| u.definition == self.definition && u.active == self.active)
            && s.profiles
                .get(&self.definition)
                .is_some_and(|p| p.combat.ground_movement)
    }
}

/// Optional adapter contract for a native router whose same-cell request has
/// exactly the requested goal as its only waypoint, independent of occupancy.
/// MiniBAR's GridRouter checks this before cache/search (routing.rs). This fact
/// discloses public grid geometry, never an obstacle query or hidden route.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnRouteGrid {
    pub cell_size: f32,
    pub cols: u32,
    pub rows: u32,
}
impl OwnRouteGrid {
    pub fn valid_for(self, map: Point2) -> bool {
        self.cell_size.is_finite()
            && self.cell_size > 0.
            && self.cols > 0
            && self.rows > 0
            && self
                .cols
                .checked_mul(self.rows)
                .is_some_and(|n| n <= 16_777_216)
            && self.cols == (map.x / self.cell_size).ceil() as u32
            && self.rows == (map.z / self.cell_size).ceil() as u32
    }
    /// Exactly OccupancyGrid::coord_to_cell arithmetic, including f32 division.
    pub fn cell(self, p: Point2) -> Option<(u32, u32)> {
        if !p.finite()
            || p.x < 0.
            || p.z < 0.
            || !self.cell_size.is_finite()
            || self.cell_size <= 0.
        {
            return None;
        }
        let col = (p.x / self.cell_size) as u32;
        let row = (p.z / self.cell_size) as u32;
        (col < self.cols && row < self.rows).then_some((col, row))
    }
    pub(crate) fn bounds(self, cell: (u32, u32)) -> (Point2, Point2) {
        (
            Point2::new(
                cell.0 as f32 * self.cell_size,
                cell.1 as f32 * self.cell_size,
            ),
            Point2::new(
                ((cell.0 + 1) as f32 * self.cell_size).next_down(),
                ((cell.1 + 1) as f32 * self.cell_size).next_down(),
            ),
        )
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnStaticOccupancy {
    pub definition: String,
    /// The nominal physical circle remains at this independently observed pose.
    pub reported_center: Point2,
    /// Complete current occupied-cell bounds. This anchor may differ from pose.
    pub min: Point2,
    pub max: Point2,
}
impl OwnStaticOccupancy {
    pub fn valid_for(&self, s: &ActorSnapshot, id: UnitId) -> bool {
        let Some(u) = s.own(id) else { return false };
        let Some(p) = s.profiles.get(&u.definition) else {
            return false;
        };
        let extent = p
            .combat
            .static_footprint
            .filter(|f| f.valid())
            .map(|f| f32::from(f.cells_x.max(f.cells_z)) * 8. + 16.)
            .unwrap_or(528.);
        u.definition == self.definition
            && u.position == self.reported_center
            && u.speed == 0.
            && matches!(
                u.role,
                UnitRole::Structure | UnitRole::Factory | UnitRole::Builder
            )
            && self.min.finite()
            && self.max.finite()
            && self.min.x >= 0.
            && self.min.z >= 0.
            && self.min.x < self.max.x
            && self.min.z < self.max.z
            && self.max.x <= s.map_size.x
            && self.max.z <= s.map_size.z
            && [
                self.min.x - self.reported_center.x,
                self.max.x - self.reported_center.x,
                self.min.z - self.reported_center.z,
                self.max.z - self.reported_center.z,
            ]
            .iter()
            .all(|v| v.abs() <= extent)
    }
    pub fn rectangle(&self) -> crate::static_footprint::Rect {
        crate::static_footprint::Rect {
            min: self.min,
            max: self.max,
        }
    }
}
