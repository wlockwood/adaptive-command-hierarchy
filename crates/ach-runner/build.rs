use std::{collections::BTreeMap, env, fs, path::Path};

fn sources(root: &Path, path: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
    if !path.exists() {
        return;
    }
    // Track directories as well as files so adding/removing a source invalidates
    // the captured identity. Cargo recursively tracks directory contents.
    println!("cargo:rerun-if-changed={}", path.display());
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("read source directory") {
            let path = entry.expect("read source entry").path();
            if !["target", ".git", "node_modules"]
                .iter()
                .any(|name| path.file_name().is_some_and(|n| n == *name))
            {
                sources(root, &path, files);
            }
        }
    } else if path.extension().is_some_and(|e| {
        ["rs", "html", "js", "css"]
            .iter()
            .any(|extension| e == *extension)
    }) || path
        .file_name()
        .is_some_and(|n| n == "Cargo.toml" || n == "Cargo.lock")
    {
        files.insert(
            path.strip_prefix(root)
                .expect("source within project")
                .to_string_lossy()
                .replace('\\', "/"),
            fs::read(path).expect("read source file"),
        );
    }
}

fn capture(label: &str, root: &Path) {
    let mut files = BTreeMap::new();
    for child in ["src", "crates", "Cargo.toml", "Cargo.lock"] {
        sources(root, &root.join(child), &mut files);
    }
    assert!(!files.is_empty(), "missing {label} sources at build time");
    let mut hash = 0xcbf29ce484222325u64;
    for (name, data) in &files {
        for byte in name
            .bytes()
            .chain([0])
            .chain(data.iter().copied())
            .chain([0])
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    println!("cargo:rustc-env=ACH_BUILD_{label}_FINGERPRINT={hash:016x}");
    println!("cargo:rustc-env=ACH_BUILD_{label}_FILES={}", files.len());
}

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("manifest directory"))
        .join("../..")
        .canonicalize()
        .expect("workspace directory");
    capture("ACH", &root);
    capture(
        "MINIBAR",
        &root.parent().expect("BAR directory").join("minibar"),
    );
}
