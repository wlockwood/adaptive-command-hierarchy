use ach_minibar::{EpisodeConfig, EpisodeResult};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::Path,
    process::Command,
};
type Error = Box<dyn std::error::Error>;
fn fingerprint(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
fn sources(root: &Path, path: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    if !path.exists() {
        return Ok(());
    }
    if path.is_dir() {
        for item in fs::read_dir(path)? {
            let p = item?.path();
            let name = p.file_name().unwrap_or_default();
            if ["target", ".git", "node_modules"]
                .iter()
                .any(|n| name == *n)
            {
                continue;
            }
            sources(root, &p, files)?;
        }
    } else if path.extension().is_some_and(|e| e == "rs")
        || path
            .file_name()
            .is_some_and(|n| n == "Cargo.toml" || n == "Cargo.lock")
    {
        files.insert(
            path.strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/"),
            fs::read(path)?,
        );
    }
    Ok(())
}
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let result = Command::new("git")
        .arg("-c")
        .arg(format!("safe.directory={}", root.display()))
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    result
        .status
        .success()
        .then(|| String::from_utf8_lossy(&result.stdout).trim().to_string())
}
fn identity(root: &Path) -> Result<serde_json::Value, Error> {
    let mut files = BTreeMap::new();
    for child in ["src", "crates", "Cargo.toml", "Cargo.lock"] {
        sources(root, &root.join(child), &mut files)?;
    }
    let mut bytes = vec![];
    for (name, data) in &files {
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(data);
        bytes.push(0);
    }
    let status = git(root, &["status", "--porcelain", "--untracked-files=all"]);
    Ok(
        serde_json::json!({"head":git(root,&["rev-parse","HEAD"]),"dirty":status.as_ref().map(|s|!s.is_empty()),"source_files":files.len(),"content_fingerprint":fingerprint(&bytes),"fingerprint_algorithm":"fnv1a64-path-and-content-v1"}),
    )
}
fn build_identity() -> serde_json::Value {
    let source = |fingerprint: &str, count: &str| {
        serde_json::json!({
            "content_fingerprint": fingerprint,
            "source_files": count.parse::<usize>().expect("build source count"),
            "fingerprint_algorithm": "fnv1a64-path-and-content-v1"
        })
    };
    serde_json::json!({
        "source_identity_stage": "cargo-build",
        "ach": source(env!("ACH_BUILD_ACH_FINGERPRINT"), env!("ACH_BUILD_ACH_FILES")),
        "minibar": source(env!("ACH_BUILD_MINIBAR_FINGERPRINT"), env!("ACH_BUILD_MINIBAR_FILES"))
    })
}
fn executable_identity() -> Result<serde_json::Value, Error> {
    let bytes = fs::read(std::env::current_exe()?)?;
    Ok(serde_json::json!({
        "content_fingerprint": fingerprint(&bytes),
        "fingerprint_algorithm": "fnv1a64",
        "size_bytes": bytes.len()
    }))
}
fn json(path: &Path, value: &impl serde::Serialize) -> Result<(), Error> {
    let mut writer = BufWriter::new(fs::File::create(path)?);
    serde_json::to_writer_pretty(&mut writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}
pub fn write_artifacts(output: &Path, c: &EpisodeConfig, r: &EpisodeResult) -> Result<(), Error> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let minibar = root.parent().ok_or("missing BAR parent")?.join("minibar");
    let config = serde_json::to_vec(c)?;
    let external_hash = |p: &Option<std::path::PathBuf>| -> Result<Option<String>, Error> {
        p.as_ref()
            .map(|p| fs::read(p).map(|b| fingerprint(&b)).map_err(Into::into))
            .transpose()
    };
    let manifest = serde_json::json!({"schema_version":1,"bot":"Adaptive Command Hierarchy","bundle":"scripted-poc-v1","actor_schema":1,"executor_version":"deterministic-five-modes-v1","mechanics":"MiniBAR approximate; BAR fidelity unverified","fixture_data":if c.catalog_path.is_none(){"illustrative synthetic units, not BAR stats"}else{"explicit external catalog"},"configuration":c,"configuration_fingerprint":fingerprint(&config),"fingerprint_algorithm":"fnv1a64","catalog_fingerprint":external_hash(&c.catalog_path)?,"map_fingerprint":external_hash(&c.map_path)?,"build":build_identity(),"executable":executable_identity()?,"current_worktree":{"identity_stage":"artifact-write","ach":identity(&root)?,"minibar":identity(&minibar)?},"profiling":r.profile,"known_limits":["No learned policies or training claim","No BAR/Recoil validation","No explicit focus-fire in bounded formations; uses engine auto acquisition","Fixture ground combat only; no team coordination or special abilities","Actor completion and referee outcome can disagree"],"views":{"decisions.jsonl":"side-tagged legal actor decisions","referee.json":"authoritative evaluation, never actor input","actions.jsonl":"actual side-tagged engine orders"}});
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(output)?;
    json(&output.join("manifest.json"), &manifest)?;
    let mut writer = BufWriter::new(fs::File::create(output.join("decisions.jsonl"))?);
    for d in &r.decisions {
        serde_json::to_writer(&mut writer, d)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    let mut writer = BufWriter::new(fs::File::create(output.join("actions.jsonl"))?);
    for a in &r.actions {
        serde_json::to_writer(&mut writer, a)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    json(
        &output.join("referee.json"),
        &serde_json::json!({"view":"referee_truth","state_hashes":r.state_hashes,"outcomes":r.summary.outcomes,"jobs":r.jobs}),
    )?;
    json(&output.join("summary.json"), &r.summary)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_edits_change_runtime_identity_without_relabeling_build_sources() {
        let root = std::env::temp_dir().join(format!(
            "ach-provenance-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
        let compiled = build_identity();
        let before = identity(&root).unwrap();
        fs::write(
            root.join("src/main.rs"),
            "fn main() { println!(\"changed\"); }\n",
        )
        .unwrap();
        let after = identity(&root).unwrap();
        assert_ne!(before["content_fingerprint"], after["content_fingerprint"]);
        assert_eq!(compiled, build_identity());
        assert_eq!(compiled["source_identity_stage"], "cargo-build");
        assert_eq!(
            compiled["ach"]["source_files"],
            env!("ACH_BUILD_ACH_FILES").parse::<usize>().unwrap()
        );
        // Only this test-created temporary directory is removed.
        fs::remove_file(root.join("src/main.rs")).unwrap();
        fs::remove_dir(root.join("src")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
