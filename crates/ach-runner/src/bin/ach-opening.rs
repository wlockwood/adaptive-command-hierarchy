#[path = "../viewer_payload.rs"]
mod viewer_payload;
use ach_minibar::opening::{
    OpeningConfig, prepare_opening, register_manifest_call, register_native_call,
    register_native_capture, run_prepared_opening_with_failure_diagnostics,
};
use std::{fs, path::PathBuf};
use viewer_payload::{html, stringify_identifiers as stringify_ids};
fn fingerprint(path: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut buffer = [0u8; 65536];
    let mut hash = 0xcbf29ce484222325u64;
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        for byte in &buffer[..count] {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    Ok(format!("fnv1a64:{hash:016x}"))
}

fn check_frozen_inputs(
    output: &std::path::Path,
    inputs: &ach_minibar::opening::OpeningInputReceipts,
) -> Result<(), ach_minibar::AdapterError> {
    inputs.verify_copies(&output.join("inputs"))
}

fn manifest_preview(
    preview: &ach_minibar::opening::OpeningPlanPreview,
) -> Result<serde_json::Value, ach_minibar::AdapterError> {
    // Serialize through the same wire format as --preview. Value::from(f32)
    // widens first, changing numbers such as 14.9 into 14.899999618530273.
    let wire = serde_json::to_vec(preview)
        .map_err(|e| ach_minibar::AdapterError(e.to_string()))?;
    serde_json::from_slice(&wire).map_err(|e| ach_minibar::AdapterError(e.to_string()))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] || args.is_empty() {
        println!(
            "ach-opening --scenario PATH --out DIR [--qualification PATH]\nach-opening --preview PATH\nach-opening --inspect RUN_DIR --out NEW_DIR\nPreview prints the prepared initial jobs and SHA256 receipts without simulation or registration. Runs a finite, registered commander construction/economy qualification. Inspect rebuilds presentation from recorded data without simulation. Does not start training."
        );
        return Ok(());
    }
    if args.len() == 2 && args[0] == "--preview" {
        let source = PathBuf::from(&args[1]);
        let mut config: OpeningConfig = serde_json::from_slice(&fs::read(&source)?)?;
        config.resolve_paths(source.parent().ok_or("scenario has no parent")?);
        let prepared = prepare_opening(&config)?;
        println!("{}", serde_json::to_string_pretty(prepared.preview())?);
        return Ok(());
    }
    if args.len() == 4 && args[0] == "--inspect" && args[2] == "--out" {
        let source = PathBuf::from(&args[1]).join("replay.json");
        let output = PathBuf::from(&args[3]);
        if output.exists() && fs::read_dir(&output)?.next().is_some() {
            return Err("inspection output must be absent or empty".into());
        }
        let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&source)?)?;
        let result_path = PathBuf::from(&args[1]).join("result.json");
        let mut companion = None;
        if value["opening"].get("final_sides").is_none() && result_path.is_file() {
            let result: serde_json::Value = serde_json::from_slice(&fs::read(&result_path)?)?;
            let seed = |v: &serde_json::Value| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(str::to_owned))
            };
            if result["name"] != value["name"]
                || result["ticks"] != value["final_tick"]
                || seed(&result["seed"]) != seed(&value["seed"])
            {
                return Err(
                    "legacy companion results do not match replay name, seed and horizon".into(),
                );
            }
            value["opening"]["final_sides"] = result["sides"].clone();
            value["opening"]["referee"] = result["referee"].clone();
            companion = Some(
                serde_json::json!({"source":result_path,"source_identity":fingerprint(&result_path)?}),
            );
        }
        stringify_ids(&mut value);
        if value["schema_version"] != 1 || value["capture_mode"] != "live_native_pass" {
            return Err("not a supported opening capture".into());
        }
        fs::create_dir_all(&output)?;
        fs::write(output.join("replay.html"), html(&value)?)?;
        fs::write(
            output.join("presentation.json"),
            serde_json::to_vec_pretty(
                &serde_json::json!({"source":source,"source_identity":fingerprint(&source)?,"legacy_companion":companion,"native_calls":0}),
            )?,
        )?;
        println!("Rebuilt opening replay presentation; no native calls.");
        return Ok(());
    }
    if ![4, 6].contains(&args.len())
        || args[0] != "--scenario"
        || args[2] != "--out"
        || (args.len() == 6 && args[4] != "--qualification")
    {
        return Err("use --scenario PATH --out DIR [--qualification PATH]".into());
    }
    let qualification = (args.len() == 6).then(|| PathBuf::from(&args[5]));
    let source = PathBuf::from(&args[1]);
    let output = PathBuf::from(&args[3]);
    if output.exists() && fs::read_dir(&output)?.next().is_some() {
        return Err("opening output directory must be absent or empty".into());
    }
    let source_bytes = fs::read(&source)?;
    let mut config: OpeningConfig = serde_json::from_slice(&source_bytes)?;
    config.resolve_paths(source.parent().ok_or("scenario has no parent")?);
    config.validate()?;
    fs::create_dir_all(&output)?;
    fs::write(output.join("scenario.json"), &source_bytes)?;
    fs::create_dir_all(output.join("inputs"))?;
    fs::copy(&config.catalog_path, output.join("inputs/catalog.json"))?;
    fs::copy(&config.map_path, output.join("inputs/map.json"))?;
    if let Some(path) = &qualification {
        fs::copy(path, output.join("inputs/qualification-manifest.json"))?;
    }
    if let Some(energy) = &config.adaptive_energy {
        fs::copy(
            &energy.wind_contract_path,
            output.join("inputs/wind-contract.json"),
        )?;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let executable = std::env::current_exe()?;
    let mut manifest = serde_json::json!({"schema_version":1,"stage":config.qualification_stage.as_str(),"scenario":source,"resolved_config":config,"implementation":"construction-income-v1","native_patch":"patches/minibar-opening-protocol.patch","native_patch_identity":fingerprint(&root.join("patches/minibar-opening-protocol.patch"))?,"native_world_identity":fingerprint(&root.join("../minibar/src/world.rs"))?,"native_strategy_identity":fingerprint(&root.join("../minibar/src/strategy.rs"))?,"catalog_identity":fingerprint(&config.catalog_path)?,"map_identity":fingerprint(&config.map_path)?,"executable":executable,"executable_identity":fingerprint(&executable)?,"not_training":true,"frozen_inputs":{"catalog":"inputs/catalog.json","map":"inputs/map.json"},"trace_owner":if config.capture_replay {"replay.json"}else{"none; compact checkpoints and events only"},"checkpoint_interval_ticks":1800,"expected":"run registered horizon; actual project receipts/completion/spend; per-asset generation reconciles to native economy; no invented income"});
    manifest["factory_egress_policy"] = serde_json::json!({"source":"crates/ach-minibar/src/opening/factory_egress.rs",
        "source_identity":fingerprint(&root.join("crates/ach-minibar/src/opening/factory_egress.rs"))?,
        "mode":"bounded public layout gate; construction reservations, not movement obstacles; final owned layout proof recorded in side results"});
    if let Some(path) = &qualification {
        manifest["qualification"] = serde_json::json!({"source":path,"identity":fingerprint(&output.join("inputs/qualification-manifest.json"))?});
        manifest["frozen_inputs"]["qualification"] = "inputs/qualification-manifest.json".into();
    }
    if let Some(energy) = &config.adaptive_energy {
        manifest["wind_contract"] = serde_json::json!({"source":energy.wind_contract_path,"identity":fingerprint(&output.join("inputs/wind-contract.json"))?});
        manifest["frozen_inputs"]["wind_contract"] = "inputs/wind-contract.json".into();
    }
    let utility_patch = root.join("patches/minibar-builder-utility.patch");
    if utility_patch.is_file() {
        manifest["native_utility_patch"] = serde_json::json!({"path":"patches/minibar-builder-utility.patch","identity":fingerprint(&utility_patch)?});
    }
    let priority_patch = root.join("patches/minibar-build-priority.patch");
    if priority_patch.is_file() {
        manifest["native_priority_patch"] = serde_json::json!({"path":"patches/minibar-build-priority.patch","identity":fingerprint(&priority_patch)?});
    }
    let metal_patch = root.join("patches/minibar-discrete-metal-nearest.patch");
    if metal_patch.is_file() {
        manifest["native_discrete_metal_patch"] = serde_json::json!({"path":"patches/minibar-discrete-metal-nearest.patch","identity":fingerprint(&metal_patch)?});
        manifest["native_map_identity"] = fingerprint(&root.join("../minibar/src/map.rs"))?.into();
        manifest["native_placement_identity"] =
            fingerprint(&root.join("../minibar/src/placement.rs"))?.into();
    }
    if (0..2).any(|side| config.economy_for(side).is_some()) {
        manifest["implementation"] = "rolling-economy-protected-construction-v1".into();
    }
    fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    let register = if config.capture_replay {
        register_native_capture
    } else {
        register_native_call
    };
    let call = if let Some(path) = &qualification {
        let call = register_manifest_call(
            path,
            config.qualification_stage.as_str(),
            &config.name,
            config.max_ticks,
            config.capture_replay,
        )?;
        if fingerprint(path)? != fingerprint(&output.join("inputs/qualification-manifest.json"))? {
            return Err("qualification manifest changed while preparing run; registered call remains consumed".into());
        }
        call
    } else {
        register(
            config.qualification_stage.as_str(),
            &config.name,
            config.max_ticks,
            "full registered horizon; project acknowledgments and owned lifecycle; attributable actual income matches team gather",
        )?
    };
    let execution = (|| {
        let prepared = prepare_opening(&config)?;
        check_frozen_inputs(&output, &prepared.preview().inputs)?;
        manifest["effective_plan"] = manifest_preview(prepared.preview())?;
        fs::write(
            output.join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)
                .map_err(|e| ach_minibar::AdapterError(e.to_string()))?,
        )
        .map_err(|e| ach_minibar::AdapterError(e.to_string()))?;
        run_prepared_opening_with_failure_diagnostics(
            &prepared,
            Some(&output.join("failure-diagnostics.json")),
        )
    })();
    let mut result = match execution {
        Ok(r) => r,
        Err(e) => {
            fs::write(
                output.join("failure.json"),
                serde_json::to_vec_pretty(&serde_json::json!({"call":call,"error":e.to_string()}))?,
            )?;
            return Err(e.into());
        }
    };
    let decisions = std::mem::take(&mut result.decisions);
    if let Some(capture) = result.replay.take() {
        let samples = std::mem::take(&mut result.samples);
        result.samples = samples
            .iter()
            .filter(|s| s.tick == 0 || s.tick.is_multiple_of(1800) || s.tick == result.ticks)
            .cloned()
            .collect();
        let mut payload = serde_json::json!({"schema_version":1,"name":result.name,"seed":result.seed,"ticks_per_second":30,"map_size":config.map_size,"final_tick":result.ticks,"sample_stride":capture.sample_stride,"verified_ticks":0,"capture_mode":"live_native_pass","trace_retention":"quiet 30-tick heartbeat plus issued/deferred commands, feedback, authority, lifecycle, report status/reason transitions and nonroutine events; no control changes","frames":capture.frames,"battlefield":capture.battlefield,"decisions":decisions,"summary":{"outcomes":[],"ticks":result.ticks,"issued_actions":result.issued_actions,"rejected":result.rejected_actions},"opening":{"samples":samples,"events":result.events,"final_sides":result.sides,"referee":result.referee}});
        stringify_ids(&mut payload);
        fs::write(output.join("replay.json"), serde_json::to_vec(&payload)?)?;
        fs::write(output.join("replay.html"), html(&payload)?)?;
    }
    fs::write(
        output.join("result.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    println!(
        "{} ticks; {} engine actions, {} rejected; qualification call {}",
        result.ticks, result.issued_actions, result.rejected_actions, call
    );
    for side in result.sides {
        println!(
            "side {}: plan_complete={}, {}/{} completed jobs, {} unresolved; metal generated {:.2}, energy generated {:.2}; spent {:.2}M/{:.2}E",
            side.side,
            side.plan_completed,
            side.jobs
                .iter()
                .filter(|j| j.state == ach_core::opening::ConstructionState::Completed)
                .count(),
            side.jobs.len(),
            side.unresolved,
            side.economy.metal_generated,
            side.economy.energy_generated,
            side.economy.metal_spent,
            side.economy.energy_spent
        );
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod preview_manifest_tests {
    use super::*;

    fn prepared() -> ach_minibar::opening::PreparedOpening {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/bar-opening/pressure-v2/fe-calibration-risk-on.json");
        let mut config: OpeningConfig = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        config.resolve_paths(path.parent().unwrap());
        prepare_opening(&config).unwrap()
    }

    #[test]
    fn live_pressure_preview_equals_the_embedded_manifest_record() {
        let prepared = prepared();
        let wire: serde_json::Value =
            serde_json::from_str(&serde_json::to_string_pretty(prepared.preview()).unwrap()).unwrap();
        let embedded = manifest_preview(prepared.preview()).unwrap();
        assert_eq!(wire, embedded, "native manifest must retain exactly the previewed JSON values");
    }

    #[test]
    fn preview_manifest_preserves_f32_wire_numbers_and_plan_identity() {
        let mut preview = prepared().preview().clone();
        for value in [0.0_f32, -0.0, 14.9, 237.90192, f32::MIN_POSITIVE, f32::MAX] {
            preview.wind.host_expected_output = value;
            let wire: serde_json::Value =
                serde_json::from_slice(&serde_json::to_vec(&preview).unwrap()).unwrap();
            let embedded = manifest_preview(&preview).unwrap();
            assert_eq!(wire, embedded, "f32 {value} widened while embedding the receipt");
            assert_eq!(embedded["plan_sha256"], preview.plan_sha256);
        }
    }
}
