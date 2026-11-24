//! Rolling construction offers. Forecasts rank choices, never deposit resources.
use super::{
    ConstructionSafetyConfig, ConstructionSiteAssessment, ConstructionSiteStatus,
    LostConstructionSite, OpeningStepKind, ProposedFootprint, assess_construction_site,
};
use ach_core::{opening::BuildFacing, *};
use minibar::{CompiledMap, WorldCatalog};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EconomicScanUnknown {
    Catalog,
    Observation,
    AmbiguousRoute,
    SourcePrice,
    UntypedEgress,
    BoundedCandidates,
    UnsupportedGeometry,
}

/// Current Host-produced resource claims. These are facts, never money authority.
#[derive(Clone, Debug, Default)]
pub(super) struct ExtractorNodeFacts {
    pub claimed: BTreeSet<u16>,
    pub owned: BTreeSet<u16>,
    pub unknown: BTreeSet<usize>,
    pub incomplete: bool,
    pub reasons: BTreeSet<EconomicScanUnknown>,
}

/// Private same-pass coverage fact; diagnostic offer metadata cannot create it.
#[derive(Clone, Debug)]
pub(super) struct PreparedExtractorSite {
    pub tick: Tick,
    pub builder: UnitId,
    pub binding: super::ExtractorNodeBinding,
    pub facing: BuildFacing,
    pub observer: UnitId,
    pub builder_position: Point2,
    pub observer_position: Point2,
    pub observer_range: f32,
}

/// Original-pass counts, never policy choices. Missing stages mean not evaluated.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EconomicOfferCensusRow {
    pub tick: Tick,
    pub host_status: String,
    pub stages: std::collections::BTreeMap<String, u32>,
    #[serde(skip)]
    quote_unknown: BTreeSet<EconomicScanUnknown>,
    #[serde(skip)]
    quote_unknown_definitions: std::collections::BTreeMap<String, BTreeSet<EconomicScanUnknown>>,
    #[serde(skip)]
    quote_positions_omitted: u64,
}
impl EconomicOfferCensusRow {
    pub fn new(tick: Tick) -> Self {
        Self {
            tick,
            host_status: "not_evaluated".into(),
            stages: Default::default(),
            quote_unknown: Default::default(),
            quote_unknown_definitions: Default::default(),
            quote_positions_omitted: 0,
        }
    }
    pub(crate) fn mark_quote_unknown(&mut self, reason: EconomicScanUnknown) {
        self.quote_unknown.insert(reason);
    }
    pub(crate) fn mark_quote_unknown_for_definition(
        &mut self,
        definition: &str,
        reason: EconomicScanUnknown,
    ) {
        self.quote_unknown_definitions
            .entry(definition.into())
            .or_default()
            .insert(reason);
    }
    pub(crate) fn omit_quote_positions_for_definition(&mut self, definition: &str, count: u64) {
        if count > 0 {
            self.mark_quote_unknown_for_definition(
                definition,
                EconomicScanUnknown::BoundedCandidates,
            );
            self.quote_positions_omitted = self.quote_positions_omitted.saturating_add(count);
        }
    }
    pub(crate) fn quote_positions_omitted(&self) -> u64 {
        self.quote_positions_omitted
    }
    #[cfg(test)]
    pub(crate) fn quote_scan_complete(&self) -> bool {
        self.quote_unknown.is_empty() && self.quote_unknown_definitions.is_empty()
    }
    pub(crate) fn quote_scan_complete_for(
        &self,
        category: ach_core::strategic_opening::MacroCategory,
        categories: &std::collections::BTreeMap<String, ach_core::strategic_opening::MacroCategory>,
    ) -> bool {
        self.quote_unknown.is_empty()
            && !self.quote_unknown_definitions.keys().any(|definition| {
                categories
                    .get(definition)
                    .is_none_or(|actual| *actual == category)
            })
    }
    /// Passive copy of facts from the original scan; never permission.
    pub(crate) fn quote_scan_unknowns_for(
        &self,
        category: ach_core::strategic_opening::MacroCategory,
        categories: &std::collections::BTreeMap<String, ach_core::strategic_opening::MacroCategory>,
    ) -> Vec<EconomicScanUnknown> {
        let mut facts = self.quote_unknown.clone();
        for (definition, reasons) in &self.quote_unknown_definitions {
            if categories
                .get(definition)
                .is_none_or(|actual| *actual == category)
            {
                facts.extend(reasons.iter().copied());
            }
        }
        facts.into_iter().collect()
    }
    pub fn count(&mut self, definition: &str, stage: &str) {
        self.add(definition, stage, 1);
    }
    pub fn add(&mut self, definition: &str, stage: &str, count: u32) {
        *self
            .stages
            .entry(format!("{definition}/{stage}"))
            .or_default() += count;
    }
}
fn census_gate(
    census: &mut Option<&mut EconomicOfferCensusRow>,
    definition: &str,
    stage: &str,
    allowed: bool,
) -> bool {
    if let Some(row) = census {
        row.count(
            definition,
            &format!("{stage}_{}", if allowed { "allowed" } else { "rejected" }),
        );
    }
    allowed
}
fn census_count(census: &mut Option<&mut EconomicOfferCensusRow>, definition: &str, stage: &str) {
    if let Some(row) = census {
        row.count(definition, stage);
    }
}

/// Move an idle constructor out of the source factory's release lane even
/// when no economic or utility job can currently start. No facing is inferred:
/// the radial exclusion covers every possible exit orientation.
pub fn factory_exit_clearance_goal(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    builder: UnitId,
) -> Result<Option<Point2>, CoreError> {
    let Some(own) = s
        .own(builder)
        .filter(|u| u.active && u.role == UnitRole::Builder)
    else {
        return Ok(None);
    };
    let radius = s
        .profiles
        .get(&own.definition)
        .map_or(16., |p| p.combat.radius);
    let unknown = catalog
        .definitions()
        .iter()
        .flat_map(|d| d.weapons.iter())
        .filter(|w| w.damage > 0.)
        .map(|w| w.range)
        .fold(0., f32::max);
    let super::ThreatScan::Discs(threats) = super::scan_threats(s, radius, Some(unknown))? else {
        return Ok(None);
    };
    for factory in s
        .units
        .iter()
        .filter(|u| u.active && u.role == UnitRole::Factory)
    {
        let Some((_, def)) = catalog.get_by_name(&factory.definition) else {
            continue;
        };
        let product_radius = def
            .strategic
            .build_options
            .iter()
            .filter_map(|name| catalog.get_by_name(name))
            .map(|(_, d)| d.movement.radius)
            .fold(0., f32::max);
        let clearance = def.strategic.footprint[0].max(def.strategic.footprint[1]) as f32 * 8.
            + 2. * product_radius
            + 32.;
        let distance = own.position.distance(factory.position);
        if distance > clearance {
            continue;
        }
        let dx = (own.position.x - factory.position.x) / distance.max(1.);
        let dz = (own.position.z - factory.position.z) / distance.max(1.);
        for (x, z) in [(dx, dz), (-dz, dx), (dz, -dx), (-dx, -dz)] {
            let goal = Point2::new(
                factory.position.x + x * (clearance + 64.),
                factory.position.z + z * (clearance + 64.),
            );
            if let Some(route) =
                super::security::body_route(s, map, catalog, builder, goal, |a, b| {
                    super::segment_clear(&threats, a, b)
                })?
                && let Some(next) = route.into_iter().find(|p| p.distance(own.position) > 0.5) {
                    return Ok(Some(next));
                }
        }
    }
    Ok(None)
}

/// Keep bootstrap factories off public metal. Source footprints/terrain bound
/// the nearby search; no native placement preview or hidden occupancy is used.
pub fn relocate_bootstrap_factory(
    plans: &mut [super::OpeningBuildStep],
    map: &CompiledMap,
    catalog: &WorldCatalog,
    start: Point2,
) -> Result<bool, CoreError> {
    relocate_bootstrap_factory_impl(plans, map, catalog, start, |_| Ok(true))
}

/// Validate the factory before compact power planning, without retaining power
/// and LLT coordinates that that planner is about to replace.
pub fn relocate_bootstrap_factory_with_egress(
    plans: &mut [super::OpeningBuildStep],
    snapshot: &ActorSnapshot,
    siting: &super::DefenseSiting,
    start: Point2,
) -> Result<bool, CoreError> {
    let first_mex = plans.iter().position(|p| p.definition == "armmex");
    let factory = plans.iter().position(|p| {
        siting
            .catalog
            .get_by_name(&p.definition)
            .is_some_and(|(_, d)| d.strategic.is_factory)
    });
    let stable = plans
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            Some(*i) != factory
                && p.kind == OpeningStepKind::Build
                && !matches!(p.definition.as_str(), "armsolar" | "armwin" | "armllt")
                && (p.definition != "armmex" || Some(*i) == first_mex)
        })
        .map(|(_, p)| ProposedFootprint {
            definition: p.definition.clone(),
            position: p.position,
            facing: p.facing,
        })
        .collect::<Vec<_>>();
    relocate_bootstrap_factory_impl(plans, &siting.map, &siting.catalog, start, |candidate| {
        siting
            .factory_egress_check(snapshot, candidate, &stable)
            .map(|r| r.allowed)
            .map_err(|_| CoreError::InvalidInput)
    })
}

fn relocate_bootstrap_factory_impl(
    plans: &mut [super::OpeningBuildStep],
    map: &CompiledMap,
    catalog: &WorldCatalog,
    start: Point2,
    mut egress: impl FnMut(&ProposedFootprint) -> Result<bool, CoreError>,
) -> Result<bool, CoreError> {
    let Some(index) = plans.iter().position(|p| {
        catalog
            .get_by_name(&p.definition)
            .is_some_and(|(_, d)| d.strategic.is_factory)
    }) else {
        return Ok(false);
    };
    let original = plans[index].position;
    let facing = match plans[index].facing {
        BuildFacing::East => minibar::BuildFacing::East,
        BuildFacing::South => minibar::BuildFacing::South,
        BuildFacing::West => minibar::BuildFacing::West,
        BuildFacing::North => minibar::BuildFacing::North,
    };
    let (_, def) = catalog
        .get_by_name(&plans[index].definition)
        .ok_or(CoreError::UnknownIdentity)?;
    let [width, depth] = facing.rotated_footprint(def.strategic.footprint);
    let free_metal = |p: Point2| {
        map.metal_nodes.iter().all(|n| {
            (p.x - n.x).abs() >= width as f32 * 8. + 48.
                || (p.z - n.z).abs() >= depth as f32 * 8. + 48.
        })
    };
    let proposal = |position| ProposedFootprint {
        definition: plans[index].definition.clone(),
        position,
        facing: plans[index].facing,
    };
    if free_metal(original) && egress(&proposal(original))? {
        return Ok(false);
    }
    let grid = minibar::occupancy::OccupancyGrid::new(map.width, map.depth, 16.)
        .map_err(|_| CoreError::InvalidInput)?;
    let mut candidates = vec![];
    for x in -4..=4 {
        for z in -4..=4 {
            let raw = minibar::Vec2::new(original.x + x as f32 * 64., original.z + z as f32 * 64.);
            let native = minibar::placement::snap_position(raw, def.strategic.footprint, facing);
            let p = Point2::new(native.x, native.z);
            if !free_metal(p) || p.distance(start) < def.movement.radius + 32. {
                continue;
            }
            if plans
                .iter()
                .enumerate()
                .filter(|(i, p)| {
                    *i != index
                        && p.kind == OpeningStepKind::Build
                        && !matches!(p.definition.as_str(), "armsolar" | "armwin")
                })
                .any(|(_, other)| {
                    catalog
                        .get_by_name(&other.definition)
                        .is_some_and(|(_, d)| {
                            let half =
                                d.strategic.footprint[0].max(d.strategic.footprint[1]) as f32 * 8.;
                            (p.x - other.position.x).abs() < width as f32 * 8. + half + 16.
                                && (p.z - other.position.z).abs() < depth as f32 * 8. + half + 16.
                        })
                })
            {
                continue;
            }
            let request = minibar::placement::PlacementRequest::from_unit_def(
                minibar::occupancy::OccupantId(u64::MAX),
                def,
                native,
                facing,
            );
            if minibar::placement::validate_placement(
                map,
                &grid,
                &request,
                minibar::occupancy::CellLayers::building(def.movement.collision_height()),
            )
            .is_ok()
                && egress(&proposal(p))?
            {
                candidates.push(p);
            }
        }
    }
    candidates.sort_by(|a, b| {
        a.distance(start)
            .total_cmp(&b.distance(start))
            .then_with(|| a.distance(original).total_cmp(&b.distance(original)))
            .then_with(|| a.x.total_cmp(&b.x))
    });
    let p = candidates.first().ok_or(CoreError::NoRoute)?;
    plans[index].position = *p;
    Ok(true)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AdaptiveEconomyConfig {
    pub interval_ticks: u64,
    pub max_expansions: usize,
    pub max_defenses: usize,
    pub max_power_topups: usize,
    pub max_one_way_seconds: f64,
    pub min_productive_seconds: f64,
    pub target_metal_income: f64,
    pub energy_buffer_seconds: f64,
    pub temporary_priority: bool,
    /// Plan new discretionary deadlines from the current cached resource forecast.
    #[serde(skip_serializing_if = "streaming_deadlines_disabled")]
    pub streaming_construction_deadlines: bool,
    /// Conditional current-rate per-recipe power forecast; no spending authority.
    #[serde(skip_serializing_if = "streaming_deadlines_disabled")]
    pub resource_coupled_power: bool,
    /// Experimental continuation of already owned construction under bounded pressure.
    pub risk_priced_continuation: bool,
    /// Require fresh actor-observed vacant sites before rolling mex offers.
    pub observed_expansion_sites: bool,
    /// Source-bound discrete offsets; never enabled by public map knowledge alone.
    #[serde(skip_serializing_if = "streaming_deadlines_disabled")]
    pub node_bound_extractor_sites: bool,
    pub safety: ConstructionSafetyConfig,
}
fn streaming_deadlines_disabled(value: &bool) -> bool {
    !*value
}
impl Default for AdaptiveEconomyConfig {
    fn default() -> Self {
        Self {
            interval_ticks: 90,
            max_expansions: 6,
            max_defenses: 3,
            max_power_topups: 4,
            max_one_way_seconds: 45.,
            min_productive_seconds: 35.,
            target_metal_income: 12.,
            energy_buffer_seconds: 15.,
            temporary_priority: true,
            streaming_construction_deadlines: false,
            resource_coupled_power: false,
            risk_priced_continuation: false,
            observed_expansion_sites: false,
            node_bound_extractor_sites: false,
            safety: ConstructionSafetyConfig::default(),
        }
    }
}
impl AdaptiveEconomyConfig {
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.node_bound_extractor_sites && !self.observed_expansion_sites {
            return Err(CoreError::InvalidInput);
        }
        if self.interval_ticks == 0
            || self.interval_ticks > 300
            || self.max_expansions > 12
            || self.max_defenses > 8
            || self.max_power_topups > 8
            || !self.max_one_way_seconds.is_finite()
            || self.max_one_way_seconds <= 0.
            || !self.min_productive_seconds.is_finite()
            || self.min_productive_seconds < 0.
            || !self.target_metal_income.is_finite()
            || self.target_metal_income <= 0.
            || !self.energy_buffer_seconds.is_finite()
            || self.energy_buffer_seconds < 0.
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub struct EconomicForecast {
    pub stocks: ResourceAmount,
    pub capacity: ResourceAmount,
    pub income: ResourceAmount,
    pub upkeep: ResourceAmount,
    pub committed: ResourceAmount,
    pub remaining_authorization: ResourceAmount,
    pub expected_wind: f32,
    pub wind_allowed: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EconomicConstructionOffer {
    pub builder: UnitId,
    pub definition: String,
    pub kind: OpeningStepKind,
    pub position: Point2,
    pub facing: BuildFacing,
    pub source_cost: ResourceAmount,
    pub urgency: u8,
    pub expected_return: f64,
    pub travel_seconds: f64,
    pub reason: String,
    pub site: ConstructionSiteAssessment,
    /// Source identity only. Current private Host facts still govern admission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_binding: Option<super::ExtractorNodeBinding>,
}
/// Strip only scripted expansion mexes from the optional rolling mode. Preserve
/// bootstrap and all production dependencies via explicit aliases.
pub fn rolling_bootstrap(plans: &[super::OpeningBuildStep]) -> Vec<super::OpeningBuildStep> {
    rolling_bootstrap_with_preservation(plans, false)
}
pub(super) fn rolling_bootstrap_with_preservation(
    plans: &[super::OpeningBuildStep],
    preserve_authored_extractors: bool,
) -> Vec<super::OpeningBuildStep> {
    let mut aliases: Vec<Vec<usize>> = vec![];
    let mut result = vec![];
    let first_mex = plans.iter().position(|p| p.definition == "armmex");
    for (index, p) in plans.iter().enumerate() {
        let mut after = p
            .after
            .clone()
            .unwrap_or_else(|| if index == 0 { vec![] } else { vec![index - 1] })
            .into_iter()
            .flat_map(|i| aliases[i].clone())
            .collect::<Vec<_>>();
        after.sort_unstable();
        after.dedup();
        if !preserve_authored_extractors && Some(index) != first_mex && p.definition == "armmex" {
            aliases.push(after);
            continue;
        }
        let mut step = p.clone();
        step.after = Some(after);
        aliases.push(vec![result.len()]);
        result.push(step);
    }
    result
}
#[allow(clippy::too_many_arguments)]
pub fn rank_economic_construction(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig,
    economy: &EconomicForecast,
    home: Point2,
    horizon: u64,
    busy: &BTreeSet<UnitId>,
    claimed: &[Point2],
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    rank_economic_construction_with_node_filter(
        s, map, catalog, cfg, economy, home, horizon, busy, claimed, losses, reserved, None,
    )
}

/// Rank construction with an optional actor-legal set of eligible public metal
/// node indexes (`map.metal_nodes`). Eligibility applies before nearest-site
/// truncation, in addition to every existing claim, contact and safety check.
/// `None` preserves legacy behavior; an empty set withholds all extractor sites.
#[allow(clippy::too_many_arguments)]
pub fn rank_economic_construction_with_node_filter(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig,
    economy: &EconomicForecast,
    home: Point2,
    horizon: u64,
    busy: &BTreeSet<UnitId>,
    claimed: &[Point2],
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    rank_economic_construction_with_census(
        s,
        map,
        catalog,
        cfg,
        economy,
        home,
        horizon,
        busy,
        claimed,
        losses,
        reserved,
        eligible_nodes,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn rank_economic_construction_with_census(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig,
    economy: &EconomicForecast,
    home: Point2,
    horizon: u64,
    busy: &BTreeSet<UnitId>,
    claimed: &[Point2],
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>,
    census: Option<&mut EconomicOfferCensusRow>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    rank_economic_construction_inner(
        s,
        map,
        catalog,
        cfg,
        economy,
        home,
        horizon,
        busy,
        claimed,
        losses,
        reserved,
        eligible_nodes,
        census,
        false,
        None,
        None,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn prepare_economic_construction_with_census(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig,
    economy: &EconomicForecast,
    home: Point2,
    horizon: u64,
    busy: &BTreeSet<UnitId>,
    claimed: &[Point2],
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>,
    census: Option<&mut EconomicOfferCensusRow>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    rank_economic_construction_inner(
        s,
        map,
        catalog,
        cfg,
        economy,
        home,
        horizon,
        busy,
        claimed,
        losses,
        reserved,
        eligible_nodes,
        census,
        true,
        None,
        None,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn economic_construction_for_host(
    s: &ActorSnapshot, map: &CompiledMap, catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig, economy: &EconomicForecast, home: Point2,
    horizon: u64, busy: &BTreeSet<UnitId>, claimed: &[Point2],
    losses: &[LostConstructionSite], reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>, census: Option<&mut EconomicOfferCensusRow>,
    qualified_only: bool, node_facts: &ExtractorNodeFacts,
    prepared_sites: &mut Vec<PreparedExtractorSite>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    economic_construction_for_host_with_power_override(s,map,catalog,cfg,economy,home,horizon,
        busy,claimed,losses,reserved,eligible_nodes,census,qualified_only,Some(node_facts),None,prepared_sites)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn economic_construction_for_host_with_power_override(
    s: &ActorSnapshot, map: &CompiledMap, catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig, economy: &EconomicForecast, home: Point2,
    horizon: u64, busy: &BTreeSet<UnitId>, claimed: &[Point2],
    losses: &[LostConstructionSite], reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>, census: Option<&mut EconomicOfferCensusRow>,
    qualified_only: bool, node_facts: Option<&ExtractorNodeFacts>,
    power_needed_override: Option<bool>,
    prepared_sites: &mut Vec<PreparedExtractorSite>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    rank_economic_construction_inner(s,map,catalog,cfg,economy,home,horizon,busy,claimed,
        losses,reserved,eligible_nodes,census,qualified_only,node_facts,Some(prepared_sites),power_needed_override,None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn economic_construction_for_host_with_site_witness(
    s: &ActorSnapshot, map: &CompiledMap, catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig, economy: &EconomicForecast, home: Point2,
    horizon: u64, busy: &BTreeSet<UnitId>, claimed: &[Point2],
    losses: &[LostConstructionSite], reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>, census: Option<&mut EconomicOfferCensusRow>,
    qualified_only: bool, node_facts: Option<&ExtractorNodeFacts>,
    power_needed_override: Option<bool>, prepared_sites: &mut Vec<PreparedExtractorSite>,
    witness: Option<&mut super::runner::investment_site_witness::PassSiteWitness>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    rank_economic_construction_inner(s,map,catalog,cfg,economy,home,horizon,busy,claimed,
        losses,reserved,eligible_nodes,census,qualified_only,node_facts,Some(prepared_sites),power_needed_override,witness)
}

#[allow(clippy::too_many_arguments)]
fn rank_economic_construction_inner(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    cfg: &AdaptiveEconomyConfig,
    economy: &EconomicForecast,
    home: Point2,
    horizon: u64,
    busy: &BTreeSet<UnitId>,
    claimed: &[Point2],
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
    eligible_nodes: Option<&BTreeSet<usize>>,
    mut census: Option<&mut EconomicOfferCensusRow>,
    qualified_only: bool,
    node_facts: Option<&ExtractorNodeFacts>,
    mut prepared_sites: Option<&mut Vec<PreparedExtractorSite>>,
    power_needed_override: Option<bool>,
    mut witness: Option<&mut super::runner::investment_site_witness::PassSiteWitness>,
) -> Result<Vec<EconomicConstructionOffer>, CoreError> {
    cfg.validate()?;
    s.validate()?;
    if ![
        economy.stocks,
        economy.capacity,
        economy.income,
        economy.upkeep,
        economy.committed,
        economy.remaining_authorization,
    ]
    .iter()
    .all(|r| r.valid())
        || !economy.expected_wind.is_finite()
        || economy.expected_wind < 0.
    {
        return Err(CoreError::InvalidInput);
    }
    // Geometry knowledge is independent of whether this pass has a builder or
    // currently needs metal. Unsupported geometry cannot donate as known-empty.
    if cfg.node_bound_extractor_sites && map.metal_field.is_some()
        && let Some(row) = census.as_deref_mut() {
            row.mark_quote_unknown_for_definition("armmex", EconomicScanUnknown::UnsupportedGeometry);
        }
    let remaining = horizon.saturating_sub(s.tick.0) as f64 / 30.;
    let mut offers = vec![];
    let energy_net = economy.income.energy - economy.upkeep.energy - economy.committed.energy;
    let power_needed = power_needed_override.unwrap_or(
        energy_net < 0. && economy.stocks.energy < (-energy_net) * cfg.energy_buffer_seconds);
    if let Some(row) = census.as_deref_mut() {
        row.add("all", "available_builder", 0);
        row.count("power", if power_needed { "needed" } else { "not_needed" });
    }
    let total_mex = s.units.iter().filter(|u| u.definition == "armmex").count();
    let total_towers = s.units.iter().filter(|u| u.definition == "armllt").count();
    for builder in s.units.iter().filter(|u| {
        u.active && u.health > 0. && u.role == UnitRole::Builder && !busy.contains(&u.id)
    }) {
        census_count(&mut census, "all", "available_builder");
        let Some((_, producer)) = catalog.get_by_name(&builder.definition) else {
            if let Some(row) = census.as_deref_mut() {
                row.mark_quote_unknown(EconomicScanUnknown::Catalog);
            }
            census_count(&mut census, "all", "unknown_builder_catalog");
            continue;
        };
        for definition in ["armmex", "armwin", "armsolar", "armllt"] {
            census_count(&mut census, definition, "builder_considered");
            if definition == "armmex"
                && builder.definition == "armcom"
                && s.units.iter().any(|u| {
                    u.active
                        && u.health > 0.
                        && u.role == UnitRole::Builder
                        && u.id != builder.id
                        && !busy.contains(&u.id)
                        && s.profiles
                            .get(&u.definition)
                            .is_some_and(|p| p.build_options.iter().any(|n| n == "armmex"))
                })
            {
                census_count(&mut census, definition, "delegated_to_constructor");
                continue;
            }
            if !producer
                .strategic
                .build_options
                .iter()
                .any(|name| name == definition)
            {
                census_count(&mut census, definition, "not_build_option");
                continue;
            }
            let Some((_, target)) = catalog.get_by_name(definition) else {
                if let Some(row) = census.as_deref_mut() {
                    row.mark_quote_unknown_for_definition(definition, EconomicScanUnknown::Catalog);
                }
                census_count(&mut census, definition, "unknown_target_catalog");
                continue;
            };
            let cost = ResourceAmount::new(target.metal_cost as f64, target.energy_cost as f64);
            if !qualified_only && !economy.remaining_authorization.covers(cost) {
                census_count(&mut census, definition, "lifetime_authorization");
                continue;
            }
            let work = target.strategic.build_time as f64
                / producer.strategic.build_speed.max(0.01) as f64;
            let mut positions = vec![];
            match definition {
                "armmex"
                    if census_gate(
                        &mut census,
                        definition,
                        "structure_cap",
                        total_mex < cfg.max_expansions + 1,
                    ) && census_gate(
                        &mut census,
                        definition,
                        "metal_need",
                        economy.income.metal < cfg.target_metal_income
                            || (economy.stocks.metal < economy.capacity.metal * 0.5
                                && economy.committed.metal + economy.upkeep.metal
                                    > economy.income.metal),
                    ) =>
                {
                    if cfg.node_bound_extractor_sites {
                        if map.metal_field.is_some() {
                            if let Some(row)=census.as_deref_mut() {
                                row.mark_quote_unknown_for_definition(definition,EconomicScanUnknown::UnsupportedGeometry);
                                row.count(definition,"node_geometry_unsupported");
                            }
                            continue;
                        }
                        let Some(facts)=node_facts.filter(|_|eligible_nodes.is_some()) else {
                            if let Some(row)=census.as_deref_mut() {
                                row.mark_quote_unknown_for_definition(definition,EconomicScanUnknown::Observation);
                                row.count(definition,"node_context_unavailable");
                            }
                            continue;
                        };
                        if facts.incomplete
                            && let Some(row)=census.as_deref_mut() {
                                if facts.reasons.is_empty() {row.mark_quote_unknown_for_definition(definition,EconomicScanUnknown::Observation);}
                                for reason in &facts.reasons {row.mark_quote_unknown_for_definition(definition,*reason);}
                            }
                    }
                    for (index, n) in map.metal_nodes.iter().enumerate() {
                        if eligible_nodes.is_some_and(|nodes| !nodes.contains(&index)) {
                            census_count(&mut census, definition, "vacancy_not_eligible");
                            continue;
                        }
                        if cfg.node_bound_extractor_sites {
                            let facts=node_facts.expect("context required above");
                            if facts.unknown.contains(&index) {
                                if let Some(row)=census.as_deref_mut() {
                                    row.mark_quote_unknown_for_definition(definition,EconomicScanUnknown::Observation);
                                    row.count(definition,"node_binding_unknown");
                                }
                                continue;
                            }
                            if facts.claimed.contains(&(index as u16)) || facts.owned.contains(&(index as u16)) {
                                census_count(&mut census,definition,"bound_node_claimed");
                                continue;
                            }
                        }
                        let p = Point2::new(n.x, n.z);
                        if n.yield_value <= 0. {
                            census_count(&mut census, definition, "nonpositive_yield");
                            continue;
                        }
                        if !cfg.node_bound_extractor_sites && claimed.iter().any(|p2| p2.distance(p) < 160.) {
                            census_count(&mut census, definition, "claimed_node");
                            continue;
                        }
                        if !cfg.node_bound_extractor_sites && s.units
                            .iter()
                            .any(|u| u.definition == "armmex" && u.position.distance(p) < 160.)
                        {
                            census_count(&mut census, definition, "occupied_node");
                            continue;
                        }
                        if s.contacts
                            .iter()
                            .any(|u| u.position.distance(p) < 120. + u.position_error)
                        {
                            census_count(&mut census, definition, "contact_at_node");
                            continue;
                        }
                        positions.push((
                            p,
                            n.yield_value as f64 * target.strategic.extracts_metal as f64,
                            Some(index),
                            None,
                        ));
                    }
                }
                "armwin" | "armsolar" if power_needed => {
                    if definition == "armwin"
                        && (!economy.wind_allowed || economy.expected_wind < 8.)
                    {
                        census_count(&mut census, definition, "wind_unsuitable");
                        continue;
                    }
                    if definition == "armsolar"
                        && economy.wind_allowed
                        && economy.expected_wind >= 8.
                        && economy.stocks.energy > 175.
                    {
                        census_count(&mut census, definition, "wind_preferred");
                        continue;
                    }
                    let output = if definition == "armwin" {
                        economy.expected_wind as f64
                    } else {
                        target.strategic.energy_make as f64
                            + (-target.strategic.energy_upkeep as f64).max(0.)
                    };
                    for x in [-192., -96., 0., 96., 192.] {
                        for z in [-192., -96., 96., 192.] {
                            positions.push((Point2::new(home.x + x, home.z + z), output, None, None));
                        }
                    }
                }
                "armllt"
                    if census_gate(
                        &mut census,
                        definition,
                        "structure_cap",
                        total_towers < cfg.max_defenses,
                    ) =>
                {
                    for asset in s.units.iter().filter(|u| {
                        u.active && (u.definition == "armmex" || u.role == UnitRole::Factory)
                    }) {
                        if s.units.iter().any(|u| {
                            u.active
                                && u.definition == "armllt"
                                && u.position.distance(asset.position) < 300.
                        }) {
                            census_count(&mut census, definition, "asset_already_defended");
                            continue;
                        }
                        let pressure_contact=s.current_contacts().find(|contact| {
                            contact.position.distance(asset.position)
                                < 1000. + contact.position_error
                        });
                        let Some(pressure_contact)=pressure_contact else {
                            census_count(&mut census, definition, "no_current_pressure_near_asset");
                            continue;
                        };
                        if let Some(witness)=witness.as_deref_mut() {witness.trigger(s,builder.id,asset,pressure_contact);}
                        for x in [-160., 0., 160.] {
                            for z in [-160., 0., 160.] {
                                if x != 0. || z != 0. {
                                    positions.push((
                                        Point2::new(asset.position.x + x, asset.position.z + z),
                                        1.,
                                        None,
                                        Some(asset.id),
                                    ));
                                }
                            }
                        }
                    }
                }
                _ => {
                    census_count(&mut census, definition, "class_need_or_structure_cap");
                }
            }
            if let Some(row) = census.as_deref_mut() {
                row.add(definition, "positions_generated", positions.len() as u32);
            }
            positions.sort_by(|(a, _, _, _), (b, _, _, _)| {
                builder
                    .position
                    .distance(*a)
                    .total_cmp(&builder.position.distance(*b))
            });
            if qualified_only && positions.len() > 8
                && let Some(row) = census.as_deref_mut() {
                    row.omit_quote_positions_for_definition(
                        definition,
                        (positions.len() - 8) as u64,
                    );
                }
            for (mut position, mut output, node, pressure_asset) in positions.into_iter().take(8) {
                let mut node_binding=None;
                let mut site_observer=None;
                if cfg.node_bound_extractor_sites && definition=="armmex" {
                    let constraint=(builder.definition=="armcom").then_some((home,cfg.safety.home_radius));
                    match super::extractor_siting::candidate_for_node(map,target,node.expect("MEX nomination"),builder.position,constraint) {
                        Ok(candidate)=>{
                            position=candidate.binding.position;
                            output=candidate.binding.output;
                            if let Some(row)=census.as_deref_mut() {row.add(definition,"node_geometry_checks",u32::from(candidate.geometry_checks));}
                            if candidate.offset {
                                site_observer=super::footprint_ground_los_witness(s,map,catalog,position,64.)?;
                                if site_observer.is_none() {
                                    if let Some(row)=census.as_deref_mut() {
                                        row.mark_quote_unknown_for_definition(definition,EconomicScanUnknown::Observation);
                                        row.count(definition,"offset_site_unobserved");
                                    }
                                    continue;
                                }
                                node_binding=Some(candidate.binding);
                            }
                        }
                        Err(super::extractor_siting::SitingFailure::Disjoint)=>{
                            census_count(&mut census,definition,"node_home_disjoint");continue;
                        }
                        Err(failure)=>{
                            if let Some(row)=census.as_deref_mut() {
                                row.mark_quote_unknown_for_definition(definition,
                                    if failure==super::extractor_siting::SitingFailure::UnsupportedContinuous {EconomicScanUnknown::UnsupportedGeometry}
                                    else {EconomicScanUnknown::BoundedCandidates});
                                row.count(definition,"node_geometry_unresolved");
                            }
                            continue;
                        }
                    }
                }
                if position.x <= 0.
                    || position.z <= 0.
                    || position.x >= map.width
                    || position.z >= map.depth
                {
                    census_count(&mut census, definition, "outside_map");
                    continue;
                }
                let snapped = minibar::placement::snap_position(
                    minibar::Vec2::new(position.x, position.z),
                    target.strategic.footprint,
                    minibar::BuildFacing::East,
                );
                let position = Point2::new(snapped.x, snapped.z);
                let site = assess_construction_site(
                    s,
                    map,
                    catalog,
                    builder.id,
                    definition,
                    position,
                    BuildFacing::East,
                    home,
                    &cfg.safety,
                    losses,
                    reserved,
                )?;
                if let Some(row) = census.as_deref_mut() {
                    if site.status == ConstructionSiteStatus::NoRoute {
                        row.mark_quote_unknown_for_definition(
                            definition,
                            EconomicScanUnknown::AmbiguousRoute,
                        );
                    }
                    row.count(definition, &format!("site_{:?}", site.status));
                }
                if !matches!(
                    site.status,
                    ConstructionSiteStatus::HomeClear
                        | ConstructionSiteStatus::EscortedClear
                        | ConstructionSiteStatus::NeedsEscort
                        | ConstructionSiteStatus::NeedsReposition
                ) {
                    census_count(&mut census, definition, "site_rejected");
                    continue;
                }
                if site.status == ConstructionSiteStatus::NeedsEscort
                    && !s.units.iter().any(|u| {
                        u.active
                            && u.role == UnitRole::Combat
                            && u.definition != "armflea"
                            && u.range > 0.
                    })
                {
                    census_count(&mut census, definition, "escort_unavailable");
                    continue;
                }
                let guard_time = if site.status == ConstructionSiteStatus::NeedsEscort {
                    s.units
                        .iter()
                        .filter(|u| {
                            u.active
                                && u.role == UnitRole::Combat
                                && u.definition != "armflea"
                                && u.range > 0.
                                && u.speed > 0.
                        })
                        .map(|u| u.position.distance(position) as f64 / u.speed as f64 + 5.)
                        .fold(f64::INFINITY, f64::min)
                } else {
                    0.
                };
                if site.travel_seconds > cfg.max_one_way_seconds {
                    census_count(&mut census, definition, "travel_limit");
                    continue;
                }
                if guard_time + site.travel_seconds + work + cfg.min_productive_seconds > remaining
                {
                    census_count(&mut census, definition, "productive_horizon");
                    continue;
                }
                // A critical income project can stream at a lower native share.
                // This checks a real supply source, not the entire price in bank.
                if !qualified_only
                    && ((cost.metal > 0.
                        && economy.stocks.metal == 0.
                        && economy.income.metal <= economy.upkeep.metal)
                        || (cost.energy > 0.
                            && economy.stocks.energy == 0.
                            && economy.income.energy <= economy.upkeep.energy))
                {
                    census_count(&mut census, definition, "no_resource_supply");
                    continue;
                }
                let urgency = match definition {
                    "armllt" => 4,
                    "armmex" => 3,
                    _ => 5,
                };
                let expected_return = output
                    * (remaining - guard_time - site.travel_seconds - work).max(0.)
                    / cost.metal.max(1.);
                census_count(&mut census, definition, "ranked_offer");
                if let (Some(binding),Some(observer),Some(sites))=(&node_binding,site_observer,prepared_sites.as_deref_mut()) {
                    sites.push(PreparedExtractorSite {tick:s.tick,builder:builder.id,binding:binding.clone(),facing:BuildFacing::East,observer,
                        builder_position:builder.position,
                        observer_position:s.own(observer).expect("owned footprint witness").position,
                        observer_range:*s.own_sight_ranges.get(&observer).expect("actual sight witness")});
                }
                if let Some(witness)=witness.as_deref_mut() {
                    witness.candidate(super::runner::investment_site_witness::RankedSiteWitness {
                        builder:builder.id,builder_position:builder.position,definition:definition.into(),position,facing:BuildFacing::East,
                        node,pressure_asset,expected_return,
                        offset_ground_los:site_observer.map(|observer|
                            super::runner::investment_site_witness::GroundLosWitness::copy(s,position,64.,Some(observer))),
                    });
                }
                offers.push(EconomicConstructionOffer {
                    builder: builder.id,
                    definition: definition.into(),
                    kind: OpeningStepKind::Build,
                    position,
                    facing: BuildFacing::East,
                    source_cost: cost,
                    urgency,
                    expected_return,
                    travel_seconds: site.travel_seconds,
                    reason: if definition == "armmex" {
                        format!(
                            "metal income {:.2}/s; public site adds nominal {:.2}/s before horizon",
                            economy.income.metal, output
                        )
                    } else if definition == "armllt" {
                        "protect an economic asset with current disclosed opposing pressure".into()
                    } else {
                        "energy supply deficit threatens streamed construction".into()
                    },
                    site,
                    node_binding,
                });
            }
        }
    }
    offers.sort_by(|a, b| {
        b.urgency
            .cmp(&a.urgency)
            .then_with(|| b.expected_return.total_cmp(&a.expected_return))
            .then_with(|| a.travel_seconds.total_cmp(&b.travel_seconds))
            .then_with(|| a.builder.cmp(&b.builder))
    });
    // Only offer one location for each builder/job; caller commits one at a time.
    Ok(offers)
}
