//! Exclusive startup evidence. Only fresh-run startup calls this publisher; resume and fork do not.
use super::*;

pub(super) fn record(checkpoint: &GradientCheckpoint, config_source: &[u8], executable: &[u8]) -> Result<Vec<u8>, String> {
    if checkpoint.schema_version != GRADIENT_CHECKPOINT_VERSION || checkpoint.completed_iterations != 0 {
        return Err("initial state requires iteration zero".into());
    }
    checkpoint.actor.validate().map_err(display_err)?;
    checkpoint.critic.validate().map_err(display_err)?;
    if checkpoint.build_identity != build_identity() || checkpoint.input_fingerprint.is_empty()
        || checkpoint.bundle_inputs.is_empty() || config_source.is_empty() || executable.is_empty()
    {
        return Err("initial state requires complete build, input and config provenance".into());
    }
    let mut semantic = checkpoint.config.clone();
    semantic.iterations = 0;
    let fingerprint_material_json = serde_json::to_string(&(
        &checkpoint.build_identity, semantic, &checkpoint.bundle_inputs,
    )).map_err(display_err)?;
    if sha256(fingerprint_material_json.as_bytes()) != checkpoint.input_fingerprint {
        return Err("initial state fingerprint differs from its exact source material".into());
    }
    let initial_reference_rows_json = checkpoint.initial_reference.as_ref().map(|table| {
        let rows = serde_json::to_string(&table.rows).map_err(display_err)?;
        if sha256(rows.as_bytes()) != table.rows_sha256 {
            return Err("initial reference rows differ from their integrity hash".to_string());
        }
        Ok(rows)
    }).transpose()?;
    // A fork with inherited Adam state must never masquerade as a fresh initialization.
    let value = serde_json::to_value(checkpoint).map_err(display_err)?;
    for (name, parameters) in [("actor_optimizer", checkpoint.actor.parameters.len()), ("critic_optimizer", checkpoint.critic.parameters.len())] {
        let optimizer = &value[name];
        if optimizer["step"] != 0 || ["first_moment", "second_moment"].iter().any(|key| {
            optimizer[*key].as_array().is_none_or(|moments| moments.len() != parameters || moments.iter().any(|x| x.as_f64() != Some(0.0)))
        }) {
            return Err("initial state requires fresh complete Adam state".into());
        }
    }
    serde_json::to_vec_pretty(&serde_json::json!({
        "format": "ach-gradient-initial-state",
        "schema_version": 1,
        "executable_sha256": sha256(executable),
        "config_source_sha256": sha256(config_source),
        "fingerprint_material_json": fingerprint_material_json,
        "initial_reference_rows_json": initial_reference_rows_json,
        "checkpoint": checkpoint,
    })).map_err(display_err)
}

fn publish_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(display_err)?;
    file.write_all(bytes).map_err(display_err)?;
    file.sync_all().map_err(display_err)
}

pub(super) fn publish(output: &Path, checkpoint: &GradientCheckpoint, config_source: &[u8]) -> Result<(), String> {
    let executable = fs::read(std::env::current_exe().map_err(display_err)?).map_err(display_err)?;
    let bytes = record(checkpoint, config_source, &executable)?;
    publish_bytes(&output.join("initial-state.json"), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_snapshot_default_is_absent_from_wire() {
        let config: GradientTrainingConfig = serde_json::from_str("{}").unwrap();
        assert!(!config.record_initial_state);
        let mut wire = serde_json::to_value(&config).unwrap();
        assert!(wire.get("record_initial_state").is_none());
        wire["record_initial_state"] = true.into();
        assert!(serde_json::from_value::<GradientTrainingConfig>(wire).unwrap().record_initial_state);
    }

    #[test]
    fn initial_snapshot_publication_is_exclusive() {
        let path = std::env::temp_dir().join(format!("ach-initial-state-{}-{}.json", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        publish_bytes(&path, b"complete startup state").unwrap();
        assert!(publish_bytes(&path, b"later checkpoint or resume").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"complete startup state");
        fs::remove_file(path).unwrap();
    }
}
