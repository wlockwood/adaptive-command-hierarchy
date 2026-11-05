//! Opt-in standalone armed refuge input. The table and consumed catalog are pinned.
use crate::*;
use ach_core::team::refuge_destination::RefugeHysteresis;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArmedRefugeHostConfig {
    pub definition_table_path: PathBuf,
    pub catalog_sha256: String,
    pub spacing: f32,
    pub validity_ticks: u64,
    pub query_budget: usize,
    pub hysteresis: RefugeHysteresis,
    /// Explicit Operations delegation for same-cohort rally/Reach revisions.
    /// False permits assessment only. No survivor release is authorized here.
    pub authorize_reach_revision: bool,
    /// Explicit distinct named physical deployment goal; false preserves Reach.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled_formation: bool,
}
impl ArmedRefugeHostConfig {
    pub fn validate(&self) -> Result<(), AdapterError> {
        if self.definition_table_path.as_os_str().is_empty()
            || self.catalog_sha256.len() != 64
            || !self.catalog_sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || self.validity_ticks == 0
            || self.validity_ticks > 30
        {
            return Err(err(
                "invalid armed refuge table pin or finite readiness window",
            ));
        }
        let table = ach_core::armed_refuge::ArmedDefinitionTable {
            catalog_sha256: self.catalog_sha256.clone(),
            definitions: Default::default(),
        };
        ach_core::team::refuge_intake::RefugeIntake::validate_template(
            &table,
            &[],
            self.spacing,
            self.query_budget,
        )?;
        ach_core::team::refuge_destination::RefugeDestinationState::new(self.hysteresis)
            .map_err(|_| err("invalid armed refuge hysteresis"))?;
        Ok(())
    }
}

/// The native loader currently takes a path. Read the source ONCE, hash that
/// exact buffer, and load an exclusive temporary copy of the same bytes. A
/// before/after hash of a separately opened live path would not prove consumption.
pub(crate) fn load_pinned_catalog(
    path: &Path,
) -> Result<(minibar::catalog::UnitCatalog, String), AdapterError> {
    use std::io::Write;
    let bytes = std::fs::read(path).map_err(err)?;
    let hash = minibar::learn::content_hash::sha256(&bytes);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(err)?
        .as_nanos();
    let temp = std::env::temp_dir().join(format!(
        "ach-refuge-catalog-{}-{nonce}.json",
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(err)?;
    struct Remove(PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _remove = Remove(temp.clone());
    file.write_all(&bytes).map_err(err)?;
    file.sync_all().map_err(err)?;
    drop(file);
    let catalog = minibar::catalog::load_catalog(&temp).map_err(err)?;
    Ok((catalog, hash))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nominal_catalog_footprints_are_explicit_disclosed_facts_without_world_or_default_projection_change()
     {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/bar-withdrawal-purpose/inputs/catalog.json");
        let loaded = minibar::catalog::load_catalog(&path).unwrap();
        let catalog = minibar::WorldCatalog::new(loaded.units.into_values().collect()).unwrap();
        let mut snapshot = ach_core::ActorSnapshot::empty(
            0,
            ach_core::Tick(0),
            ach_core::Point2::new(2048., 2048.),
        );
        for name in ["armhlt", "armpw"] {
            let (_, definition) = catalog.get_by_name(name).unwrap();
            assert!(
                crate::observation::profile(definition)
                    .combat
                    .static_footprint
                    .is_none()
            );
            snapshot
                .profiles
                .insert(name.into(), crate::observation::profile(definition));
        }
        crate::observation::disclose_static_footprints(&catalog, &mut snapshot).unwrap();
        assert!(
            snapshot.profiles["armhlt"]
                .combat
                .static_footprint
                .is_some()
        );
        assert!(snapshot.profiles["armpw"].combat.static_footprint.is_none());
        assert_eq!(
            snapshot.profiles.len(),
            2,
            "never disclose additional definitions or occupancy"
        );
        assert!(
            crate::observation::profile(catalog.get_by_name("armhlt").unwrap().1)
                .combat
                .static_footprint
                .is_none()
        );
    }
}
