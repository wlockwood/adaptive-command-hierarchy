use std::{fs, path::PathBuf, process::Command};
fn scratch() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/cli-tests")
        .join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&p).unwrap();
    p
}
fn embedded_data(html: &str) -> serde_json::Value {
    let element = html
        .split("id=\"ach-data\"")
        .nth(1)
        .expect("replay data element");
    let content = element
        .split_once('>')
        .unwrap()
        .1
        .split("</script>")
        .next()
        .unwrap();
    serde_json::from_str(content).expect("valid safely embedded replay JSON")
}
#[test]
fn valid_cli_writes_complete_artifacts_and_refuses_overwrite() {
    let root = scratch();
    let input = root.join("scenario.json");
    let out = root.join("result");
    let c = ach_minibar::EpisodeConfig {
        max_ticks: 6,
        seed: 9_007_199_254_740_993,
        ..Default::default()
    };
    fs::write(&input, serde_json::to_vec(&c).unwrap()).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for f in [
        "manifest.json",
        "summary.json",
        "decisions.jsonl",
        "referee.json",
        "actions.jsonl",
        "replay.json",
        "replay.html",
    ] {
        assert!(out.join(f).is_file(), "missing {f}");
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    let replay: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("replay.json")).unwrap()).unwrap();
    let expected_keys: std::collections::BTreeSet<_> = [
        "schema_version",
        "name",
        "seed",
        "ticks_per_second",
        "map_size",
        "final_tick",
        "sample_stride",
        "verified_ticks",
        "frames",
        "decisions",
        "summary",
        "neutral_features",
        "battlefield",
    ]
    .into_iter()
    .collect();
    assert_eq!(
        replay
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        expected_keys
    );
    assert_eq!(replay["schema_version"], 1);
    // The default scenario has no native features: a recorded empty set.
    assert_eq!(replay["neutral_features"], serde_json::json!([]));
    assert_eq!(replay["battlefield"]["schema_version"], 1);
    assert!(replay["battlefield"]["heights"]["samples"].is_array());
    assert!(replay["battlefield"].get("static_blockers").is_none());
    assert_eq!(replay["ticks_per_second"], 30);
    assert_eq!(replay["seed"], "9007199254740993");
    assert_eq!(replay["summary"]["seed"], "9007199254740993");
    assert_eq!(replay["final_tick"], 6);
    assert_eq!(replay["verified_ticks"], 6);
    assert_eq!(replay["frames"][0]["tick"], 0);
    assert_eq!(
        replay["frames"].as_array().unwrap().last().unwrap()["tick"],
        6
    );
    assert!(replay["decisions"][0]["ownership"][0]["unit"].is_string());
    assert_eq!(
        embedded_data(&fs::read_to_string(out.join("replay.html")).unwrap()),
        replay
    );
    assert_eq!(manifest["build"]["source_identity_stage"], "cargo-build");
    for project in ["ach", "minibar"] {
        assert!(manifest["build"][project]["content_fingerprint"].is_string());
        assert!(manifest["current_worktree"][project]["content_fingerprint"].is_string());
    }
    assert_eq!(
        manifest["current_worktree"]["identity_stage"],
        "artifact-write"
    );
    let executable = fs::read(env!("CARGO_BIN_EXE_ach-runner")).unwrap();
    let expected = executable.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(
        manifest["executable"]["content_fingerprint"],
        format!("{expected:016x}")
    );
    assert_eq!(manifest["executable"]["size_bytes"], executable.len());
    let first = fs::read(out.join("summary.json")).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(first, fs::read(out.join("summary.json")).unwrap());
}
#[test]
fn invalid_config_and_options_fail_before_output_creation() {
    let root = scratch();
    let input = root.join("bad.json");
    let out = root.join("result");
    for bad in [
        serde_json::json!({"schema_version":99}),
        serde_json::json!({"max_ticks":0}),
        serde_json::json!({"bots":[{"cadences":{"operations":0}},{}]}),
        serde_json::json!({"catalog_path":"missing.json"}),
    ] {
        fs::write(&input, bad.to_string()).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args([
                "--scenario",
                input.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(!out.exists());
        assert!(!r.stderr.is_empty());
    }
    let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .arg("--unknown")
        .output()
        .unwrap();
    assert!(!r.status.success());
}
#[test]
fn help_is_successful_and_actionable() {
    let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(r.status.success());
    assert!(String::from_utf8_lossy(&r.stdout).contains("--scenario"));
    assert!(String::from_utf8_lossy(&r.stdout).contains("--inspect"));
}

fn recorded_run() -> PathBuf {
    let root = scratch();
    let input = root.join("scenario.json");
    let out = root.join("recording");
    fs::write(
        &input,
        serde_json::to_vec(&ach_minibar::EpisodeConfig {
            max_ticks: 6,
            ..Default::default()
        })
        .unwrap(),
    )
    .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    // Model a recording made by the original five-artifact runner.
    for name in ["replay.json", "replay.html"] {
        if out.join(name).exists() {
            fs::remove_file(out.join(name)).unwrap();
        }
    }
    out
}
fn inspect(run: &std::path::Path, out: Option<&std::path::Path>) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ach-runner"));
    cmd.arg("--inspect").arg(run);
    if let Some(out) = out {
        cmd.arg("--out").arg(out);
    }
    cmd.output().unwrap()
}
#[test]
fn inspect_preserves_original_artifacts_and_refuses_overwrite() {
    let run = recorded_run();
    let originals: Vec<_> = [
        "manifest.json",
        "summary.json",
        "decisions.jsonl",
        "actions.jsonl",
        "referee.json",
    ]
    .into_iter()
    .map(|name| (name, fs::read(run.join(name)).unwrap()))
    .collect();
    let r = inspect(&run, None);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(run.join("replay.html").is_file());
    assert!(
        !run.join("replay.json").exists(),
        "inspect only writes its requested HTML"
    );
    for (name, bytes) in &originals {
        assert_eq!(*bytes, fs::read(run.join(name)).unwrap());
    }
    let before = fs::read(run.join("replay.html")).unwrap();
    let r = inspect(&run, None);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("already exists"));
    assert_eq!(before, fs::read(run.join("replay.html")).unwrap());
    let custom = run.join("custom.html");
    assert!(inspect(&run, Some(&custom)).status.success());
}
#[test]
fn inspect_refuses_corrupt_incomplete_and_schema_mismatched_recordings() {
    for (file, mode) in [
        ("actions.jsonl", "corrupt"),
        ("actions.jsonl", "incomplete"),
        ("decisions.jsonl", "schema"),
        ("decisions.jsonl", "incomplete"),
        ("referee.json", "hash"),
        ("referee.json", "incomplete"),
        ("summary.json", "schema"),
        ("manifest.json", "schema"),
    ] {
        let run = recorded_run();
        let path = run.join(file);
        let mut text = fs::read_to_string(&path).unwrap();
        if mode == "corrupt" {
            text = "{broken}\n".into();
        } else if file.ends_with("jsonl") {
            let mut lines: Vec<serde_json::Value> = text
                .lines()
                .map(|s| serde_json::from_str(s).unwrap())
                .collect();
            if mode == "schema" {
                lines[0]["schema_version"] = 99.into();
            } else {
                lines.pop();
            }
            text = lines.iter().map(|v| format!("{v}\n")).collect();
        } else {
            let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
            if mode == "schema" {
                value["schema_version"] = 99.into();
            } else if mode == "hash" {
                value["state_hashes"][0][1] = 0.into();
            } else {
                value["state_hashes"].as_array_mut().unwrap().pop();
            }
            text = value.to_string();
        }
        fs::write(path, text).unwrap();
        let r = inspect(&run, None);
        assert!(!r.status.success(), "accepted {file} {mode}");
        assert!(!run.join("replay.html").exists());
        assert!(!r.stderr.is_empty());
    }
}
#[test]
fn inspect_rejects_mixed_mode_options_and_missing_sources() {
    let run = recorded_run();
    for option in ["--scenario", "--seed", "--max-ticks", "--doctrine"] {
        let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args(["--inspect", run.to_str().unwrap(), option, "1"])
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(String::from_utf8_lossy(&r.stderr).contains("cannot combine"));
    }
    let path = run.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    manifest["configuration"]["catalog_path"] = "missing-catalog.json".into();
    fs::write(path, manifest.to_string()).unwrap();
    let r = inspect(&run, None);
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("catalog"));
    assert!(!run.join("replay.html").exists());
}
#[test]
fn inspector_escapes_recorded_text_and_preserves_large_identifiers() {
    let run = recorded_run();
    let path = run.join("decisions.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let mut decisions: Vec<serde_json::Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    decisions[0]["events"][0]["detail"] =
        "</script><script>alert('recorded')</script>\u{2028}\u{2029}".into();
    decisions[0]["ownership"][0]["unit"] = serde_json::json!(9007199254740993u64);
    fs::write(
        &path,
        decisions
            .iter()
            .map(|v| format!("{v}\n"))
            .collect::<String>(),
    )
    .unwrap();
    let r = inspect(&run, None);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let html = fs::read_to_string(run.join("replay.html")).unwrap();
    assert!(!html.contains("</script><script>alert"));
    assert!(!html.contains('\u{2028}'));
    assert!(!html.contains('\u{2029}'));
    assert!(html.contains("\\u003c/script>"));
    assert!(html.contains("\"unit\":\"9007199254740993\""));
    let data = embedded_data(&html);
    assert_eq!(
        data["decisions"][0]["events"][0]["detail"],
        decisions[0]["events"][0]["detail"]
    );
    assert_eq!(
        data["decisions"][0]["ownership"][0]["unit"],
        "9007199254740993"
    );
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("\"unit\":9007199254740993")
    );
}

/// Development integration: default Rust tests do not require Node.js.
#[test]
#[ignore = "requires Node.js; run explicitly for inspector serialization/model integration"]
fn serialized_large_proposal_ids_correlate_with_acknowledgments_in_javascript() {
    let run = recorded_run();
    let path = run.join("decisions.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let mut decisions: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let original_id = decisions[0]["issued"][0]["id"].clone();
    let unit = decisions[0]["issued"][0]["command"]["unit"]
        .as_u64()
        .or_else(|| decisions[0]["issued"][0]["command"]["factory"].as_u64())
        .unwrap()
        .to_string();
    decisions[0]["issued"][0]["id"] = serde_json::json!(9_007_199_254_740_993u64);
    let acknowledgment = decisions
        .iter_mut()
        .find(|record| record["tick"] == 1 && record["side"] == 0)
        .unwrap()["feedback"]["commands"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|result| result["proposal"] == original_id)
        .unwrap();
    acknowledgment["proposal"] = serde_json::json!(9_007_199_254_740_993u64);
    let modified = decisions
        .iter()
        .map(|record| format!("{record}\n"))
        .collect::<String>();
    fs::write(&path, &modified).unwrap();
    let result = inspect(&run, None);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(modified, fs::read_to_string(&path).unwrap());
    let model = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("viewer/model.js");
    let script = r#"
        const assert = require('node:assert/strict');
        const fs = require('node:fs');
        const model = require(process.argv[2]);
        const html = fs.readFileSync(process.argv[1], 'utf8');
        const data = JSON.parse(html.match(/<script id="ach-data" type="application\/json">([\s\S]*?)<\/script>/)[1]);
        const prepared = model.prepare(data);
        const state = model.snapshot(prepared, 1, 'side0', 0);
        const selected = model.select(state, {kind:'unit', id:process.argv[3]});
        assert.equal(selected.command.id, '9007199254740993');
        assert.equal(selected.result.proposal, '9007199254740993');
        assert.equal(selected.result.accepted, true);
        assert.equal(typeof data.summary.tiers.unit, 'number');
        assert.equal(typeof data.summary.tiers.squad, 'number');
        assert.equal(typeof data.summary.tiers.platoon, 'number');
        assert.equal(typeof state.tick, 'number');
    "#;
    let result = Command::new("node")
        .arg("-e")
        .arg(script)
        .arg(run.join("replay.html"))
        .arg(model)
        .arg(unit)
        .output()
        .expect("Node.js is required for this explicitly selected development test");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn inspect_resolves_old_relative_external_map_from_another_working_directory() {
    let root = scratch();
    let map = serde_json::json!({"map_name":"CLI relative-map fixture","map_size":[1024,512],"water_level":0,"terrain":{"heights":[[0,0],[0,0]],"movement_classes":{"BOT":[[true,true],[true,true]]}},"metal_spots":[],"geothermal_spots":[]});
    fs::write(root.join("map.json"), map.to_string()).unwrap();
    fs::create_dir(root.join("scenario")).unwrap();
    let mut config = ach_minibar::EpisodeConfig {
        max_ticks: 6,
        map_path: Some("../map.json".into()),
        ..Default::default()
    };
    for bot in &mut config.bots {
        bot.region.radius = 2000.0;
    }
    fs::write(
        root.join("scenario/input.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let run = root.join("recording");
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .current_dir(&root)
        .args(["--scenario", "scenario/input.json", "--out", "recording"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_file(run.join("replay.html")).unwrap();
    let manifest_path = run.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    // Older runners saved a scenario-prefixed relative source path.
    // Recreate the pre-versioned identity as well as its relative path.
    manifest
        .as_object_mut()
        .unwrap()
        .remove("configuration_identity_version");
    manifest["executor_version"] = "deterministic-five-modes-v2".into();
    for bot in manifest["configuration"]["bots"].as_array_mut().unwrap() {
        bot.as_object_mut().unwrap().remove("combat_execution");
    }
    manifest["configuration"]["map_path"] = "scenario/../map.json".into();
    let old: ach_minibar::EpisodeConfig =
        serde_json::from_value(manifest["configuration"].clone()).unwrap();
    let hash = serde_json::to_vec(&old)
        .unwrap()
        .iter()
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
    manifest["configuration_fingerprint"] = format!("{hash:016x}").into();
    fs::write(&manifest_path, manifest.to_string()).unwrap();
    let before = fs::read(&manifest_path).unwrap();
    let unrelated = scratch();
    let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .current_dir(unrelated)
        .arg("--inspect")
        .arg(&run)
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(before, fs::read(manifest_path).unwrap());
    // Changed input is refused even if the path still exists.
    fs::write(root.join("map.json"), "{}").unwrap();
    let r = inspect(&run, Some(&run.join("changed.html")));
    assert!(!r.status.success());
    assert!(String::from_utf8_lossy(&r.stderr).contains("fingerprint"));
    assert!(!run.join("changed.html").exists());
}

#[test]
fn cover_destruction_payload_drives_referee_only_features_in_the_viewer_model() {
    let root = scratch();
    let scenario = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/cover-destruction/cover-destruction.json");
    let out = root.join("cover");
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            scenario.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let html = fs::read_to_string(out.join("replay.html")).unwrap();
    let data = embedded_data(&html);
    let cover = &data["neutral_features"][0];
    assert_eq!(cover["definition"], "synthetic-cover");
    assert_eq!(cover["removal"]["cause"], "destroyed");
    let removal = cover["removal"]["tick"].as_u64().unwrap();
    assert!(removal > 1 && removal < data["final_tick"].as_u64().unwrap());
    // Reconstructing the recorded run again gives the same feature record.
    let second = root.join("again.html");
    let inspected = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--inspect",
            out.to_str().unwrap(),
            "--out",
            second.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(inspected.status.success());
    assert_eq!(
        embedded_data(&fs::read_to_string(&second).unwrap())["neutral_features"],
        data["neutral_features"]
    );
    let model = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("viewer/model.js");
    let script = r#"
        const assert = require('node:assert/strict');
        const fs = require('node:fs');
        const model = require(process.argv[2]);
        const html = fs.readFileSync(process.argv[1], 'utf8');
        const data = JSON.parse(html.match(/<script id="ach-data" type="application\/json">([\s\S]*?)<\/script>/)[1]);
        const removal = Number(process.argv[3]);
        const prepared = model.prepare(data);
        const at = (tick, mode) => model.snapshot(prepared, tick, mode, 0);
        const before = at(removal - 1, 'referee').features, after = at(removal, 'referee').features;
        assert.equal(data.sample_stride, 1, 'exact ticks require an unsampled fixture');
        assert.equal(before.recorded, true);
        assert.deepEqual(before.present.map(f => f.id), ['4294967296']);
        assert.deepEqual(after.present, []);
        assert.equal(after.removed[0].tick, removal);
        assert.equal(after.removed[0].cause, 'destroyed');
        for (const mode of ['side0', 'side1']) {
          const state = at(removal - 1, mode);
          assert.equal(state.features, null);
          assert.equal(model.select(state, {kind: 'feature', id: '4294967296'}), null);
          assert.ok(!JSON.stringify(state).includes('synthetic-cover'));
        }
        const old = {...data}; delete old.neutral_features;
        assert.equal(model.snapshot(model.prepare(old), removal, 'referee', 0).features.recorded, false);
    "#;
    let result = Command::new("node")
        .arg("-e")
        .arg(script)
        .arg(out.join("replay.html"))
        .arg(model)
        .arg(removal.to_string())
        .output()
        .expect("Node.js is required for this explicitly selected development test");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(root).ok();
}
