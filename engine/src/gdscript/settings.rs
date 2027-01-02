//! `ProjectSettings`: what Godot registers, with what the project changes.
use super::{
    classdb::typed,
    extension,
    faults::{failed, refused, report, warn},
    marshalls,
    members::{Property, STORAGE},
    resource::written,
    strings, system,
    value::{Callable, Value, array, text},
    vm,
};
use crate::project::{Source, read_bytes};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use gdsyntax::resource::parse_config;
use indexmap::{IndexMap, IndexSet};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
};

/// Written by conformance/settings.py.
const KNOWN: &str = include_str!("settings.tsv");
/// How many of them Godot registers before it reads the project.
const EARLY: i64 = 226;
/// The order of the first setting that isn't Godot's.
const FIRST_ORDER: i64 = 1 << 16;
const CONFIG_VERSION: i64 = 5;

// `PropertyUsageFlags`.
const EDITOR: i64 = 4;
const INTERNAL: i64 = 8;
const RESTART: i64 = 1 << 11;
const BASIC: i64 = 1 << 27;
/// The editor shows these settings elsewhere.
const HIDDEN: &str = "input/";

/// Settings that would change what a project does, and that the engine ignores.
/// They have to keep their default value, or to be empty.
const IGNORED: [&str; 6] = [
    "application/run/main_loop_type",
    "application/config/use_hidden_project_data_directory",
    "debug/settings/stdout/print_fps",
    "debug/settings/stdout/print_gpu_profile",
    "debug/settings/stdout/verbose_stdout",
    "internationalization/locale/translation_remaps",
];

/// A value, or the text of one nobody asked for yet.
#[derive(Clone)]
enum Kept {
    Written(&'static str),
    Value(Value),
}
impl Kept {
    fn read(&mut self) -> Result<Value> {
        if let Self::Written(source) = self {
            let parsed = parse_config(format!("[setting]\nvalue={source}"));
            let section = parsed.file().section("setting");
            let value = section.and_then(|s| s.property("value"));
            *self = Self::Value(typed(&value.context("invalid settings.tsv")?)?);
        }
        match self {
            Self::Value(value) => Ok(value.clone()),
            Self::Written(_) => unreachable!("it was just read"),
        }
    }
}

struct Setting {
    value: Kept,
    initial: Kept,
    kind: T,
    order: i64,
    /// Which of the flags INTERNAL, RESTART and BASIC it has.
    flags: i64,
}

/// What `add_property_info` says of a setting.
#[derive(Clone)]
struct Info {
    kind: i64,
    hint: i64,
    hint_string: Rc<str>,
}

/// A feature, and the setting to use where a platform has it.
type Override = (Rc<str>, Rc<str>);

#[derive(Default)]
struct Settings {
    all: HashMap<Rc<str>, Setting>,
    infos: HashMap<Rc<str>, Info>,
    /// How many settings there have been.
    count: i64,
    /// The settings that replace one on platforms with a feature.
    overrides: HashMap<Rc<str>, Vec<Override>>,
    features: HashSet<Rc<str>>,
    changed: IndexSet<Rc<str>>,
    /// Whether the signal is going to be emitted.
    is_changed: bool,
    /// The path of each, and whether scripts can use its name.
    autoloads: IndexMap<Rc<str>, (Rc<str>, bool)>,
}

thread_local! {
    static SETTINGS: RefCell<Settings> = RefCell::default();
}
fn with<R>(f: impl FnOnce(&mut Settings) -> R) -> R {
    SETTINGS.with(|s| f(&mut s.borrow_mut()))
}

struct Known {
    name: &'static str,
    order: i64,
    usage: i64,
    kind: T,
    hint: i64,
    hint_string: &'static str,
    value: &'static str,
}
fn known() -> impl Iterator<Item = Result<Known>> {
    KNOWN.lines().map(|line| {
        let columns: Vec<_> = line.split('\t').collect();
        let &[name, order, usage, kind, hint, hint_string, value] = columns.as_slice() else {
            bail!("invalid settings.tsv");
        };
        Ok(Known {
            name,
            order: order.parse()?,
            usage: usage.parse()?,
            kind: T::from_index(kind.parse()?),
            hint: hint.parse()?,
            hint_string,
            value: platform(name).unwrap_or(value),
        })
    })
}
/// The value of a setting that Godot has for this platform, if it isn't that of Windows.
fn platform(name: &str) -> Option<&'static str> {
    match name {
        "audio/driver/driver" if cfg!(target_os = "linux") => Some("\"PulseAudio\""),
        "audio/driver/driver" if cfg!(target_os = "macos") => Some("\"CoreAudio\""),
        _ => None,
    }
}

impl Settings {
    fn register(&mut self, known: Known) {
        let name: Rc<str> = known.name.into();
        let value = Kept::Written(known.value);
        let flags = known.usage & (INTERNAL | RESTART | BASIC);
        match self.all.get_mut(&name) {
            Some(setting) => {
                setting.initial = value;
                setting.order = known.order;
                setting.flags = flags;
            }
            None => {
                let setting = Setting {
                    initial: value.clone(),
                    value,
                    kind: known.kind,
                    order: known.order,
                    flags,
                };
                self.add(&name, setting);
            }
        }
        if known.hint != 0 || !known.hint_string.is_empty() {
            let info = Info {
                kind: known.kind as i64,
                hint: known.hint,
                hint_string: known.hint_string.into(),
            };
            self.infos.insert(name, info);
        }
    }
    fn add(&mut self, name: &Rc<str>, setting: Setting) {
        self.count += 1;
        if let Some((base, features)) = name.split_once('.') {
            let overrides = self.overrides.entry(base.into()).or_default();
            for feature in features.split('.') {
                overrides.push((feature.trim().into(), name.clone()));
            }
        }
        self.changed.insert(name.clone());
        self.all.insert(name.clone(), setting);
    }

    /// Gives back what the setting was, to be dropped once nothing is borrowed.
    fn set(&mut self, name: &str, value: Value) -> Result<Option<Kept>> {
        let name: Rc<str> = name.into();
        let autoload = name.strip_prefix("autoload/");
        let old = self.all.get_mut(&name);
        if value.kind() == T::Nil {
            if let Some(autoload) = autoload {
                self.autoloads
                    .shift_remove(autoload.split('/').next().unwrap_or_default());
            }
            self.changed.insert(name.clone());
            return Ok(self.all.remove(&name).map(|s| s.value));
        }
        if &*name == "_custom_features" {
            let features = value.to_text()?;
            self.features.extend(features.split(',').map(Rc::from));
            self.changed.insert(name);
            return Ok(None);
        }
        let old = match old {
            Some(setting) => {
                if setting.value.read()?.identical(&value) {
                    return Ok(None);
                }
                setting.kind = value.kind();
                Some(std::mem::replace(
                    &mut setting.value,
                    Kept::Value(value.clone()),
                ))
            }
            None => {
                let setting = Setting {
                    kind: value.kind(),
                    value: Kept::Value(value.clone()),
                    initial: Kept::Value(Value::Nil),
                    order: FIRST_ORDER + self.count,
                    flags: 0,
                };
                self.add(&name, setting);
                None
            }
        };
        let first = name.strip_prefix("autoload_prepend/");
        if let Some(autoload) = autoload.or(first) {
            let path = value.to_text()?;
            let global = path.starts_with('*');
            let path = simplify(path.strip_prefix('*').unwrap_or(&path));
            let autoload = autoload.split('/').next().unwrap_or_default();
            let found = (path.into(), global);
            match first {
                Some(_) => {
                    self.autoloads.shift_remove(autoload);
                    self.autoloads.shift_insert(0, autoload.into(), found);
                }
                None => {
                    self.autoloads.insert(autoload.into(), found);
                }
            }
        }
        self.changed.insert(name);
        Ok(old)
    }

    /// `get_setting_with_override`, for a platform that has these features.
    fn overridden(&mut self, name: &str, has: impl Fn(&str) -> bool) -> Result<Option<Value>> {
        let mut found: Rc<str> = name.into();
        for (feature, other) in self.overrides.get(name).into_iter().flatten() {
            if has(feature) && self.all.contains_key(other) {
                found = other.clone();
                break;
            }
        }
        let setting = self.all.get_mut(&found);
        setting.map(|s| s.value.read()).transpose()
    }

    /// `_get_property_list`.
    fn listed(&self) -> Vec<Property> {
        let mut bases = vec![];
        let mut overrides: HashMap<&str, Vec<_>> = HashMap::new();
        for (name, setting) in &self.all {
            match name.rsplit_once('.') {
                Some((base, _)) if self.all.contains_key(base) => {
                    overrides.entry(base).or_default().push((name, setting));
                }
                _ => bases.push((name, setting)),
            }
        }
        bases.sort_by_key(|(name, setting)| (setting.order, (*name).clone()));
        let mut found = vec![];
        let mut list = |name: &Rc<str>, setting: &Setting, base: Option<&Rc<str>>| {
            let info = self.infos.get(name);
            let info = info.or_else(|| self.infos.get(base?));
            let is_shown = setting.flags & INTERNAL == 0 && !name.starts_with(HIDDEN);
            let editor = if is_shown { EDITOR } else { 0 };
            found.push(Property {
                name: name.clone(),
                class_name: "".into(),
                kind: info.map_or(setting.kind as i64, |info| info.kind),
                hint: info.map_or(0, |info| info.hint),
                hint_string: info.map_or_else(|| "".into(), |info| info.hint_string.clone()),
                usage: STORAGE | editor | setting.flags,
            });
        };
        for (name, setting) in bases {
            list(name, setting, None);
            if let Some(mut others) = overrides.remove(&**name) {
                // In memory, the last ones come first.
                others.sort_by_key(|(_, setting)| std::cmp::Reverse(setting.order));
                for (other, setting) in others {
                    list(other, setting, Some(name));
                }
            }
        }
        found
    }
}

// ---- Loading ----

/// Reads the settings of a project, as Godot does when it starts.
pub fn load(source: &Source) -> Result<()> {
    let (early, late): (Vec<_>, Vec<_>) = known()
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .partition(|setting| setting.order < EARLY);
    with(|s| {
        *s = Settings::default();
        early.into_iter().for_each(|setting| s.register(setting));
    });
    match source.has("res://project.binary") {
        true => read_binary(&read_bytes(source, "res://project.binary")?)?,
        false => read(&read_bytes(source, "res://project.godot")?, "project.godot")?,
    }
    if !flag("application/config/disable_project_settings_override")? {
        // Next to the files of a directory, or to a pack.
        let near = match source {
            Source::Directory(folder) | Source::Pack(_, folder) => folder.join("override.cfg"),
        };
        read_file(&near)?;
        let named = string("application/config/project_settings_override")?;
        if !named.is_empty() {
            match system::global_path(&named) {
                Ok(path) => read_file(&path)?,
                Err(_) => bail!("settings in {named} are unsupported"),
            }
        }
    }
    with(|s| late.into_iter().for_each(|setting| s.register(setting)));
    for name in IGNORED {
        let value = get(name)?;
        let initial = with(|s| s.all.get_mut(name).map(|s| s.initial.read())).transpose()?;
        let is_empty = matches!(value, Value::Dict(_) | Value::Packed(..)) && !value.truthy();
        ensure!(
            is_empty || initial.is_some_and(|initial| initial.identical(&value)),
            "unsupported value of the project setting {name}"
        );
    }
    queue();
    Ok(())
}
/// Settings that are only there when the file is.
fn read_file(path: &Path) -> Result<()> {
    match path.is_file() {
        true => read(&std::fs::read(path)?, &path.display().to_string()),
        false => Ok(()),
    }
}
fn read(bytes: &[u8], file: &str) -> Result<()> {
    let source = std::str::from_utf8(bytes).with_context(|| format!("{file} is not text"))?;
    let parsed = parse_config(source);
    ensure!(
        !parsed.has_errors(),
        "invalid {file}: {:?}",
        parsed.errors()
    );
    let config = parsed.file();
    for property in config.properties() {
        let value = property.value().context("missing setting value")?;
        if property.key() == "config_version" {
            ensure!(
                value.as_int() == Some(CONFIG_VERSION),
                "expected config_version={CONFIG_VERSION} in {file}"
            );
        } else {
            set(&property.key(), written(&value)?)?;
        }
    }
    for section in config.sections() {
        let section_name = section.name().context("missing section name")?;
        for property in section.properties() {
            let name = format!("{section_name}/{}", property.key());
            let value = property.value().context("missing setting value")?;
            let value =
                written(&value).with_context(|| format!("unsupported project setting {name}"))?;
            set(&name, value)?;
        }
    }
    Ok(())
}

/// The settings of an exported game: `ProjectSettings::_load_settings_binary`.
fn read_binary(mut bytes: &[u8]) -> Result<()> {
    let mut take = |size: usize| {
        bytes
            .split_off(..size)
            .context("project.binary is truncated")
    };
    let word = |bytes: &[u8]| -> Result<u32> { Ok(u32::from_le_bytes(bytes.try_into()?)) };
    ensure!(take(4)? == b"ECFG", "project.binary has another header");
    for _ in 0..word(take(4)?)? {
        let size = word(take(4)?)? as usize;
        let name = strings::from_utf8(take(size)?);
        let size = word(take(4)?)? as usize;
        let value = marshalls::decode(take(size)?, true)?;
        let (value, _) = value.with_context(|| format!("project.binary: unreadable {name}"))?;
        set(&name, value)?;
    }
    Ok(())
}

// ---- What the engine asks ----

fn set(name: &str, value: Value) -> Result<()> {
    let old = with(|s| s.set(name, value))?;
    drop(old);
    Ok(())
}
/// Whether the project runs with a feature: those of the platform, and its own.
pub fn has_feature(tag: &str) -> bool {
    extension::has_feature(tag) || with(|s| s.features.contains(tag))
}
/// `GLOBAL_GET`.
pub fn get(name: &str) -> Result<Value> {
    let found = with(|s| {
        let features = std::mem::take(&mut s.features);
        let has = |tag: &str| extension::has_feature(tag) || features.contains(tag);
        let found = s.overridden(name, has);
        s.features = features;
        found
    })?;
    found.with_context(|| format!("unknown project setting {name}"))
}
pub fn flag(name: &str) -> Result<bool> {
    Ok(get(name)?.truthy())
}
pub fn string(name: &str) -> Result<Rc<str>> {
    get(name)?.to_text()
}
pub fn int(name: &str) -> Result<i64> {
    get(name)?.to_int()
}
/// Name, path, and whether scripts can use the name.
pub fn autoloads() -> Vec<(Rc<str>, Rc<str>, bool)> {
    with(|s| {
        let autoloads = s.autoloads.iter();
        autoloads
            .map(|(name, (path, global))| (name.clone(), path.clone(), *global))
            .collect()
    })
}
pub fn listed() -> Vec<Property> {
    with(|s| s.listed())
}

// ---- What scripts ask ----

/// Tells once what changed, when the deferred calls run.
fn queue() {
    if !with(|s| std::mem::replace(&mut s.is_changed, true)) {
        vm::defer(Value::Callable(Callable::SettingsChanged.into()), vec![]);
    }
}
pub fn emit_changed() -> Result<()> {
    with(|s| s.is_changed = false);
    vm::singleton("ProjectSettings").emit("settings_changed", vec![])?;
    with(|s| s.changed.clear());
    Ok(())
}

/// A setting, as a property of the singleton.
pub fn property(name: &str) -> Result<Option<Value>> {
    with(|s| s.all.get_mut(name).map(|s| s.value.read())).transpose()
}
pub fn set_property(name: &str, value: Value) -> Result<()> {
    let is_same = match property(name)? {
        Some(old) => value.kind() != T::Nil && old.identical(&value),
        None => false,
    };
    if !is_same {
        set(name, value)?;
        queue();
    }
    Ok(())
}

pub fn call(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let setting = || args.first().context("expected a name")?.to_text();
    let exists = |setting: &str| with(|s| s.all.contains_key(setting));
    // The methods that report a setting they don't know.
    if matches!(
        name,
        "set_order"
            | "get_order"
            | "set_initial_value"
            | "set_as_basic"
            | "set_as_internal"
            | "set_restart_if_changed"
            | "clear"
    ) {
        let setting = setting()?;
        if !exists(&setting) {
            let why = format!("Request for nonexistent project setting: '{setting}'.");
            return match name {
                "get_order" => refused(
                    Some(Value::Int(-1)),
                    "Condition \"!props.has(p_name)\" is true. Returning: -1",
                    &why,
                ),
                _ => failed("!props.has(p_name)", &why).map(|()| Some(Value::Nil)),
            };
        }
    }
    let change = |f: &dyn Fn(&mut Setting)| -> Result<Value> {
        let setting = setting()?;
        with(|s| s.all.get_mut(&setting).map(f));
        Ok(Value::Nil)
    };
    let mark = |flag: i64, on: &Value| {
        let on = on.truthy();
        change(&|s| s.flags = if on { s.flags | flag } else { s.flags & !flag })
    };
    let missing = |setting: &str| {
        warn(&format!("Property not found: '{setting}'."));
        Value::Nil
    };
    Ok(Some(match (name, args) {
        ("has_setting", [_]) => Value::Bool(exists(&setting()?)),
        ("get_setting", [_, default]) => property(&setting()?)?.unwrap_or_else(|| default.clone()),
        ("get_setting", [_]) => property(&setting()?)?.unwrap_or(Value::Nil),
        ("set_setting", [_, value]) => {
            set_property(&setting()?, value.clone())?;
            Value::Nil
        }
        ("get_setting_with_override", [_]) => {
            let setting = setting()?;
            match exists(&setting) {
                true => get(&setting)?,
                false => missing(&setting),
            }
        }
        ("get_setting_with_override_and_custom_features", [_, features]) => {
            let setting = setting()?;
            let features = features.items().context("expected features")?;
            let features = (features.iter().map(Value::to_text)).collect::<Result<Vec<_>>>()?;
            let has = |tag: &str| features.iter().any(|f| **f == *tag.to_lowercase());
            match with(|s| s.overridden(&setting, has))? {
                Some(value) => value,
                None => {
                    warn(&format!("Property not found: {setting}"));
                    Value::Nil
                }
            }
        }
        ("get_order", [_]) => {
            let setting = setting()?;
            Value::Int(with(|s| s.all[&setting].order))
        }
        ("set_order", [_, order]) => {
            let order = order.to_int()?;
            change(&|s| s.order = order)?
        }
        ("set_initial_value", [_, value]) => {
            let value = copied(value)?;
            change(&|s| s.initial = Kept::Value(value.clone()))?
        }
        ("set_as_basic", [_, on]) => mark(BASIC, on)?,
        ("set_as_internal", [_, on]) => mark(INTERNAL, on)?,
        ("set_restart_if_changed", [_, on]) => mark(RESTART, on)?,
        ("clear", [_]) => {
            let setting = setting()?;
            let old = with(|s| {
                s.changed.insert(setting.clone());
                s.all.remove(&setting)
            });
            drop(old);
            queue();
            Value::Nil
        }
        ("property_can_revert", [_]) => {
            let setting = setting()?;
            Value::Bool(exists(&setting) && !setting.starts_with("editor_overrides/"))
        }
        ("property_get_revert", [_]) => {
            let setting = setting()?;
            let initial = with(|s| s.all.get_mut(&setting).map(|s| s.initial.read()));
            copied(&initial.transpose()?.unwrap_or(Value::Nil))?
        }
        ("add_property_info", [Value::Dict(info)]) => {
            let get = |key: &str| info.get(&text(key));
            for (key, condition) in [
                ("name", "!p_info.has(\"name\")"),
                ("type", "!p_info.has(\"type\")"),
            ] {
                if get(key).is_none() {
                    let why = format!("Property info is missing \"{key}\" field.");
                    return failed(condition, &why).map(|()| Some(Value::Nil));
                }
            }
            if get("usage").is_some() {
                warn("\"usage\" is not supported in add_property_info().");
            }
            let name = get("name").context("no name")?.to_text()?;
            let kind = get("type").context("no type")?.to_int()?;
            if !exists(&name) {
                return failed("!props.has(pinfo.name)", "").map(|()| Some(Value::Nil));
            }
            let most = T::PackedVector4Array as i64 + 1;
            if !(0..most).contains(&kind) {
                let code = format!(
                    "Index pinfo.type = {kind} is out of bounds (Variant::VARIANT_MAX = {most})."
                );
                report(&code, "");
                return Ok(Some(Value::Nil));
            }
            let hint_string = get("hint_string").map_or(Ok("".into()), |v| v.to_text())?;
            let hint = get("hint").map_or(Ok(0), |v| v.to_int())?;
            let info = Info {
                kind,
                hint,
                hint_string,
            };
            with(|s| s.infos.insert(name, info));
            Value::Nil
        }
        ("get_changed_settings", []) => {
            let changed: Vec<_> = with(|s| s.changed.iter().cloned().map(Value::Str).collect());
            array(changed).cast(T::PackedStringArray)?
        }
        ("check_changed_settings_in_group", [_]) => {
            let prefix = setting()?;
            Value::Bool(with(|s| {
                s.changed.iter().any(|name| name.starts_with(&*prefix))
            }))
        }
        ("localize_path", [_]) => text(system::localize(&setting()?)?),
        ("globalize_path", [_]) => text(system::globalize(&setting()?)?),
        _ => return Ok(None),
    }))
}

/// A copy, so that changing the value doesn't change its default.
fn copied(value: &Value) -> Result<Value> {
    match value {
        Value::Array(_) | Value::Dict(_) => super::saver::duplicate_value(value, None),
        _ => Ok(value.clone()),
    }
}

// ---- Paths ----

/// `String::is_absolute_path`.
pub fn is_absolute(path: &str) -> bool {
    path.starts_with(['/', '\\']) || path.contains(":/") || path.contains(":\\")
}
/// `String::simplify_path`.
pub fn simplify(path: &str) -> String {
    let scheme = path
        .find("://")
        .filter(|at| *at > 0 && path[..*at].chars().all(|c| c.is_ascii_alphanumeric()));
    let start = if let Some(at) = scheme {
        at + 3
    } else if path.starts_with("//") || path.starts_with("\\\\") {
        2
    } else if path.starts_with(['/', '\\']) {
        1
    } else {
        let drive = path.find(":/").or_else(|| path.find(":\\"));
        let slash = path.find('/');
        drive
            .filter(|at| slash.is_some_and(|slash| *at < slash))
            .map_or(0, |at| at + 2)
    };
    let (drive, rest) = path.split_at(start);
    let keeps_up = !is_absolute(path) || path.starts_with("res://");
    let rest = rest.replace('\\', "/");
    let mut folders: Vec<&str> = vec![];
    for folder in rest.split('/').filter(|folder| !folder.is_empty()) {
        match folder {
            "." => {}
            ".." if folders.last().is_some_and(|last| *last != "..") => {
                folders.pop();
            }
            ".." if folders.is_empty() && !keeps_up => {}
            folder => folders.push(folder),
        }
    }
    format!("{drive}{}", folders.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_simplified() {
        for (path, expected) in [
            ("a//b/./c/../d/", "a/b/d"),
            ("../a", "../a"),
            ("/../a", "/a"),
            ("res://../a", "res://../a"),
            ("user://x/../../a", "user://a"),
            (
                "C:\\a\\..\\b",
                "C:\\a\\..\\b"
                    .replace('\\', "/")
                    .replace("a/../", "")
                    .as_str(),
            ),
            ("C:/a/../b", "C:/b"),
            ("", ""),
        ] {
            assert_eq!(simplify(path), expected, "{path}");
        }
    }
}
