use crate::{AdapterError, err};
use std::{io::Write, sync::Mutex};
static QUALIFICATION: Mutex<()> = Mutex::new(());

/// A separate finite qualification contract. Its adjacent ledger never uses
/// the frozen ACH-1104 budget; editing a registered contract is rejected.
#[derive(serde::Deserialize)]
pub struct QualificationManifest {
    pub schema_version: u64,
    pub max_calls: u64,
    pub max_captures: u64,
    pub expectations: Vec<String>,
}

fn manifest_identity(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{hash:016x}")
}

pub fn register_manifest_call(
    manifest_path: &std::path::Path,
    stage: &str,
    case: &str,
    max_ticks: u64,
    capture: bool,
) -> Result<u64, AdapterError> {
    let _guard = QUALIFICATION.lock().map_err(err)?;
    if !["A", "B", "C", "D"].contains(&stage) || case.trim().is_empty() || max_ticks == 0 {
        return Err(err(
            "qualification needs stage, case and a finite positive horizon",
        ));
    }
    // Resolve before deriving siblings so equivalent relative paths share a lock.
    let manifest_path = std::fs::canonicalize(manifest_path).map_err(err)?;
    let lock = manifest_path.with_extension("lock");
    let _file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&lock)
        .map_err(|e| {
            err(format!(
                "qualification registration already locked or unavailable: {e}"
            ))
        })?;
    struct Unlock(std::path::PathBuf);
    impl Drop for Unlock {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _unlock = Unlock(lock);
    let bytes = std::fs::read(&manifest_path).map_err(err)?;
    let manifest: QualificationManifest = serde_json::from_slice(&bytes).map_err(err)?;
    let limits = match manifest.schema_version {
        1 => Some((12, 3)),
        2 => Some((24, 4)),
        _ => None,
    };
    if limits.is_none_or(|(calls, captures)| {
        !(1..=calls).contains(&manifest.max_calls) || manifest.max_captures > captures
    }) || manifest.expectations.is_empty()
        || manifest.expectations.iter().any(|s| s.trim().is_empty())
    {
        return Err(err(
            "manifest requires schema1 (1..12 calls, 0..3 captures) or schema2 (1..24 calls, 0..4 captures), with nonempty expectations",
        ));
    }
    let identity = manifest_identity(&bytes);
    let ledger = manifest_path.with_extension("ledger.jsonl");
    let previous = match std::fs::read_to_string(&ledger) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(err(e)),
    };
    let calls: Vec<serde_json::Value> = previous
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .map_err(err)?;
    for (index, call) in calls.iter().enumerate() {
        if call["call"].as_u64() != Some(index as u64 + 1)
            || call["qualification_identity"].as_str() != Some(identity.as_str())
            || call["recorded_before_execution"] != true
            || call["full_capture"].as_bool().is_none()
        {
            return Err(err(
                "qualification ledger is malformed or manifest changed after registration",
            ));
        }
    }
    if calls.len() as u64 >= manifest.max_calls {
        return Err(err("manifest qualification call budget exhausted"));
    }
    if capture
        && calls.iter().filter(|c| c["full_capture"] == true).count() as u64
            >= manifest.max_captures
    {
        return Err(err("manifest qualification capture budget exhausted"));
    }
    let count = calls.len() as u64 + 1;
    let mut output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ledger)
        .map_err(err)?;
    writeln!(output,"{}",serde_json::json!({"call":count,"stage":stage,"case":case,"max_ticks":max_ticks,"expectations":manifest.expectations,"full_capture":capture,"qualification_manifest":manifest_path,"qualification_identity":identity,"recorded_before_execution":true})).map_err(err)?;
    output.sync_all().map_err(err)?;
    Ok(count)
}


/// Register before stepping; failed and aborted calls remain in the finite budget.
pub fn register_native_call(
    stage: &str,
    case: &str,
    max_ticks: u64,
    expected: &str,
) -> Result<u64, AdapterError> {
    register(stage, case, max_ticks, expected, false)
}
pub fn register_native_capture(
    stage: &str,
    case: &str,
    max_ticks: u64,
    expected: &str,
) -> Result<u64, AdapterError> {
    register(stage, case, max_ticks, expected, true)
}
fn register(
    stage: &str,
    case: &str,
    max_ticks: u64,
    expected: &str,
    capture: bool,
) -> Result<u64, AdapterError> {
    let _guard = QUALIFICATION.lock().map_err(err)?;
    if !["A", "B", "C", "D"].contains(&stage) || case.is_empty() || expected.is_empty() {
        return Err(err(
            "qualification needs stage, case and preregistered checks",
        ));
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runs/ach-1104");
    std::fs::create_dir_all(&root).map_err(err)?;
    let lock = root.join("qualification.lock");
    let _file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&lock)
        .map_err(|e| {
            err(format!(
                "qualification registration already locked or unavailable: {e}"
            ))
        })?;
    struct Unlock(std::path::PathBuf);
    impl Drop for Unlock {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _unlock = Unlock(lock);
    let path = root.join("qualification.jsonl");
    let previous = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(err(e)),
    };
    let calls: Vec<_> = previous
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<_, _>>()
        .map_err(err)?;
    if calls.len() >= 48 {
        return Err(err("48-call opening qualification budget exhausted"));
    }
    if capture && calls.iter().filter(|c| c["full_capture"] == true).count() >= 6 {
        return Err(err("six-capture opening qualification budget exhausted"));
    }
    let count = calls.len() as u64 + 1;
    let mut output = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(err)?;
    writeln!(output,"{}",serde_json::json!({"call":count,"stage":stage,"case":case,"max_ticks":max_ticks,"expected":expected,"full_capture":capture,"recorded_before_execution":true})).map_err(err)?;
    output.sync_all().map_err(err)?;
    Ok(count)
}

#[cfg(test)]
mod manifest_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "ach-manifest-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn manifest(&self, calls: u64, captures: u64) -> std::path::PathBuf {
            let path = self.0.join("qualification-manifest.json");
            std::fs::write(&path, serde_json::to_vec(&serde_json::json!({"schema_version":1,"max_calls":calls,"max_captures":captures,"expectations":["real utility work"]})).unwrap()).unwrap();
            path
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn manifest_budget_is_append_only_and_capture_limited() {
        let fixture = Fixture::new();
        let path = fixture.manifest(2, 1);
        assert_eq!(
            register_manifest_call(&path, "A", "first", 30, true).unwrap(),
            1
        );
        assert!(register_manifest_call(&path, "A", "extra capture", 30, true).is_err());
        assert_eq!(
            register_manifest_call(&path, "B", "second", 60, false).unwrap(),
            2
        );
        assert!(register_manifest_call(&path, "A", "exhausted", 30, false).is_err());
        let rows = std::fs::read_to_string(path.with_extension("ledger.jsonl")).unwrap();
        assert_eq!(rows.lines().count(), 2);
    }
    #[test]
    fn manifest_refuses_changed_contract_corruption_and_lock() {
        let fixture = Fixture::new();
        let path = fixture.manifest(2, 1);
        register_manifest_call(&path, "A", "first", 30, false).unwrap();
        fixture.manifest(3, 1);
        assert!(register_manifest_call(&path, "A", "changed", 30, false).is_err());
        fixture.manifest(2, 1);
        std::fs::write(path.with_extension("lock"), b"held").unwrap();
        assert!(register_manifest_call(&path, "A", "locked", 30, false).is_err());
        std::fs::remove_file(path.with_extension("lock")).unwrap();
        std::fs::write(path.with_extension("ledger.jsonl"), b"broken\n").unwrap();
        assert!(register_manifest_call(&path, "A", "broken", 30, false).is_err());
    }
    #[test]
    fn schema_two_explicit_large_milestone_keeps_legacy_caps_and_its_own_budget() {
        let fixture = Fixture::new();
        let path = fixture.manifest(18, 4);
        assert!(register_manifest_call(&path, "A", "legacy oversize", 30, false).is_err());
        std::fs::write(&path,br#"{"schema_version":2,"max_calls":18,"max_captures":4,"expectations":["ten synthetic native worlds and six paired commander matches; two reserved calls"]}"#).unwrap();
        assert_eq!(
            register_manifest_call(&path, "A", "larger prospective milestone", 30, false).unwrap(),
            1
        );
    }
    #[test]
    fn manifest_refuses_invalid_caps_and_empty_expectations() {
        let fixture = Fixture::new();
        for (calls, captures) in [(0, 0), (13, 0), (1, 4)] {
            assert!(
                register_manifest_call(
                    &fixture.manifest(calls, captures),
                    "A",
                    "invalid",
                    30,
                    false
                )
                .is_err()
            );
        }
        let path = fixture.manifest(1, 0);
        std::fs::write(
            &path,
            b"{\"schema_version\":1,\"max_calls\":1,\"max_captures\":0,\"expectations\":[]}",
        )
        .unwrap();
        assert!(register_manifest_call(&path, "A", "empty", 30, false).is_err());
        assert!(!path.with_extension("ledger.jsonl").exists());
    }
}
