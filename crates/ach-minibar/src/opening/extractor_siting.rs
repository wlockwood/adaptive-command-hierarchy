//! Source-only resource binding and bounded geometry. No World or authority.
use ach_core::{Point2, opening::BuildFacing};
use minibar::{CompiledMap, model::UnitDef};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExtractorNodeBinding {
    pub node: u16,
    pub position: Point2,
    pub output: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SitingFailure {
    UnsupportedContinuous,
    InvalidSource,
    NoNode,
    NoYield,
    Disjoint,
    BoundedUnknown,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NodeCandidate {
    pub binding: ExtractorNodeBinding,
    pub offset: bool,
    pub geometry_checks: u8,
}
pub(super) fn bind_observed(
    map: &CompiledMap,
    target: &UnitDef,
    position: Point2,
) -> Result<ExtractorNodeBinding, SitingFailure> {
    if map.metal_field.is_some() {
        return Err(SitingFailure::UnsupportedContinuous);
    }
    if !position.finite()
        || position.x < 0.
        || position.z < 0.
        || position.x > map.width
        || position.z > map.depth
        || !target.strategic.extract_range.is_finite()
        || target.strategic.extract_range <= 0.
        || !target.strategic.extracts_metal.is_finite()
        || target.strategic.extracts_metal <= 0.
    {
        return Err(SitingFailure::InvalidSource);
    }
    // Observed entity positions are actual extraction coordinates. Re-snapping
    // them here could change the nearest-node identity across a source tie.
    let node = map
        .nearest_metal_node(position.x, position.z, target.strategic.extract_range)
        .ok_or(SitingFailure::NoNode)?;
    let output = map.metal_yield_at(position.x, position.z, target.strategic.extract_range) as f64
        * target.strategic.extracts_metal as f64;
    if !output.is_finite() || output <= 0. {
        return Err(SitingFailure::NoYield);
    }
    Ok(ExtractorNodeBinding {
        node: u16::try_from(node).map_err(|_| SitingFailure::InvalidSource)?,
        position,
        output,
    })
}
fn native_facing(facing: BuildFacing) -> minibar::BuildFacing {
    match facing {
        BuildFacing::East => minibar::BuildFacing::East,
        BuildFacing::West => minibar::BuildFacing::West,
        BuildFacing::North => minibar::BuildFacing::North,
        BuildFacing::South => minibar::BuildFacing::South,
    }
}
pub(super) fn bind_planned(
    map: &CompiledMap,
    target: &UnitDef,
    position: Point2,
    facing: BuildFacing,
) -> Result<ExtractorNodeBinding, SitingFailure> {
    if !position.finite() || target.strategic.footprint.contains(&0) {
        return Err(SitingFailure::InvalidSource);
    }
    let snapped = minibar::placement::snap_position(
        minibar::Vec2::new(position.x, position.z),
        target.strategic.footprint,
        native_facing(facing),
    );
    bind_observed(map, target, Point2::new(snapped.x, snapped.z))
}
pub(super) fn candidate_for_node(
    map: &CompiledMap,
    target: &UnitDef,
    node: usize,
    builder: Point2,
    home_constraint: Option<(Point2, f32)>,
) -> Result<NodeCandidate, SitingFailure> {
    if map.metal_field.is_some() {
        return Err(SitingFailure::UnsupportedContinuous);
    }
    if !builder.finite() {
        return Err(SitingFailure::InvalidSource);
    }
    let source_node = map.metal_nodes.get(node).ok_or(SitingFailure::NoNode)?;
    let center = Point2::new(source_node.x, source_node.z);
    let binding = bind_planned(map, target, center, BuildFacing::East)?;
    let Some((home, radius)) = home_constraint else {
        return (usize::from(binding.node) == node)
            .then_some(NodeCandidate {
                binding,
                offset: false,
                geometry_checks: 0,
            })
            .ok_or(SitingFailure::BoundedUnknown);
    };
    if !home.finite() || !radius.is_finite() || radius <= 0. {
        return Err(SitingFailure::InvalidSource);
    }
    if home.distance(binding.position) <= radius {
        return (usize::from(binding.node) == node)
            .then_some(NodeCandidate {
                binding,
                offset: false,
                geometry_checks: 0,
            })
            .ok_or(SitingFailure::BoundedUnknown);
    }
    let distance = home.distance(center);
    let sum = radius + target.strategic.extract_range;
    if !distance.is_finite() || !sum.is_finite() || distance <= 0. {
        return Err(SitingFailure::InvalidSource);
    }
    if distance > sum {
        return Err(SitingFailure::Disjoint);
    }
    let projection = Point2::new(
        home.x + (center.x - home.x) * (radius / distance),
        home.z + (center.z - home.z) * (radius / distance),
    );
    let snapped = minibar::placement::snap_position(
        minibar::Vec2::new(projection.x, projection.z),
        target.strategic.footprint,
        minibar::BuildFacing::East,
    );
    let mut positions = vec![];
    for dx in [-16., 0., 16.] {
        for dz in [-16., 0., 16.] {
            let position = Point2::new(snapped.x + dx, snapped.z + dz);
            if !positions.contains(&position) {
                positions.push(position);
            }
        }
    }
    positions.sort_by(|a, b| {
        a.distance(center)
            .total_cmp(&b.distance(center))
            .then_with(|| a.distance(builder).total_cmp(&b.distance(builder)))
            .then_with(|| a.x.total_cmp(&b.x))
            .then_with(|| a.z.total_cmp(&b.z))
    });
    for (index, position) in positions.into_iter().enumerate() {
        let geometry_checks = u8::try_from(index + 1).expect("bounded 3-by-3 candidate grid");
        if position.x <= 0.
            || position.z <= 0.
            || position.x >= map.width
            || position.z >= map.depth
            || home.distance(position) > radius
        {
            continue;
        }
        let Ok(binding) = bind_planned(map, target, position, BuildFacing::East) else {
            continue;
        };
        if usize::from(binding.node) == node {
            return Ok(NodeCandidate {
                binding,
                offset: true,
                geometry_checks,
            });
        }
    }
    Err(SitingFailure::BoundedUnknown)
}
#[cfg(test)]
#[path = "extractor_siting_tests.rs"]
mod tests;
