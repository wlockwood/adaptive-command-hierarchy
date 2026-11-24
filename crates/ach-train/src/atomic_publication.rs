//! Atomic single-writer publication with bounded Windows reader-lock recovery.

use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|x| x.to_str()).unwrap_or("json")
    ));
    fs::write(&temp, bytes).map_err(|error| error.to_string())?;
    replace(&temp, path, Duration::from_secs(10)).map_err(|error| error.to_string())
}

fn replace(temp: &Path, path: &Path, limit: Duration) -> io::Result<()> {
    let started = Instant::now();
    let mut delay = Duration::from_millis(25);
    loop {
        match fs::rename(temp, path) {
            Ok(()) => return Ok(()),
            Err(error) => {
                let retryable = cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33));
                if !retryable || started.elapsed() >= limit {
                    return Err(error);
                }
                std::thread::sleep(delay.min(limit.saturating_sub(started.elapsed())));
                delay = (delay * 2).min(Duration::from_millis(500));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn replaces_complete_payload_and_leaves_no_temporary() {
        let root = std::env::temp_dir().join(format!(
            "ach-publish-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("checkpoint.json");
        fs::write(&path, b"before").unwrap();
        write(&path, b"after").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"after");
        assert!(!path.with_extension("json.tmp").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn waits_for_real_windows_reader_lock() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!(
            "ach-publish-lock-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("checkpoint.json");
        fs::write(&path, b"before").unwrap();
        let reader = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(reader);
        });
        write(&path, b"after").unwrap();
        release.join().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"after");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unrelated_error_preserves_previous_destination() {
        let root = std::env::temp_dir().join(format!(
            "ach-publish-error-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let source = root.join("missing.tmp");
        let target = root.join("checkpoint.json");
        fs::write(&target, b"before").unwrap();
        assert!(replace(&source, &target, std::time::Duration::from_millis(10)).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"before");
        fs::remove_dir_all(root).unwrap();
    }
}
