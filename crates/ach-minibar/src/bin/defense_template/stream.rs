//! Persistent JSON-lines transport. Trials share immutable inputs, never worlds.
//! Input hashes include the exact terminating LF. Existing ledger records are
//! spent on startup, including orphaned registrations: resumption never retries.
use super::{config::Config, evaluate};
use minibar::{CompiledMap, WorldCatalog};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;

struct RegistrationGuard {
    ledger: PathBuf,
    reader: BufReader<File>,
    consumed: u64,
    maximum: u64,
}

impl RegistrationGuard {
    fn open(ledger: &Path) -> Result<Self, String> {
        let contract: Value = serde_json::from_slice(
            &std::fs::read(ledger.with_extension("contract.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let maximum = contract["max_calls"]
            .as_u64()
            .filter(|n| (1..=100_000).contains(n))
            .ok_or("finite max_calls required")?;
        if contract["schema_version"] != 1 {
            return Err("unknown run contract schema".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(ledger)
            .map_err(|e| e.to_string())?;
        let mut guard = Self {
            ledger: ledger.to_path_buf(),
            reader: BufReader::new(file),
            consumed: 0,
            maximum,
        };
        // Exactly one startup scan. Pending records from an earlier worker are
        // abandoned rather than retried; claims prevent replay after any crash.
        let mut line = Vec::new();
        loop {
            line.clear();
            if guard
                .reader
                .read_until(b'\n', &mut line)
                .map_err(|e| e.to_string())?
                == 0
            {
                break;
            }
            guard.consumed += 1;
            if guard.consumed > maximum {
                return Err("native ledger exceeds finite contract".into());
            }
            if !guard.claim_path().exists() {
                // Old failed registrations may themselves contain invalid JSON
                // or sequence metadata. They are still spent attempts and must
                // not permanently poison a resumed worker.
                let orphan = serde_json::to_vec(&serde_json::json!({
                    "call":guard.consumed,"status":"abandoned_before_stream_start",
                    "registration_line":String::from_utf8_lossy(&line),
                }))
                .map_err(|e| e.to_string())?;
                guard.claim(&orphan)?;
            }
        }
        Ok(guard)
    }

    fn claim_path(&self) -> PathBuf {
        self.ledger
            .with_extension(format!("execution-{}.json", self.consumed))
    }

    fn claim(&self, registration: &[u8]) -> Result<(), String> {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(self.claim_path())
            .map_err(|e| format!("native call already consumed or claim unavailable: {e}"))?;
        file.write_all(registration).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())
    }

    fn validate_sequence(&self, record: &Value) -> Result<(), String> {
        if record["call"].as_u64() != Some(self.consumed)
            || record["recorded_before_execution"] != true
        {
            return Err("invalid native ledger sequence".into());
        }
        Ok(())
    }

    fn consume(
        &mut self,
        bytes: &[u8],
        case_id: Option<&str>,
        ticks: Option<u64>,
    ) -> Result<u64, String> {
        if self.consumed >= self.maximum {
            return Err("native call budget exhausted".into());
        }
        let mut line = Vec::new();
        if self
            .reader
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("missing native registration".into());
        }
        self.consumed += 1;
        // Claim even invalid requests and registrations. A failed attempt cannot
        // be repaired and retried in the same finite slot.
        self.claim(&line)?;
        let record: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
        self.validate_sequence(&record)?;
        if record["input_fnv1a64"].as_str() != Some(super::fnv(bytes).as_str())
            || record["case_id"].as_str() != case_id
            || record["max_ticks"].as_u64() != ticks
            || case_id.is_none()
            || ticks.is_none()
        {
            return Err("request differs from preregistered input".into());
        }
        Ok(self.consumed)
    }
}

#[derive(Default)]
struct InputCache {
    maps: BTreeMap<PathBuf, Arc<CompiledMap>>,
    catalogs: BTreeMap<(PathBuf, Option<u32>), Arc<WorldCatalog>>,
}

impl InputCache {
    fn evaluate(&mut self, config: &Config) -> Result<evaluate::Report, String> {
        config.validate()?;
        if !config.map_path.is_absolute() || !config.catalog_path.is_absolute() {
            return Err("stream requests require absolute frozen map and catalog paths".into());
        }
        let map = if let Some(map) = self.maps.get(&config.map_path) {
            Arc::clone(map)
        } else {
            let (map, _) = CompiledMap::load_path(&config.map_path, Default::default())
                .map_err(|e| e.to_string())?;
            let map = Arc::new(map);
            self.maps.insert(config.map_path.clone(), Arc::clone(&map));
            map
        };
        evaluate::validate_radius(config, &map)?;
        let radius = map
            .provenance
            .extractor_radius
            .or(config.extractor_radius)
            .map(f32::to_bits);
        let key = (config.catalog_path.clone(), radius);
        let catalog = if let Some(catalog) = self.catalogs.get(&key) {
            Arc::clone(catalog)
        } else {
            let catalog = evaluate::load_catalog_for_map(config, &map)?;
            self.catalogs.insert(key, Arc::clone(&catalog));
            catalog
        };
        evaluate::evaluate_loaded(config, map, catalog)
    }
}

#[derive(Serialize)]
struct Reply {
    ok: bool,
    call: Option<u64>,
    case_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<evaluate::Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn process_line(bytes: &[u8], guard: &mut RegistrationGuard, cache: &mut InputCache) -> Reply {
    let metadata = serde_json::from_slice::<Value>(bytes).ok();
    let case_id = metadata
        .as_ref()
        .and_then(|m| m["case_id"].as_str())
        .map(str::to_owned);
    let ticks = metadata.as_ref().and_then(|m| m["max_ticks"].as_u64());
    let before = guard.consumed;
    let result = guard
        .consume(bytes, case_id.as_deref(), ticks)
        .and_then(|_| {
            if bytes.len() > MAX_REQUEST_BYTES {
                return Err("request exceeds 32 MiB".into());
            }
            if !bytes.ends_with(b"\n") {
                return Err("stream requests must end with LF".into());
            }
            let config: Config = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
            cache.evaluate(&config)
        });
    let call = (guard.consumed > before).then_some(guard.consumed);
    match result {
        Ok(result) => Reply {
            ok: true,
            call,
            case_id,
            result: Some(result),
            error: None,
        },
        Err(error) => Reply {
            ok: false,
            call,
            case_id,
            result: None,
            error: Some(error),
        },
    }
}

pub fn run(ledger: &Path) -> Result<(), String> {
    let mut guard = RegistrationGuard::open(ledger)?;
    let mut cache = InputCache::default();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    serde_json::to_writer(
        &mut output,
        &serde_json::json!({
            "ok":true,"ready":true,"consumed":guard.consumed,"max_calls":guard.maximum,
        }),
    )
    .map_err(|e| e.to_string())?;
    writeln!(output).map_err(|e| e.to_string())?;
    output.flush().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if input
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?
            == 0
        {
            break;
        }
        let reply = process_line(&bytes, &mut guard, &mut cache);
        serde_json::to_writer(&mut output, &reply).map_err(|e| e.to_string())?;
        writeln!(output).map_err(|e| e.to_string())?;
        output.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct Fixture {
        directory: PathBuf,
        ledger: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            static NEXT_FIXTURE: AtomicU32 = AtomicU32::new(0);
            let directory = std::env::temp_dir().join(format!(
                "ach-stream-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&directory).unwrap();
            let ledger = directory.join("ledger.jsonl");
            std::fs::write(
                ledger.with_extension("contract.json"),
                br#"{"schema_version":1,"max_calls":4}"#,
            )
            .unwrap();
            std::fs::write(&ledger, b"").unwrap();
            Self { directory, ledger }
        }

        fn register(&self, call: u64, bytes: &[u8]) {
            let record = serde_json::json!({"call":call,"case_id":"test","max_ticks":30,
                "input_fnv1a64":super::super::fnv(bytes),"recorded_before_execution":true});
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&self.ledger)
                .unwrap();
            writeln!(file, "{record}").unwrap();
            file.sync_all().unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            for entry in std::fs::read_dir(&self.directory).unwrap() {
                std::fs::remove_file(entry.unwrap().path()).unwrap();
            }
            std::fs::remove_dir(&self.directory).unwrap();
        }
    }

    #[test]
    fn fresh_guard_consumes_one_registration_and_binds_exact_lf_bytes() {
        let fixture = Fixture::new();
        let mut guard = RegistrationGuard::open(&fixture.ledger).unwrap();
        let bytes = b"{\"case_id\":\"test\",\"max_ticks\":30}\n";
        fixture.register(1, bytes);
        assert_eq!(guard.consume(bytes, Some("test"), Some(30)).unwrap(), 1);
        assert!(fixture.ledger.with_extension("execution-1.json").exists());
        fixture.register(2, bytes);
        assert!(
            guard
                .consume(&bytes[..bytes.len() - 1], Some("test"), Some(30))
                .is_err()
        );
        assert!(fixture.ledger.with_extension("execution-2.json").exists());
        fixture.register(3, bytes);
        assert_eq!(guard.consume(bytes, Some("test"), Some(30)).unwrap(), 3);
    }

    #[test]
    fn resumed_guard_spends_existing_claimed_and_orphaned_slots() {
        let fixture = Fixture::new();
        let bytes = b"{}\n";
        fixture.register(1, bytes);
        std::fs::write(fixture.ledger.with_extension("execution-1.json"), b"{}").unwrap();
        fixture.register(2, bytes);
        let mut guard = RegistrationGuard::open(&fixture.ledger).unwrap();
        assert_eq!(guard.consumed, 2);
        assert!(fixture.ledger.with_extension("execution-2.json").exists());
        fixture.register(3, bytes);
        assert_eq!(guard.consume(bytes, Some("test"), Some(30)).unwrap(), 3);
    }

    #[test]
    fn sequence_errors_are_claimed_and_later_correct_trials_can_continue() {
        let fixture = Fixture::new();
        let mut guard = RegistrationGuard::open(&fixture.ledger).unwrap();
        fixture.register(99, b"{}\n");
        assert!(guard.consume(b"{}\n", Some("test"), Some(30)).is_err());
        assert!(fixture.ledger.with_extension("execution-1.json").exists());
        fixture.register(2, b"{}\n");
        assert_eq!(guard.consume(b"{}\n", Some("test"), Some(30)).unwrap(), 2);
    }

    #[test]
    fn resumption_after_a_consumed_sequence_error_does_not_block_new_work() {
        let fixture = Fixture::new();
        let mut guard = RegistrationGuard::open(&fixture.ledger).unwrap();
        fixture.register(99, b"{}\n");
        assert!(guard.consume(b"{}\n", Some("test"), Some(30)).is_err());
        drop(guard);
        let mut guard = RegistrationGuard::open(&fixture.ledger).unwrap();
        fixture.register(2, b"{}\n");
        assert_eq!(guard.consume(b"{}\n", Some("test"), Some(30)).unwrap(), 2);
    }

    #[test]
    fn invalid_configs_consume_attempts_and_allow_the_following_line() {
        let fixture = Fixture::new();
        let mut guard = RegistrationGuard::open(&fixture.ledger).unwrap();
        let mut cache = InputCache::default();
        let bytes = b"{\"case_id\":\"test\",\"max_ticks\":30}\n";
        for call in 1..=2 {
            fixture.register(call, bytes);
            let reply = process_line(bytes, &mut guard, &mut cache);
            assert!(!reply.ok);
            assert_eq!(reply.call, Some(call));
            assert_eq!(reply.case_id.as_deref(), Some("test"));
            assert!(reply.error.unwrap().contains("missing field"));
        }
        assert!(cache.maps.is_empty());
    }
}
