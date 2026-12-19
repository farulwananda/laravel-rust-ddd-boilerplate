//! Keeps the module boundaries that the folder layout only suggests.

use std::fs;
use std::path::{Path, PathBuf};

const SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// Every `.rs` file under `dir`, with its path relative to `src`.
fn sources(dir: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    collect(&Path::new(SRC).join(dir), &mut found);

    found
        .into_iter()
        .map(|path| {
            let relative = path.strip_prefix(SRC).unwrap().to_string_lossy().replace('\\', "/");
            (relative, fs::read_to_string(&path).unwrap())
        })
        .collect()
}

fn collect(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// The paths a file names under `crate::`, such as `modules::order::domain::Order`.
fn crate_paths(source: &str) -> Vec<Vec<String>> {
    source
        .match_indices("crate::")
        .map(|(start, _)| {
            source[start + "crate::".len()..]
                .split("::")
                .map(|segment| {
                    segment
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect::<String>()
                })
                .take_while(|segment| !segment.is_empty())
                .collect()
        })
        .collect()
}

/// The submodules of a module, such as `domain` and `client` for `order`.
fn submodules(module: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(Path::new(SRC).join("modules").join(module)) else {
        return Vec::new();
    };

    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| !path.ends_with("mod.rs"))
        .filter_map(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .collect()
}

#[test]
fn shared_code_does_not_depend_on_modules() {
    for (file, source) in sources("shared") {
        for path in crate_paths(&source) {
            assert!(
                path.first().is_some_and(|first| first == "shared"),
                "{file} names crate::{}; shared code may name only crate::shared",
                path.join("::")
            );
        }
    }
}

#[test]
fn modules_talk_only_through_each_others_root() {
    for (file, source) in sources("modules") {
        let module = file.split('/').nth(1).unwrap().trim_end_matches(".rs").to_owned();
        let is_root = file == format!("modules/{module}/mod.rs");

        assert!(
            !source.contains("super::super"),
            "{file} reaches out of its module with super::super; name crate::modules::<module> instead"
        );

        for path in crate_paths(&source) {
            let named = path.join("::");
            match path.first().map(String::as_str) {
                Some("shared") => {}
                Some("modules") => {
                    let Some(other) = path.get(1) else { continue };
                    let inner = path.get(2);
                    if other != &module && inner.is_some_and(|inner| submodules(other).contains(inner)) {
                        panic!("{file} names crate::{named}; use the {other} module's root instead");
                    }
                    if is_root && (other != &module || inner.is_some_and(|inner| inner != "domain")) {
                        panic!("{file} names crate::{named}; a module's root may use only its own domain");
                    }
                }
                _ => panic!("{file} names crate::{named}; modules may name only crate::shared and crate::modules"),
            }
        }
    }
}
