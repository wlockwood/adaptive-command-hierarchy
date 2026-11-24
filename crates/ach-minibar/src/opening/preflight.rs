use super::{OpeningConfig, OpeningStepKind};
use crate::{AdapterError, err};
use ach_core::ResourceAmount;
use minibar::{CompiledMap, WorldCatalog};

/// Static public-input checks, before constructing or stepping a native world.
pub fn validate_opening_catalog(
    c: &OpeningConfig,
    catalog: &WorldCatalog,
    map: &CompiledMap,
) -> Result<(), AdapterError> {
    let route_known = |d: &minibar::UnitDef| {
        d.strategic
            .movement_class
            .as_ref()
            .is_some_and(|name| map.passability.iter().any(|p| p.movement_class == *name))
    };
    for side in 0..2 {
        let (_, start) = catalog
            .get_by_name(&c.starts[side].definition)
            .ok_or_else(|| err("unknown commander definition"))?;
        if start.name != "armcom"
            || !start.strategic.is_builder
            || !start.strategic.is_mobile
            || start.strategic.is_factory
            || !route_known(start)
        {
            return Err(err(
                "this qualified opening requires the Armada commander and a known public movement class",
            ));
        }
        let mut planned = ResourceAmount::default();
        for step in &c.plans[side] {
            let (_, target) = catalog
                .get_by_name(&step.definition)
                .ok_or_else(|| err("unknown planned unit definition"))?;
            if step.kind == OpeningStepKind::Build && !target.strategic.is_building {
                return Err(err("opening builder plan requires a static building"));
            }
            if matches!(&step.siting,Some(super::OpeningSitePolicy::SafePower{..})) {
                let power=match step.definition.as_str() {
                    "armsolar"|"corsolar"=>target.strategic.energy_make>0. || target.strategic.energy_upkeep<0.,
                    "armwin"|"corwin"=>target.strategic.wind_generator>0.,
                    _=>false,
                };
                if !power || target.strategic.is_factory || target.strategic.is_builder {
                    return Err(err("SafePower requires the current source ordinary power generator definition"));
                }
            }
            if step.kind == OpeningStepKind::Produce && !target.strategic.is_mobile {
                return Err(err("factory plan requires a mobile product"));
            }
            if target.strategic.is_mobile && !route_known(target) {
                return Err(err("mobile product requires a known public route class"));
            }
            let producers: Vec<_> = catalog
                .definitions()
                .iter()
                .filter(|p| {
                    step.producer_definition
                        .as_ref()
                        .is_none_or(|n| *n == p.name)
                })
                .filter(|p| p.strategic.build_options.contains(&step.definition))
                .filter(|p| {
                    if step.kind == OpeningStepKind::Build {
                        p.strategic.is_builder && !p.strategic.is_factory
                    } else {
                        p.strategic.is_factory
                    }
                })
                .collect();
            if producers.is_empty() {
                return Err(err("no source-supported producer menu for planned unit"));
            }
            if producers
                .iter()
                .any(|p| p.strategic.is_mobile && !route_known(p))
            {
                return Err(err("mobile builder requires a known public route class"));
            }
            planned = planned.plus(ResourceAmount::new(
                target.metal_cost as f64,
                target.energy_cost as f64,
            ));
        }
        if !planned.valid() || !c.investment_limit.covers(planned) {
            return Err(err(
                "planned investment exceeds explicit lifetime authorization",
            ));
        }
    }
    for name in &c.scout_definitions {
        let (_, d) = catalog
            .get_by_name(name)
            .ok_or_else(|| err("unknown configured scout definition"))?;
        if !d.strategic.is_mobile || d.strategic.is_builder {
            return Err(err("recon definition must be a mobile nonbuilder"));
        }
    }
    Ok(())
}
