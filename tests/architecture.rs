//! Keeps the module boundaries that the folder layout only suggests.

use std::collections::{BTreeMap, BTreeSet};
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

/// Calls between modules run one way, so any module can move to its own service (in any language) without a cycle:
/// a module calls the roots of the modules it depends on and hears back only through their messages (types that
/// implement `Message`, which may go against the arrow). The one exception is each module's `PERMISSION*`
/// constants, which Auth reads to build the role table.
#[test]
fn calls_between_modules_have_no_cycle() {
    let modules = modules();
    let messages = messages();
    let mut calls: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (file, source) in sources("modules") {
        let module = module_of(&file);
        for (other, item) in references(&source, &modules) {
            if other != module && !item.starts_with("PERMISSION") && !messages.contains(&item) {
                calls.entry(module.clone()).or_default().insert(other);
            }
        }
    }

    for module in &modules {
        if let Some(cycle) = cycle_from(module, &calls, &mut vec![module.clone()]) {
            panic!("modules call each other in a cycle: {}", cycle.join(" -> "));
        }
    }
}

#[test]
fn modules_never_name_another_modules_submodules() {
    let modules = modules();
    for (file, source) in sources("modules") {
        let module = module_of(&file);
        for (other, item) in references(&source, &modules) {
            assert!(
                other == module || !submodules(&other).contains(&item),
                "{file} names {other}::{item}; use the {other} module's root instead"
            );
        }
    }
}

/// What crosses a module boundary is plain data another language can speak: a root's public items (functions,
/// fields, re-exports, messages) never name a model.
#[test]
fn module_roots_hold_only_plain_data() {
    let models = models();
    for module in modules() {
        for (file, source) in roots(&module) {
            for item in public_items(&source) {
                for model in &models {
                    assert!(
                        !names_word(&item, model),
                        "{file} shows the model {model} in `{item}`; cross the boundary with plain data"
                    );
                }
            }
        }
    }
}

fn modules() -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(Path::new(SRC).join("modules"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();

    found
}

fn module_of(file: &str) -> String {
    file.split('/').nth(1).unwrap().trim_end_matches(".rs").to_owned()
}

/// What a file names in a module, as (module, item): `order::OrderPaid`, the items of
/// `crate::modules::order::{self, OrderExpired}`, and `auth::find_customer` after `use crate::modules::{auth, ..}`.
fn references(source: &str, modules: &[String]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for module in modules {
        let prefix = format!("{module}::");
        for (start, _) in source.match_indices(&prefix) {
            if source[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            let rest = &source[start + prefix.len()..];
            let items: Vec<&str> = match rest.strip_prefix('{') {
                Some(group) => group[..group.find('}').unwrap_or(group.len())].split(',').collect(),
                None => vec![rest],
            };
            for item in items {
                let ident = identifier(item.trim_start());
                if !ident.is_empty() && ident != "self" {
                    found.push((module.clone(), ident));
                }
            }
        }
    }

    found
}

fn identifier(text: &str) -> String {
    text.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

fn cycle_from(module: &str, calls: &BTreeMap<String, BTreeSet<String>>, path: &mut Vec<String>) -> Option<Vec<String>> {
    for next in calls.get(module).into_iter().flatten() {
        if path.contains(next) {
            return Some([path.as_slice(), std::slice::from_ref(next)].concat());
        }
        path.push(next.clone());
        if let Some(cycle) = cycle_from(next, calls, path) {
            return Some(cycle);
        }
        path.pop();
    }

    None
}

/// A module's root files: `mod.rs` and the files it declares privately, such as `catalog/stock.rs`.
fn roots(module: &str) -> Vec<(String, String)> {
    let dir = Path::new(SRC).join("modules").join(module);
    let root = fs::read_to_string(dir.join("mod.rs")).unwrap();
    let mut found = vec![(format!("modules/{module}/mod.rs"), root.clone())];
    for line in root.lines() {
        if let Some(name) = line.strip_prefix("mod ").and_then(|rest| rest.strip_suffix(';')) {
            let file = format!("modules/{module}/{name}.rs");
            found.push((file.clone(), fs::read_to_string(Path::new(SRC).join(&file)).unwrap()));
        }
    }

    found
}

/// The types that implement `Message` in a module's root.
fn messages() -> BTreeSet<String> {
    modules()
        .iter()
        .flat_map(|module| roots(module))
        .flat_map(|(_, source)| {
            source
                .match_indices("Message for ")
                .map(|(start, _)| identifier(&source[start + "Message for ".len()..]))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The `#[model]` structs of every module.
fn models() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (_, source) in sources("modules") {
        let mut after_model = false;
        for line in source.lines().map(str::trim) {
            if line.starts_with("#[model") {
                after_model = true;
            } else if after_model && let Some(rest) = line.strip_prefix("pub struct ") {
                found.insert(identifier(rest));
                after_model = false;
            }
        }
    }

    found
}

/// Each public item of a file: a function's signature, or a field, constant or re-export line.
fn public_items(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = source.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if !line.starts_with("pub ") || line.starts_with("pub mod ") {
            continue;
        }
        let mut item = line.to_owned();
        if line.starts_with("pub fn ") || line.starts_with("pub async fn ") {
            while !item.contains('{') && !item.ends_with(';') {
                let Some(next) = lines.next() else { break };
                item.push(' ');
                item.push_str(next);
            }
            item.truncate(item.find('{').unwrap_or(item.len()));
        }
        found.push(item.trim().to_owned());
    }

    found
}

fn names_word(text: &str, word: &str) -> bool {
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';

    text.match_indices(word).any(|(start, _)| {
        !text[..start].chars().next_back().is_some_and(is_ident)
            && !text[start + word.len()..].chars().next().is_some_and(is_ident)
    })
}
