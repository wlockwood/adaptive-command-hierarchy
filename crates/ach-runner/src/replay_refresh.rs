//! Refresh a recorded presentation without constructing or stepping a World.
use serde_json::Value;
use std::{fs, io::Write, path::Path};
type Error = Box<dyn std::error::Error>;

fn recorded_value(input: &str) -> Result<Value, Error> {
    let json = if input.trim_start().starts_with('{') {
        input
    } else {
        let start = input
            .find("<script id=\"ach-data\"")
            .ok_or("HTML has no embedded ACH recording")?;
        let body = start
            + input[start..]
                .find('>')
                .ok_or("incomplete recording script tag")?
            + 1;
        let end = body
            + input[body..]
                .find("</script>")
                .ok_or("incomplete embedded recording")?;
        &input[body..end]
    };
    let value: Value = serde_json::from_str(json)?;
    if value["schema_version"] != 1
        || !value["frames"].is_array()
        || !value["name"].is_string()
        || !value["final_tick"].is_u64()
    {
        return Err("not a supported ACH replay payload".into());
    }
    Ok(value)
}

pub(crate) fn refresh(source: &Path, output: &Path) -> Result<(), Error> {
    let receipt_path = output.with_extension("presentation.json");
    if output.exists() || receipt_path.exists() {
        return Err("refresh output and presentation receipt must be new files".into());
    }
    let original = fs::read_to_string(source)?;
    let mut payload = recorded_value(&original)?;
    crate::viewer_payload::stringify_identifiers(&mut payload);
    let html = crate::viewer_payload::html(&payload)?;
    let hash = original
        .as_bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    let receipt = serde_json::json!({"schema_version":1,"source":fs::canonicalize(source)?,"source_identity":format!("fnv1a64:{hash:016x}"),"native_calls":0,"method":"refresh recorded payload with current offline viewer","original_unchanged":true});
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?
        .write_all(html.as_bytes())?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(receipt_path)?
        .write_all(&serde_json::to_vec_pretty(&receipt)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    #[test]
    fn reads_recorded_json_or_html_without_executing_old_scripts() {
        let value = serde_json::json!({"schema_version":1,"name":"unit review","final_tick":10,"frames":[]});
        let raw = serde_json::to_string(&value).unwrap();
        assert_eq!(recorded_value(&raw).unwrap(), value);
        let old = format!(
            "<script>throw Error('old page code');</script><script id=\"ach-data\" type=\"application/json\">{raw}</script>"
        );
        assert_eq!(recorded_value(&old).unwrap(), value);
        assert!(recorded_value("<html>no recording</html>").is_err());
        assert!(recorded_value(r#"{"schema_version":2,"frames":[]}"#).is_err());
    }
    #[test]
    fn refresh_preserves_source_and_refuses_overwriting_any_artifact() {
        let dir = std::env::temp_dir().join(format!(
            "ach-refresh-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let source = dir.join("source.html");
        let output = dir.join("new.html");
        let original = r#"<script id="ach-data" type="application/json">{"schema_version":1,"name":"source","seed":1,"final_tick":0,"frames":[],"definition":"armflea"}</script>"#;
        std::fs::write(&source, original).unwrap();
        refresh(&source, &output).unwrap();
        assert_eq!(std::fs::read_to_string(&source).unwrap(), original);
        let rendered = std::fs::read_to_string(&output).unwrap();
        assert!(rendered.contains("Middle-drag to pan"));
        assert!(rendered.contains("bot_t1_flea.png"));
        let receipt: serde_json::Value = serde_json::from_slice(
            &std::fs::read(output.with_extension("presentation.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(receipt["native_calls"], 0);
        assert!(
            receipt["source_identity"]
                .as_str()
                .unwrap()
                .starts_with("fnv1a64:")
        );
        assert!(refresh(&source, &output).is_err());
        assert!(refresh(&source, &source).is_err());
        assert_eq!(std::fs::read_to_string(&source).unwrap(), original);
        assert_eq!(std::fs::read_to_string(&output).unwrap(), rendered);
        for file in [source, output, dir.join("new.presentation.json")] {
            std::fs::remove_file(file).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
