//! `.gdextension` files: which library to open on this platform.
use crate::gdscript::{resource::written, system, value::Value};
use anyhow::Result;
use gdsyntax::resource::parse_config;
use std::{collections::HashMap, env::consts};

/// The version whose extensions the engine takes.
const VERSION: [i64; 3] = [4, 8, 0];

pub struct Descriptor {
    pub entry: String,
    pub library: String,
    pub dependencies: Vec<String>,
}

pub enum Refused {
    /// Its tags say that it isn't for this platform.
    Skipped,
    Invalid(String),
    Missing(String),
}

/// The extensions of the project, in the order the editor noted. A project that no editor
/// opened has no such list, and its files are looked for.
pub fn find() -> Result<Vec<String>> {
    const LIST: &str = "res://.godot/extension_list.cfg";
    if system::file_exists(LIST)? {
        let list = system::read_text(LIST)?;
        let lines = list.lines().map(str::trim).filter(|line| !line.is_empty());
        return lines
            .map(|line| {
                let known = system::locate(line)?;
                Ok(known.unwrap_or_else(|| line.into()))
            })
            .collect();
    }
    system::with_source(|source| source.find(".gdextension"))
}

/// `Engine::get_architecture_name`.
pub fn architecture() -> &'static str {
    match consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86_32",
        arch => arch,
    }
}

/// `OS::has_feature`, as the editor build answers when it runs a project.
pub fn has_feature(tag: &str) -> bool {
    let arch = architecture();
    let family = match arch {
        "x86_64" | "x86_32" => "x86",
        _ => "arm",
    };
    let platform = match consts::OS {
        "linux" => tag == "linuxbsd",
        _ => false,
    };
    platform
        || tag == consts::OS
        || tag == arch
        || tag == family
        || [
            "debug",
            "editor",
            "editor_runtime",
            "single",
            "64",
            "pc",
            "system_fonts",
            "threads",
        ]
        .contains(&tag)
}
fn matches(tags: &str) -> bool {
    tags.split('.').all(|tag| has_feature(tag.trim()))
}

/// Three numbers, and how many of them the text has.
fn version(text: &str) -> Vec<i64> {
    let parts = text.split('.').take(3);
    parts.map(|p| p.trim().parse().unwrap_or(0)).collect()
}
fn dotted(version: &[i64]) -> String {
    let parts: Vec<_> = version.iter().map(ToString::to_string).collect();
    parts.join(".")
}

impl Descriptor {
    pub fn read(path: &str, source: &str) -> Result<Self, Refused> {
        let invalid = |why: String| Err(Refused::Invalid(why));
        let parsed = parse_config(source);
        if parsed.has_errors() {
            return invalid(format!(
                "Error loading GDExtension configuration file: '{path}'."
            ));
        }
        let mut sections: HashMap<String, Vec<(String, Value)>> = HashMap::new();
        for section in parsed.file().sections() {
            let values = sections
                .entry(section.name().unwrap_or_default())
                .or_default();
            for property in section.properties() {
                let value = property.value().map(|v| written(&v));
                match value {
                    Some(Ok(value)) => values.push((property.key().to_string(), value)),
                    _ => {
                        let key = property.key();
                        return invalid(format!("Unsupported value of {key} in '{path}'."));
                    }
                }
            }
        }
        let empty = vec![];
        let section = |name: &str| sections.get(name).unwrap_or(&empty);
        let get = |key: &str| {
            let found = section("configuration").iter().find(|(k, _)| k == key);
            found.map(|(_, v)| v.clone())
        };
        let text = |key: &str| get(key).and_then(|v| v.show().ok());
        let tags = |key: &str| -> Vec<_> {
            let all = get(key).and_then(|v| v.items()).unwrap_or_default();
            all.iter().filter_map(Value::as_text).collect()
        };
        let included = tags("include_tags");
        if !included.is_empty() && !included.iter().any(|t| matches(t))
            || tags("exclude_tags").iter().any(|t| matches(t))
        {
            return Err(Refused::Skipped);
        }
        let required = |key: &str| {
            format!(
                "GDExtension configuration file must contain a \"configuration/{key}\" key: \
                 '{path}'."
            )
        };
        let Some(entry) = text("entry_symbol") else {
            return invalid(required("entry_symbol"));
        };
        let Some(least) = text("compatibility_minimum") else {
            return invalid(required("compatibility_minimum"));
        };
        let mut least = version(&least);
        least.resize(3, 0);
        let (wanted, ours) = (dotted(&least), dotted(&VERSION));
        if least < vec![4, 1, 0] {
            return invalid(format!(
                "GDExtension's compatibility_minimum ({wanted}) must be at least 4.1.0: {path}"
            ));
        }
        if least.as_slice() > VERSION.as_slice() {
            return invalid(format!(
                "GDExtension only compatible with Godot version {wanted} or later: {path}, but \
                 your Godot version is {ours}"
            ));
        }
        if let Some(text) = text("compatibility_maximum") {
            let mut most = version(&text);
            most.resize(3, 9999);
            // Godot only looks at the last number when its own isn't zero.
            if most[..2] < VERSION[..2] {
                return invalid(format!(
                    "GDExtension only compatible with Godot version {text} or earlier: {path}, \
                     but your Godot version is {ours}"
                ));
            }
        }
        let folder = path.rfind('/').map_or("", |at| &path[..=at]);
        let absolute = |file: &str| match file.contains("://") || file.starts_with('/') {
            true => file.to_owned(),
            false => format!("{folder}{file}"),
        };
        let mut best: Option<(usize, String)> = None;
        for (tags, file) in section("libraries") {
            let count = tags.split('.').count();
            if matches(tags)
                && best.as_ref().is_none_or(|(most, _)| count > *most)
                && let Some(file) = file.as_text().filter(|f| !f.is_empty())
            {
                best = Some((count, absolute(&file)));
            }
        }
        let prefix = text("autodetect_library_prefix").filter(|p| !p.is_empty());
        if best.is_none() && prefix.is_some() {
            return invalid(format!(
                "Unsupported autodetect_library_prefix in '{path}'."
            ));
        }
        let Some((_, library)) = best else {
            let (os, arch) = (consts::OS, consts::ARCH);
            return Err(Refused::Missing(format!(
                "No GDExtension library found for current OS and architecture ({os}.{arch}) in \
                 configuration file: {path}"
            )));
        };
        let dependencies = section("dependencies")
            .iter()
            .find(|(tags, _)| matches(tags));
        let dependencies = match dependencies {
            Some((_, Value::Dict(files))) => {
                let files = files.map.borrow();
                let names = files.values().filter_map(|(file, _)| file.as_text());
                names.map(|file| absolute(&file)).collect()
            }
            _ => vec![],
        };
        Ok(Self {
            entry: entry.to_string(),
            library,
            dependencies,
        })
    }
}
