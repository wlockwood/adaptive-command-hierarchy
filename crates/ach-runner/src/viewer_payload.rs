//! Shared identifier and safe offline viewer serialization.
use serde_json::Value;
use std::collections::BTreeSet;
type Error = Box<dyn std::error::Error>;

pub(crate) fn stringify_identifiers(value: &mut Value) {
    match value {
        Value::Object(object) => {
            let transfer = object.contains_key("old_epoch")
                && object.contains_key("new_epoch")
                && object.contains_key("unit");
            if transfer {
                for key in ["from", "to"] {
                    if let Some(value) = object.get_mut(key)
                        && let Some(id) = value.as_u64()
                    {
                        *value = Value::String(id.to_string());
                    }
                }
            }
            for (key, value) in object {
                // Tier names include `unit`, `squad` and `platoon`, but their
                // summary values count updates rather than identify entities.
                if key == "tiers" {
                    continue;
                }
                if [
                    "id",
                    "project",
                    "frame",
                    "unit",
                    "victim",
                    "factory",
                    "builder",
                    "owner",
                    "old_owner",
                    "new_owner",
                    "scout_owner",
                    "seed",
                    "proposal",
                    "squad",
                    "job",
                    "request",
                    "offer",
                    "authorization",
                    "reservation",
                    "parent",
                    "recipient",
                    "target",
                    "platoon",
                    "pre_step_platoon",
                    "expected_owner",
                    "orphan",
                    "protected_target",
                ]
                .contains(&key.as_str())
                    && value.is_u64()
                {
                    *value = Value::String(value.as_u64().expect("unsigned integer").to_string());
                } else {
                    // Identifier lists coexist with arrays of full unit DTOs.
                    // Convert scalar members only, then recurse into objects.
                    if ["units", "delivered", "destroyed_units"].contains(&key.as_str())
                        && let Some(items) = value.as_array_mut()
                    {
                        for item in items {
                            if let Some(identifier) = item.as_u64() {
                                *item = Value::String(identifier.to_string());
                            }
                        }
                    }
                    stringify_identifiers(value);
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(stringify_identifiers),
        _ => {}
    }
}

fn icon_payload(value: &Value) -> Result<Value, Error> {
    fn collect(value: &Value, names: &mut BTreeSet<String>) {
        match value {
            Value::Object(fields) => {
                for (key, child) in fields {
                    if matches!(key.as_str(), "definition" | "identity")
                        && let Some(name) = child.as_str() {
                            names.insert(name.to_owned());
                        }
                    collect(child, names);
                }
            }
            Value::Array(items) => {
                for item in items {
                    collect(item, names);
                }
            }
            _ => {}
        }
    }
    let bundle: Value = serde_json::from_str(include_str!("../viewer/bar-icons.json"))?;
    let mut names = BTreeSet::new();
    collect(value, &mut names);
    let mut units = serde_json::Map::new();
    let mut icons = serde_json::Map::new();
    for name in names {
        if let Some(unit) = bundle["units"].get(&name) {
            if let Some(asset) = unit["asset"].as_str()
                && let Some(icon) = bundle["icons"].get(asset) {
                    icons.insert(asset.into(), icon.clone());
                }
            units.insert(name, unit.clone());
        }
    }
    Ok(
        serde_json::json!({"schema_version":1,"provenance":bundle["provenance"],"units":units,"icons":icons}),
    )
}

fn safe_json(value: &Value) -> Result<String, Error> {
    Ok(serde_json::to_string(value)?
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029"))
}

pub(crate) fn html(value: &Value) -> Result<String, Error> {
    // Raw-text script elements recognize </script> even with application/json.
    // Escaping every '<' also prevents HTML comment/parser state transitions.
    let data = safe_json(value)?;
    let icon_data = safe_json(&icon_payload(value)?)?;
    let page_app = if value.get("opening").is_some() {
        format!(
            "{}\n{}",
            include_str!("../viewer/opening.js"),
            include_str!("../viewer/app.js")
        )
    } else {
        include_str!("../viewer/app.js").to_owned()
    };
    let app = format!(
        "{}\n{}\n{}\n{}\n{}",
        include_str!("../viewer/viewport.js"),
        include_str!("../viewer/icons.js"),
        include_str!("../viewer/annotations.js"),
        include_str!("../viewer/explanations.js"),
        page_app
    );
    let mut template = include_str!("../viewer/index.html").to_owned();
    for (token, source) in [
        ("/*__ACH_STYLE__*/", include_str!("../viewer/style.css")),
        ("/*__ACH_MODEL__*/", include_str!("../viewer/model.js")),
        ("/*__ACH_APP__*/", app.as_str()),
    ] {
        if template.matches(token).count() != 1 {
            return Err(format!("invalid inspector template: expected one {token}").into());
        }
        template = template.replacen(token, source, 1);
    }
    if template.matches("__ACH_ICON_DATA__").count() != 1 {
        return Err("invalid icon-data template placeholder".into());
    }
    template = template.replacen("__ACH_ICON_DATA__", &icon_data, 1);
    if template.matches("__ACH_DATA__").count() != 1 {
        return Err("invalid inspector template: expected one __ACH_DATA__".into());
    }
    Ok(template.replacen("__ACH_DATA__", &data, 1))
}

#[cfg(test)]
mod viewport_icon_tests {
    use super::*;
    #[test]
    fn embeds_only_source_icons_referenced_by_recorded_definitions() {
        let scene = serde_json::json!({"frames":[{"units":[{"definition":"armflea"},{"definition":"synthetic-role-name"}]}],"contacts":[{"identity":"armwar"}]});
        let icons = icon_payload(&scene).unwrap();
        assert_eq!(icons["units"]["armflea"]["asset"], "bot_t1_flea.png");
        assert_eq!(icons["units"]["armwar"]["asset"], "armwar_1.15.png");
        assert!(icons["units"].get("synthetic-role-name").is_none());
        assert!(icons["units"].get("armcom").is_none());
        assert_eq!(icons["icons"].as_object().unwrap().len(), 2);
        assert!(
            icons["icons"]["bot_t1_flea.png"]["data_url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
        assert!(icons["provenance"].is_object());
    }
    #[test]
    fn standalone_html_includes_camera_icons_and_safe_json_without_network_dependencies() {
        let value = serde_json::json!({"name":"</script><script>bad()</script>","frames":[],"definition":"armart"});
        let rendered = html(&value).unwrap();
        assert!(rendered.contains("id=\"ach-icon-data\""));
        assert!(rendered.contains("ACHViewport"));
        assert!(rendered.contains("id=\"annotation-panel\""));
        let annotations = rendered.find("root.ACHAnnotations = api").unwrap();
        let explanations = rendered.find("root.ACHExplanations = api").unwrap();
        let app = rendered.find("globalThis.ACHInspector =").unwrap();
        assert!(annotations < app && explanations < app);
        assert!(rendered.contains("Middle-drag to pan"));
        assert!(rendered.contains("vehicle_arty.png"));
        assert!(!rendered.contains("<script>bad()</script>"));
        assert!(!rendered.contains("__ACH_ICON_DATA__"));
        assert!(!rendered.contains("__ACH_DATA__"));
    }
}
