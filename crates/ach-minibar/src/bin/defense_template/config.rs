use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    #[default]
    West,
    East,
    North,
    South,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub definition: String,
    pub position: [f32; 2],
    #[serde(default)]
    pub facing: Facing,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Mission {
    ProtectExtractors,
    DenyRegion { min: [f32; 2], max: [f32; 2] },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub schema_version: u32,
    pub case_id: String,
    pub map_path: PathBuf,
    pub catalog_path: PathBuf,
    pub max_ticks: u64,
    pub seed: u64,
    pub movement_class: String,
    pub energy_income: f64,
    #[serde(default)]
    pub enhanced_attacker: bool,
    #[serde(default)]
    pub campaign_attacker: bool,
    #[serde(default)]
    pub sample_stride: u64,
    pub extractor_definition: String,
    #[serde(default)]
    pub extractor_radius: Option<f32>,
    pub protected_nodes: Vec<usize>,
    pub defenders: Vec<Placement>,
    /// Controlled combat calibration only; the legacy harness accepts static defenses.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_mobile_defenders: bool,
    pub attackers: Vec<Placement>,
    pub attack_goal: [f32; 2],
    pub mission: Mission,
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.campaign_attacker && !self.enhanced_attacker {
            return Err("campaign attacker requires enhanced attacker".into());
        }
        if self.schema_version != 1
            || self.case_id.trim().is_empty()
            || self.movement_class.trim().is_empty()
            || self.extractor_definition.trim().is_empty()
            || self.map_path.as_os_str().is_empty()
            || self.catalog_path.as_os_str().is_empty()
        {
            return Err(
                "schema 1 and nonempty case, paths, movement class and extractor are required"
                    .into(),
            );
        }
        if !(1..=18_000).contains(&self.max_ticks)
            || !self.energy_income.is_finite()
            || self.energy_income < 0.0
            || self.energy_income > 100_000.0
        {
            return Err(
                "finite horizon 1..18000 and external energy income 0..100000 required".into(),
            );
        }
        if self
            .extractor_radius
            .is_some_and(|r| !r.is_finite() || r <= 0.0 || r > 2048.0)
        {
            return Err("extractor radius must be finite in (0,2048]".into());
        }
        if self.attackers.is_empty()
            || self.attackers.len() + self.defenders.len() + self.protected_nodes.len() > 512
            || (self.sample_stride > 0 && self.max_ticks / self.sample_stride > 2000)
        {
            return Err(
                "require attackers, at most 512 entities and at most 2000 trajectory intervals"
                    .into(),
            );
        }
        let distinct: std::collections::BTreeSet<_> = self.protected_nodes.iter().collect();
        if distinct.len() != self.protected_nodes.len()
            || (matches!(self.mission, Mission::ProtectExtractors)
                && self.protected_nodes.is_empty())
        {
            return Err("protect requires distinct source node indices".into());
        }
        if !self.attack_goal.iter().all(|v| v.is_finite())
            || self.attackers.iter().chain(&self.defenders).any(|p| {
                p.definition.trim().is_empty() || !p.position.iter().all(|v| v.is_finite())
            })
        {
            return Err("finite positions and nonempty definitions required".into());
        }
        if let Mission::DenyRegion { min, max } = self.mission
            && (!(0..2).all(|i| min[i].is_finite() && max[i].is_finite() && min[i] < max[i])
                || self
                    .attackers
                    .iter()
                    .any(|p| enters_region(p.position, p.position, min, max)))
        {
            return Err("region must have area and attackers must begin outside it".into());
        }
        Ok(())
    }
}

/// Closed rectangle/segment intersection catches entry and exit in one tick.
pub fn enters_region(from: [f32; 2], to: [f32; 2], min: [f32; 2], max: [f32; 2]) -> bool {
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for i in 0..2 {
        let delta = to[i] - from[i];
        if delta.abs() < f32::EPSILON {
            if from[i] < min[i] || from[i] > max[i] {
                return false;
            }
        } else {
            let a = (min[i] - from[i]) / delta;
            let b = (max[i] - from[i]) / delta;
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
            if enter > leave {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> Config {
        serde_json::from_value(serde_json::json!({
            "schema_version":1,"case_id":"test","map_path":"map.json","catalog_path":"catalog.json",
            "max_ticks":1800,"seed":1,"movement_class":"bot2","energy_income":500.0,
            "extractor_definition":"armmex","protected_nodes":[0],"defenders":[],
            "attackers":[{"definition":"armpw","position":[16.0,16.0]}],
            "attack_goal":[512.0,256.0],"mission":{"kind":"protect_extractors"}
        }))
        .unwrap()
    }
    #[test]
    fn zero_defense_is_legal_but_empty_attack_is_not() {
        let mut c = config();
        assert!(c.validate().is_ok());
        c.attackers.clear();
        assert!(c.validate().is_err());
    }
    #[test]
    fn mobile_defenders_require_explicit_opt_in() {
        let default = config();
        assert!(!default.allow_mobile_defenders);
        let mut value = serde_json::to_value(default).unwrap();
        value["allow_mobile_defenders"] = serde_json::json!(true);
        let opted_in: Config = serde_json::from_value(value).unwrap();
        assert!(opted_in.allow_mobile_defenders);
    }
    #[test]
    fn campaign_capacity_accepts_512_entities_and_rejects_513() {
        let mut c = config();
        c.attackers = vec![c.attackers[0].clone(); 511];
        assert!(c.validate().is_ok()); // One protected extractor is the 512th entity.
        c.defenders.push(c.attackers[0].clone());
        assert!(c.validate().is_err());
    }
    #[test]
    fn protect_requires_distinct_source_nodes() {
        let mut c = config();
        c.protected_nodes = vec![0, 0];
        assert!(c.validate().is_err());
        c.protected_nodes.clear();
        assert!(c.validate().is_err());
    }
    #[test]
    fn finite_horizon_and_economy_are_required() {
        for ticks in [0, 18_001] {
            let mut c = config();
            c.max_ticks = ticks;
            assert!(c.validate().is_err());
        }
        let mut c = config();
        c.energy_income = f64::INFINITY;
        assert!(c.validate().is_err());
        c.energy_income = -1.0;
        assert!(c.validate().is_err());
    }
    #[test]
    fn deny_region_must_have_area_and_attackers_start_outside() {
        let mut c = config();
        c.mission = Mission::DenyRegion {
            min: [0.0, 0.0],
            max: [32.0, 32.0],
        };
        assert!(c.validate().is_err());
        c.mission = Mission::DenyRegion {
            min: [32.0, 32.0],
            max: [32.0, 64.0],
        };
        assert!(c.validate().is_err());
        c.mission = Mission::DenyRegion {
            min: [32.0, 32.0],
            max: [64.0, 64.0],
        };
        assert!(c.validate().is_ok());
    }
    #[test]
    fn swept_region_entry_includes_boundary_and_diagonal_but_not_near_miss() {
        let min = [10.0, 10.0];
        let max = [20.0, 20.0];
        assert!(enters_region([0.0, 15.0], [30.0, 15.0], min, max));
        assert!(enters_region([0.0, 0.0], [30.0, 30.0], min, max));
        assert!(enters_region([10.0, 15.0], [10.0, 15.0], min, max));
        assert!(!enters_region([0.0, 9.0], [30.0, 9.0], min, max));
        assert!(!enters_region([0.0, 0.0], [0.0, 0.0], min, max));
    }
}
