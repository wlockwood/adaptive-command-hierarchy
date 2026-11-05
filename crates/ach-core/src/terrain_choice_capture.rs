//! Pure per-selection capture adapters for the terrain choice work (ACH-1054
//! H2, ACH-1092 R1/C0).
//!
//! Nothing here calls the navigator or changes any behavior. It turns facts the
//! route navigator already computes at each fresh selection into
//! (a) `terrain_choice::CandidateFacts` and (b) one compact, serializable
//! `SelectionRecord` row carrying the exact 31 route-v1 inputs, the legality
//! mask, per-candidate polyline hashes, the applied action and the pin status.
//! The opt-in navigator hook calls `SelectionRecord::capture` at fresh legal
//! selections. Final host issuance is correlated separately by the compact runner.
use crate::Point2;
use crate::terrain_choice::{
    CandidateFacts, ChoiceError, PinKey, PinStatus, Reach, V1Refresh, polyline_hash,
};
use crate::terrain_route_policy::{INPUT_NAMES, RouteCandidateFacts, RouteFeatures};
use serde::{Serialize, Deserialize};

pub const CAPTURE_SCHEMA: &str = "ach-route-selection-capture-v1";

/// Adapt a navigator route candidate. The caller guarantees the candidate is a
/// body-clear route that ends at the unit's mission goal (that is how the
/// navigator builds both kinds), so reachability is proved and the final goal
/// is retained. `own_structure_clear` is `Some(true)` only when the route was
/// searched against the actor-known own structure set; nanoframes and
/// structures the actor does not know stay `None`. Relief, sensor and fire
/// usefulness are station facts and stay unknown for a route.
pub fn route_candidate_to_choice_facts(
    candidate: &RouteCandidateFacts,
    start_elevation: Option<f32>,
    own_structure_clear: Option<bool>,
) -> CandidateFacts {
    CandidateFacts {
        reach: Reach::Reachable,
        length: candidate.length,
        height_change: candidate
            .maximum_elevation
            .zip(start_elevation)
            .map(|(peak, start)| peak - start),
        relief: None,
        min_width: candidate.minimum_width,
        threat_cost: candidate.threat_cost,
        sensor_gain: None,
        fire_gain: None,
        own_structure_clear,
        retains_final_goal: true,
    }
}

/// Geometry identity of a route, from its waypoints (never from scalar facts).
pub fn route_hash(waypoints: &[Point2]) -> u64 {
    let points: Vec<(f32, f32)> = waypoints.iter().map(|p| (p.x, p.z)).collect();
    polyline_hash(&points)
}

// Runtime decision details stringify identifiers for exact browser display.
// Compact transport also accepts the original numeric DTO representation;
// neither path may round a full-width identifier through a float.
#[derive(Deserialize)]
#[serde(untagged)]
enum RouteIdentifierWire {
    Number(u64),
    Decimal(String),
}
impl RouteIdentifierWire {
    fn number(self) -> Result<u64, &'static str> {
        match self {
            Self::Number(value) => Ok(value),
            Self::Decimal(value) if !value.is_empty() && value.len() <= 20
                && value.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                value.parse().map_err(|_| "route identifier exceeds u64")
            }
            _ => Err("route identifier must be an unsigned decimal u64"),
        }
    }
}
fn deserialize_route_identifier<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    use serde::de::Error;
    RouteIdentifierWire::deserialize(d)?.number().map_err(D::Error::custom)
}
fn deserialize_optional_route_identifier<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<u64>, D::Error> {
    use serde::de::Error;
    Option::<RouteIdentifierWire>::deserialize(d)?
        .map(RouteIdentifierWire::number).transpose().map_err(D::Error::custom)
}

/// One row per fresh selection. Cached and deferred reports produce no row, so
/// the row count is the number of selections, not of ticks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelectionRecord {
    pub schema: String,
    /// Stable identity of this selection: hash of unit, tick and pin key.
    pub selection_id: u64,
    #[serde(deserialize_with = "deserialize_route_identifier")]
    pub unit: u64,
    pub tick: u64,
    pub mission_key: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission_id: Option<u64>,
    pub owner: u64,
    pub epoch: u64,
    /// Selection ordinal for this unit's pin (0 when no pin is active).
    pub refresh_index: u32,
    /// Exact route-v1 input vector (31 names in `INPUT_NAMES` order).
    pub inputs: Vec<f32>,
    /// Legality of `[shortest, safer]` at this selection.
    pub mask: [bool; 2],
    pub polyline_hashes: [Option<u64>; 2],
    /// Both kinds legal with different geometry; otherwise no effective choice.
    pub candidates_distinct: bool,
    /// What the mode's own rule would pick (greedy model, Safer gate, ...).
    pub rule_choice: Option<usize>,
    /// Action actually applied (pin applied, pin fallback, or the rule).
    pub applied_action: Option<usize>,
    /// `applied`, `fallback_this_refresh`, `ended`, or `unpinned`.
    pub pin_status: String,
    /// Navigator proposal identity; final host authorization is separate.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "deserialize_optional_route_identifier")]
    pub proposal_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission_revision: Option<u64>,
    /// After route station spreading, before final host authorization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed_waypoint: Option<Point2>,
    /// Conservative complete-path facts; never substituted for corridor capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_facts: Option<[Option<crate::terrain_choice_facts::PathFacts>; 2]>,
}

impl SelectionRecord {
    /// Build a row. `refresh` is `Some` when a pin governed this selection.
    /// Fails (instead of clamping) when the features are not the 31 route-v1
    /// inputs, are non-finite, or the applied action is not in the mask.
    #[allow(clippy::too_many_arguments)]
    pub fn capture(
        unit: u64,
        tick: u64,
        key: &PinKey,
        features: &RouteFeatures,
        polyline_hashes: [Option<u64>; 2],
        rule_choice: Option<usize>,
        refresh: Option<&V1Refresh>,
    ) -> Result<Self, ChoiceError> {
        if features.inputs.len() != INPUT_NAMES.len()
            || features.inputs.iter().any(|v| !v.is_finite())
        {
            return Err(ChoiceError::Invalid("route-v1 inputs"));
        }
        let mask = features.action_mask;
        let (applied_action, pin_status, refresh_index, distinct) = match refresh {
            Some(r) => (
                r.action,
                match r.record.status {
                    PinStatus::Applied => "applied",
                    PinStatus::FallbackThisRefresh => "fallback_this_refresh",
                    PinStatus::Ended => "ended",
                },
                r.record.refresh,
                r.candidates_distinct,
            ),
            None => (
                rule_choice,
                "unpinned",
                0,
                mask[0]
                    && mask[1]
                    && matches!((polyline_hashes[0], polyline_hashes[1]), (Some(a), Some(b)) if a != b),
            ),
        };
        if applied_action.is_some_and(|a| a > 1 || !mask[a]) || rule_choice.is_some_and(|a| a > 1) {
            return Err(ChoiceError::Invalid("applied action outside mask"));
        }
        let mut id = 0xcbf2_9ce4_8422_2325u64;
        for word in [
            unit,
            tick,
            key.mission_key,
            key.owner,
            key.epoch,
            key.class_hash,
            u64::from(key.goal_bits.0),
            u64::from(key.goal_bits.1),
        ] {
            for byte in word.to_le_bytes() {
                id ^= u64::from(byte);
                id = id.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        Ok(Self {
            schema: CAPTURE_SCHEMA.into(),
            selection_id: id,
            unit,
            tick,
            mission_key: key.mission_key,
            mission_id: None,
            owner: key.owner,
            epoch: key.epoch,
            refresh_index,
            inputs: features.inputs.clone(),
            mask,
            polyline_hashes,
            candidates_distinct: distinct,
            rule_choice,
            applied_action,
            pin_status: pin_status.into(),
            proposal_id: None,
            mission_revision: None,
            proposed_waypoint: None,
            path_facts: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain_choice::{RoutePin, V1_SAFER, V1_SHORTEST};

    fn key(epoch: u64) -> PinKey {
        PinKey {
            mission_key: 1,
            owner: 2,
            epoch,
            class_hash: 3,
            goal_bits: (10.0f32.to_bits(), 20.0f32.to_bits()),
        }
    }

    fn features(mask: [bool; 2]) -> RouteFeatures {
        RouteFeatures {
            schema_version: 1,
            inputs: vec![0.25; INPUT_NAMES.len()],
            action_mask: mask,
        }
    }

    fn route(threat: f64, peak: Option<f32>, width: Option<f32>) -> RouteCandidateFacts {
        RouteCandidateFacts {
            length: 1_000.0,
            threat_cost: threat,
            maximum_elevation: peak,
            minimum_width: width,
            waypoints: 4,
        }
    }

    #[test]
    fn adapter_keeps_unknown_unknown_and_uses_peak_climb() {
        let facts =
            route_candidate_to_choice_facts(&route(7.0, Some(130.0), None), Some(100.0), None);
        assert_eq!(facts.reach, Reach::Reachable);
        assert_eq!(facts.height_change, Some(30.0));
        assert_eq!(facts.min_width, None);
        assert_eq!(facts.own_structure_clear, None);
        assert_eq!(
            (facts.relief, facts.sensor_gain, facts.fire_gain),
            (None, None, None)
        );
        assert!(facts.retains_final_goal);
        // Missing start or peak elevation is unknown, not zero.
        let unknown =
            route_candidate_to_choice_facts(&route(0.0, Some(130.0), Some(90.0)), None, Some(true));
        assert_eq!(unknown.height_change, None);
        assert_eq!(unknown.min_width, Some(90.0));
        assert_eq!(unknown.own_structure_clear, Some(true));
    }

    #[test]
    fn route_hash_is_geometry_not_facts() {
        let a = [Point2::new(0.0, 0.0), Point2::new(5.0, 5.0)];
        let b = [Point2::new(0.0, 0.0), Point2::new(5.0, 40.0)];
        assert_eq!(route_hash(&a), route_hash(&a));
        assert_ne!(route_hash(&a), route_hash(&b));
    }

    #[test]
    fn pinned_capture_rows_track_each_refresh() {
        let mut pin = RoutePin::new_route_v1(key(1), V1_SAFER).unwrap();
        let hashes = [Some(1), Some(2)];
        let mut rows = vec![];
        for (tick, mask) in [
            (100u64, [true, true]),
            (190, [true, false]),
            (280, [true, true]),
        ] {
            let h = [hashes[0], mask[1].then_some(2)];
            let r = pin.refresh_route_v1(&key(1), mask, h, V1_SHORTEST);
            rows.push(
                SelectionRecord::capture(9, tick, &key(1), &features(mask), h, Some(0), Some(&r))
                    .unwrap(),
            );
        }
        let status: Vec<_> = rows.iter().map(|r| r.pin_status.as_str()).collect();
        assert_eq!(status, ["applied", "fallback_this_refresh", "applied"]);
        let applied: Vec<_> = rows.iter().map(|r| r.applied_action).collect();
        assert_eq!(applied, [Some(1), Some(0), Some(1)]);
        assert_eq!(rows[2].refresh_index, 2);
        assert!(rows[0].candidates_distinct && !rows[1].candidates_distinct);
        assert_ne!(rows[0].selection_id, rows[2].selection_id);
        let json = serde_json::to_string(&rows[0]).unwrap();
        assert!(json.contains("ach-route-selection-capture-v1"));
        assert!(json.contains("\"pin_status\":\"applied\""));
    }

    #[test]
    fn unpinned_row_uses_the_rule_and_rejects_bad_input() {
        let row = SelectionRecord::capture(
            1,
            5,
            &key(1),
            &features([true, true]),
            [Some(4), Some(4)],
            Some(1),
            None,
        )
        .unwrap();
        assert_eq!((row.pin_status.as_str(), row.applied_action), ("unpinned", Some(1)));
        assert!(!row.candidates_distinct, "identical geometry is no choice");
        let mut short = features([true, true]);
        short.inputs.pop();
        assert!(SelectionRecord::capture(1, 5, &key(1), &short, [None, None], None, None).is_err());
        let mut nan = features([true, true]);
        nan.inputs[3] = f32::NAN;
        assert!(SelectionRecord::capture(1, 5, &key(1), &nan, [None, None], None, None).is_err());
        // An action outside the mask is rejected, not recorded.
        assert!(
            SelectionRecord::capture(
                1,
                5,
                &key(1),
                &features([true, false]),
                [None, None],
                Some(1),
                None
            )
            .is_err()
        );
    }
}
