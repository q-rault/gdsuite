//! `ResourceSaver.save`: text and binary files, as `resource_format_text.cpp`
//! and `resource_format_binary.cpp` write them. The whole file is made before
//! any of it is written, so that what the engine doesn't support leaves the
//! file that was there.
use super::{
    cache::{self, Mode, new_id},
    faults::{refused, report, warn},
    hash::string,
    members::{ALWAYS_DUPLICATE, NEVER_DUPLICATE, STORAGE, usage},
    object::{Native, Obj},
    resource,
    state::{FLAG, PERSIST, State, simplified},
    system,
    value::{Arr, Dict, Key, Value, components, escape, packed_element, rows},
    vm,
    writer::Writer,
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::{DataType, TypeKind, VariantType as T};
use indexmap::{IndexMap, IndexSet};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};
use std::{
    cell::RefCell,
    cmp::Ordering,
    collections::{HashMap, HashSet},
    rc::Rc,
};

// SaverFlags.
const RELATIVE_PATHS: i64 = 1;
const BUNDLE_RESOURCES: i64 = 2;
const CHANGE_PATH: i64 = 4;
const OMIT_EDITOR_PROPERTIES: i64 = 8;
const SAVE_BIG_ENDIAN: i64 = 16;
const COMPRESS: i64 = 32;
const REPLACE_SUBRESOURCE_PATHS: i64 = 64;

const FILE_UNRECOGNIZED: i64 = 15;
const CANT_OPEN: i64 = 19;
const INVALID_PARAMETER: i64 = 31;

/// Up to how many bytes a text file writes as numbers.
const SHORT_BYTES: usize = 64;
/// How deep a saved value can be.
const MAX_DEPTH: usize = 512;
/// The size of the blocks of a compressed file, and its `MODE_ZSTD`.
const BLOCK: usize = 4096;
const ZSTD: u32 = 2;

// ---- Properties ----

/// A property that files keep.
pub struct Stored {
    pub name: Rc<str>,
    pub kind: i64,
    pub hint: i64,
    pub hint_string: Rc<str>,
    pub usage: i64,
    pub value: Value,
    /// What the object has when nothing sets it, if Godot knows it.
    pub default: Option<Value>,
}

impl Stored {
    /// Whether a file leaves it out. A default of null never does.
    fn is_default(&self) -> bool {
        match &self.default {
            Some(default) if default.kind() != T::Nil => equal(&self.value, default),
            _ => false,
        }
    }
}

/// `Variant::evaluate` with `==`, which is false between types that Godot
/// doesn't compare.
pub fn equal(a: &Value, b: &Value) -> bool {
    let text = |t| matches!(t, T::String | T::StringName | T::NodePath);
    let number = |t| matches!(t, T::Int | T::Float);
    let (x, y) = (a.kind(), b.kind());
    (x == y || text(x) && text(y) || number(x) && number(y)) && a.same(b)
}

fn script(object: &Obj) -> Value {
    object
        .class
        .as_ref()
        .map_or(Value::Nil, |c| Value::Class(c.clone()))
}

/// What an object keeps in a file, in the order Godot lists it.
pub fn stored(object: &Obj) -> Result<Vec<Stored>> {
    for virtual_method in [
        "_get",
        "_set",
        "_property_get_revert",
        "_property_can_revert",
    ] {
        ensure!(
            !object.script_function(virtual_method),
            "saving or duplicating an object with {virtual_method}() is unsupported"
        );
    }
    let (if_null, not_persistent) = (usage("STORE_IF_NULL")?, usage("RESOURCE_NOT_PERSISTENT")?);
    let mut found = vec![];
    for property in object.properties()? {
        if property.usage & STORAGE == 0 {
            continue;
        }
        let name = property.name.clone();
        ensure!(
            property.usage & (if_null | not_persistent) == 0,
            "the usage of the property {name} is unsupported in a file"
        );
        let class = object.class.as_ref();
        let (value, default) = if &*name == "script" {
            (script(object), Some(Value::Nil))
        } else if let Some(key) = name.strip_prefix("metadata/") {
            let meta = object.metadata().into_iter().find(|(k, _)| **k == *key);
            // `PropertyUtils` takes such a name for that of a list's item.
            let last = key.rsplit('/').next().unwrap_or_default();
            let is_item = !last.is_empty() && last.bytes().all(|c| c.is_ascii_digit());
            let default = is_item.then_some(Value::Nil);
            (meta.map_or(Value::Nil, |(_, v)| v), default)
        } else if let Some(class) = class.filter(|c| c.variable_type(&name).is_some()) {
            let value = vm::get_member(&Value::Object(object.clone()), &name)?;
            (value, class.default_value(&name)?)
        } else {
            let default = super::classdb::default_of(&object.native, &name)?;
            let value = match &object.native_data {
                Native::Node(_) => object.node_property(&name)?,
                Native::Scene(_) if &*name == "_bundled" => object.native_property(&name)?,
                Native::Json(json) if &*name == "data" => Some(json.data()),
                _ => object.kept_property(&name),
            };
            // One the engine doesn't have can't have been set.
            let value = value.or_else(|| default.clone()).unwrap_or_default();
            (value, default)
        };
        found.push(Stored {
            name,
            kind: property.kind,
            hint: property.hint,
            hint_string: property.hint_string.clone(),
            usage: property.usage,
            value,
            default,
        });
    }
    Ok(found)
}

/// A resource already made keeps its script.
pub fn check_script(object: &Obj, script: &Value) -> Result<()> {
    let same = match (object.class.as_ref(), script) {
        (Some(class), Value::Class(script)) => Rc::ptr_eq(class, script),
        (None, Value::Nil | Value::Empty(_)) => true,
        _ => false,
    };
    ensure!(same, "changing the script of a resource is unsupported");
    Ok(())
}

/// `Resource::copy_from`.
pub fn copy(from: &Obj, to: &Obj) -> Result<i64> {
    if *from.native != *to.native {
        return Ok(INVALID_PARAMETER);
    }
    ensure!(
        !to.script_function("_reset_state"),
        "_reset_state() is unsupported"
    );
    ensure!(
        !matches!(to.native_data, Native::Shader(_) | Native::Sound(_)),
        "copying a {} is unsupported",
        to.native
    );
    for property in stored(from)? {
        match &*property.name {
            "script" => check_script(to, &property.value)?,
            _ if property.is_default() && to.class.is_none() && !property.name.contains('/') => {
                // The engine has no value for some of these.
                if to.kept_property(&property.name).is_some() {
                    to.keep_property(&property.name, property.value);
                } else if &*property.name == "_bundled" {
                    resource::assign(to, &property.name, property.value)?;
                }
            }
            name => resource::assign(to, name, property.value)?,
        }
    }
    Ok(0)
}

// ---- Duplicating ----

/// Which resources inside another one are duplicated with it.
#[derive(Clone, Copy, PartialEq)]
pub enum Inside {
    None,
    /// Those without a file of their own.
    BuiltIn,
    All,
}

/// `Resource::_duplicate`. Without `deep`, the copy shares everything.
pub fn duplicate(object: &Obj, deep: bool, inside: Inside) -> Result<Obj> {
    Copies {
        deep,
        inside,
        made: vec![],
    }
    .resource(object)
}

/// How many arrays and dictionaries Godot follows inside of each other.
const MAX_RECURSION: usize = 100;

/// `Variant::duplicate`, or `duplicate_deep` with a `Resource.DeepDuplicateMode`. Without
/// one, the copy shares everything.
pub fn duplicate_value(value: &Value, mode: Option<i64>) -> Result<Value> {
    let mut copies = Copies {
        deep: mode.is_some(),
        inside: match mode {
            None | Some(0) => Inside::None,
            Some(1) => Inside::BuiltIn,
            Some(2) => Inside::All,
            Some(mode) => bail!("the duplication mode {mode} is unsupported"),
        },
        made: vec![],
    };
    match value {
        Value::Object(object) if object.is_native("Resource") && !object.freed.get() => {
            copies.resource(object).map(Value::Object)
        }
        value => copies.nested(value, 0),
    }
}

struct Copies {
    deep: bool,
    inside: Inside,
    /// Each resource, and its only copy.
    made: Vec<(Obj, Obj)>,
}
impl Copies {
    fn resource(&mut self, object: &Obj) -> Result<Obj> {
        ensure!(
            !matches!(object.native_data, Native::Shader(_) | Native::Sound(_)),
            "duplicating a {} is unsupported",
            object.native
        );
        let copy = match object.class.as_ref() {
            Some(class) => vm::instantiate_as(&object.native, class, vec![])?,
            None => vm::create(&object.native)?,
        };
        self.made.push((object.clone(), copy.clone()));
        for property in stored(object)? {
            let is_shared = matches!(property.value, Value::Array(_) | Value::Dict(_));
            let is_native = object.class.is_none() && !property.name.contains('/');
            // The engine has no value for some of these.
            if &*property.name == "script" || is_native && !is_shared && property.is_default() {
                continue;
            }
            let value = self.value(&property.value, property.usage)?;
            vm::try_set_member(&copy, &property.name, value)?;
        }
        Ok(copy)
    }

    fn value(&mut self, value: &Value, usage: i64) -> Result<Value> {
        Ok(match value {
            Value::Object(object) if object.is_native("Resource") => {
                let is_copied = if usage & ALWAYS_DUPLICATE != 0 {
                    true
                } else if usage & NEVER_DUPLICATE != 0 {
                    false
                } else {
                    self.deep
                        && !object.is_native("Script")
                        && match self.inside {
                            Inside::None => false,
                            Inside::BuiltIn => object.is_built_in(),
                            Inside::All => true,
                        }
                };
                if !is_copied {
                    return Ok(value.clone());
                }
                let made = self.made.iter().find(|(from, _)| from.is(object));
                Value::Object(match made {
                    Some((_, copy)) => copy.clone(),
                    None => self.resource(object)?,
                })
            }
            Value::Array(a) if self.deep => {
                let items = a.items.borrow().clone();
                let items = items.iter().map(|item| self.value(item, 0));
                Value::Array(Rc::new(Arr {
                    items: items.collect::<Result<Vec<_>>>()?.into(),
                    ty: a.ty.clone(),
                    ..Default::default()
                }))
            }
            Value::Dict(d) if self.deep => {
                let copy = Dict {
                    ty: d.ty.clone(),
                    ..Default::default()
                };
                let entries: Vec<_> = d.map.borrow().values().cloned().collect();
                for (key, value) in entries {
                    copy.set(self.value(&key, 0)?, self.value(&value, 0)?)?;
                }
                Value::Dict(copy.into())
            }
            Value::Packed(..) if self.deep => self.nested(value, 0)?,
            _ => value.clone(),
        })
    }

    /// `Variant::recursive_duplicate`, where the limit of its recursion is.
    fn nested(&mut self, value: &Value, depth: usize) -> Result<Value> {
        if let Value::Packed(t, a) = value {
            let items = a.items.borrow().clone();
            return Ok(Value::Packed(
                *t,
                Rc::new(Arr {
                    items: items.into(),
                    ..Default::default()
                }),
            ));
        }
        if matches!(value, Value::Array(_) | Value::Dict(_)) && depth > MAX_RECURSION {
            report("Max recursion reached", "");
        }
        let (full, deep) = (depth > MAX_RECURSION, self.deep);
        let mut inner = |v: &Value| match v {
            Value::Object(object)
                if self.inside != Inside::None
                    && object.is_native("Resource")
                    && !object.freed.get() =>
            {
                let made = self.made.iter().find(|(from, _)| from.is(object));
                Ok(Value::Object(match made {
                    Some((_, copy)) => copy.clone(),
                    None => self.resource(object)?,
                }))
            }
            Value::Class(_) if self.inside != Inside::None => {
                bail!("duplicating a GDScript is unsupported")
            }
            v => self.nested(v, depth + 1),
        };
        Ok(match value {
            Value::Array(a) => {
                let items = match (full, deep) {
                    (true, _) => vec![],
                    (_, false) => a.items.borrow().clone(),
                    _ => {
                        let items = a.items.borrow().clone();
                        items.iter().map(&mut inner).collect::<Result<_>>()?
                    }
                };
                Value::Array(Rc::new(Arr {
                    items: items.into(),
                    ty: a.ty.clone(),
                    ..Default::default()
                }))
            }
            Value::Dict(d) => {
                let copy = Dict {
                    ty: d.ty.clone(),
                    ..Default::default()
                };
                let entries: Vec<_> = d.map.borrow().values().cloned().collect();
                for (key, value) in entries.into_iter().filter(|_| !full) {
                    match deep {
                        true => copy.set(inner(&key)?, inner(&value)?)?,
                        false => copy.set(key, value)?,
                    }
                }
                Value::Dict(copy.into())
            }
            _ => value.clone(),
        })
    }
}

// ---- Saving ----

fn extension(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or_default();
    file.rsplit_once('.')
        .map_or_else(String::new, |(_, e)| e.to_lowercase())
}

/// The extension of the text files of a class, and those of its binary files.
fn extensions(resource: &Obj) -> Result<(&'static str, &'static [&'static str])> {
    Ok(match &*resource.native {
        "Resource" => ("tres", &["res"]),
        "PackedScene" => ("tscn", &["scn", "res"]),
        "AudioStreamWAV" => ("tres", &["sample", "res"]),
        "JSON" => ("tres", &["res", "json"]),
        _ if resource.is_input() => ("tres", &["res"]),
        class => bail!("saving a {class} is unsupported"),
    })
}

/// `ResourceSaver.get_recognized_extensions`.
pub fn recognized(resource: &Value) -> Result<Vec<&'static str>> {
    match resource {
        Value::Object(o) if o.is_native("Resource") && !o.freed.get() => {
            let (text, binary) = extensions(o)?;
            Ok([&[text], binary].concat())
        }
        Value::Nil | Value::Empty(_) => {
            refused(vec![], "Required object \"rp_resource\" is null.", "")
        }
        _ => bail!("saving a {} is unsupported", resource.described()),
    }
}

/// `ResourceSaver.save`.
pub fn save(resource: &Value, path: &str, flags: i64) -> Result<i64> {
    let object = match resource {
        Value::Object(o) if o.is_native("Resource") => o,
        Value::Nil | Value::Empty(_) => {
            let why = format!("Can't save empty resource to path '{path}'.");
            return refused(
                INVALID_PARAMETER,
                "Required object \"rp_resource\" is null.",
                &why,
            );
        }
        _ => bail!("saving a {} is unsupported", resource.described()),
    };
    let own = object.resource_path();
    let path = if path.is_empty() { &*own } else { path };
    if path.is_empty() {
        return refused(
            INVALID_PARAMETER,
            "Condition \"path.is_empty()\" is true. Returning: ERR_INVALID_PARAMETER",
            "Can't save resource to empty path. Provide non-empty path or a Resource with \
             non-empty resource_path.",
        );
    }
    let (text, binary) = extensions(object)?;
    let extension = extension(path);
    let is_text = extension == text;
    if !is_text && !binary.contains(&&*extension) {
        return Ok(FILE_UNRECOGNIZED);
    }
    let local = system::localized(path)?;
    if flags & CHANGE_PATH != 0 {
        object.set_path(&local, false);
    }
    cache::seed_ids(string(path));
    let target = match system::to_write(path)? {
        Ok(target) => target,
        Err(error) if extension == "json" => {
            let code = "Condition \"err\" is true. Returning: err";
            return refused(error, code, &format!("Cannot save json '{path}'."));
        }
        Err(_) if is_text => {
            let why = format!("Cannot save file '{path}'.");
            let code = "Condition \"err\" is true. Returning: ERR_CANT_OPEN";
            return refused(CANT_OPEN, code, &why);
        }
        Err(error) => {
            let why = format!("Cannot create file '{path}'.");
            return refused(
                error,
                "Condition \"err != OK\" is true. Returning: err",
                &why,
            );
        }
    };
    let mut saver = Saver {
        path,
        local: local.clone(),
        flags,
        is_text,
        external: IndexMap::new(),
        saved: vec![],
        seen: HashSet::new(),
        strings: IndexSet::new(),
        compat: true,
        internal: RefCell::default(),
    };
    saver.find(resource, true, 0)?;
    let bytes = match (is_text, &object.native_data) {
        (true, _) => saver.text(object)?.into_bytes(),
        (_, Native::Json(json)) if extension == "json" => json.saved()?.into_bytes(),
        _ => {
            let content = saver.binary(object)?;
            match flags & COMPRESS {
                0 => content,
                _ => compress(&content),
            }
        }
    };
    std::fs::write(&target, bytes).with_context(|| format!("can't write {path}"))?;
    if flags & CHANGE_PATH != 0 {
        object.set_path(&own, false);
    }
    Ok(0)
}

struct Saver<'a> {
    /// As the script gives it, then in the project.
    path: &'a str,
    local: String,
    flags: i64,
    is_text: bool,
    /// The resources of other files, and the names they have here.
    external: IndexMap<Key, (Value, String)>,
    /// The resources of this file, each after those it needs.
    saved: Vec<Obj>,
    seen: HashSet<u64>,
    strings: IndexSet<Rc<str>>,
    compat: bool,
    /// The names of those already written in a text.
    internal: RefCell<HashMap<u64, Rc<str>>>,
}

/// The path of a resource or of a script.
fn path_of(value: &Value) -> Result<Rc<str>> {
    match value {
        Value::Object(o) => Ok(o.resource_path()),
        Value::Class(class) => {
            let path = class.resource_path();
            ensure!(
                !path.is_empty(),
                "saving the script of an inner class, or one without a file, is unsupported"
            );
            Ok(path.into())
        }
        _ => bail!("expected a resource"),
    }
}

/// The class that Godot writes for a resource of another file: the most
/// general one that loads the same files.
fn save_class(value: &Value) -> &str {
    let Value::Object(o) = value else {
        return "Script";
    };
    ["PackedScene", "Shader", "AudioStream"]
        .into_iter()
        .find(|class| o.is_native(class))
        .unwrap_or("Resource")
}

fn is_skipped(object: &Obj) -> bool {
    (object.metadata().iter()).any(|(name, value)| &**name == "_skip_save_" && value.truthy())
}

/// The script that a typed container has.
fn script_of(ty: &DataType) -> Result<Option<Value>> {
    match ty.kind {
        TypeKind::Class | TypeKind::Script => Ok(Some(Value::Class(vm::class_of(ty)?))),
        _ => Ok(None),
    }
}

/// The names of a path, then those of the property after it.
fn parts(path: &str) -> (Vec<&str>, Vec<&str>) {
    let (names, subnames) = path.split_once(':').unwrap_or((path, ""));
    let some = |part: &&str| !part.is_empty();
    (
        names.split('/').filter(some).collect(),
        subnames.split(':').filter(some).collect(),
    )
}

impl Saver<'_> {
    fn has(&self, flag: i64) -> bool {
        self.flags & flag != 0
    }

    /// Gives a place in the file to what a value needs.
    fn find(&mut self, value: &Value, main: bool, depth: usize) -> Result<()> {
        ensure!(
            depth < MAX_DEPTH,
            "saving values in each other {MAX_DEPTH} times is unsupported"
        );
        let depth = depth + 1;
        match value {
            Value::Object(o) if !o.freed.get() && o.is_native("Resource") => {
                if self.external.contains_key(&value.key()) || is_skipped(o) {
                    return Ok(());
                }
                if !main && !o.is_built_in() {
                    return self.find_external(value);
                }
                if !self.seen.insert(o.id) {
                    return Ok(());
                }
                extensions(o)?;
                ensure!(
                    !matches!(o.native_data, Native::Sound(_)) || o.kept_property("data").is_some(),
                    "saving a sound read from a WAV file is unsupported"
                );
                let mut properties = stored(o)?;
                if self.is_text {
                    properties.sort_by(|a, b| a.name.cmp(&b.name));
                }
                for property in properties {
                    self.find(&property.value, false, depth)?;
                }
                self.saved.push(o.clone());
            }
            Value::Class(_) if !self.external.contains_key(&value.key()) => {
                self.find_external(value)?;
            }
            Value::Array(a) => {
                if let Some(script) = a.ty.as_ref().map_or(Ok(None), |ty| script_of(ty))? {
                    self.find(&script, false, depth)?;
                }
                for item in &*a.items.borrow() {
                    self.find(item, false, depth)?;
                }
            }
            Value::Dict(d) => {
                for ty in d.ty.iter().flat_map(|ty| ty.iter()) {
                    if let Some(script) = script_of(ty)? {
                        self.find(&script, false, depth)?;
                    }
                }
                for (key, value) in d.map.borrow().values() {
                    self.find(key, false, depth)?;
                    self.find(value, false, depth)?;
                }
            }
            Value::Packed(T::PackedByteArray, a) if a.items.borrow().len() > SHORT_BYTES => {
                self.compat = false;
            }
            Value::Packed(T::PackedVector4Array, _) => self.compat = false,
            Value::Path(path) if !self.is_text => {
                let (names, subnames) = parts(path);
                for name in names.into_iter().chain(subnames) {
                    self.strings.insert(name.into());
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn find_external(&mut self, value: &Value) -> Result<()> {
        ensure!(
            !self.has(BUNDLE_RESOURCES),
            "putting the resources of other files in this one is unsupported"
        );
        if *path_of(value)? == *self.local {
            // The binary saver gives the folder.
            let path = match self.is_text {
                true => &self.local,
                false => folder(self.path),
            };
            let why = format!(
                "Circular reference to resource being saved found: '{path}' will be null next \
                 time it's loaded."
            );
            report(&why, "");
            return Ok(());
        }
        let id = match self.is_text {
            true => format!("{}_{}", self.external.len() + 1, new_id()),
            false => String::new(),
        };
        self.external.insert(value.key(), (value.clone(), id));
        Ok(())
    }

    /// Makes the names of the resources of this file different.
    fn name_again(&self, saved: &[Obj]) -> Result<HashSet<Rc<str>>> {
        let mut used = HashSet::new();
        for resource in saved.iter().filter(|r| r.is_built_in()) {
            let id = resource.unique_id();
            if !id.is_empty() && !used.insert(id) {
                resource.set_unique_id("")?;
            }
        }
        Ok(used)
    }
    /// The name of a resource in this file, which it gets now if it has none.
    fn name(&self, resource: &Obj, used: &mut HashSet<Rc<str>>) -> Result<Rc<str>> {
        if resource.unique_id().is_empty() {
            let id = loop {
                let id = format!("{}_{}", resource.native, new_id());
                if !used.contains(&*id) {
                    break id;
                }
            };
            resource.set_unique_id(&id)?;
            used.insert(id.into());
        }
        Ok(resource.unique_id())
    }
    fn take_path(&self, resource: &Obj, id: &str) {
        if self.has(REPLACE_SUBRESOURCE_PATHS) && self.path.starts_with("res://") {
            resource.set_path(&format!("{}::{id}", self.path), true);
        }
    }

    /// The properties that the file writes.
    fn properties(&self, resource: &Obj) -> Result<Vec<Stored>> {
        let omit = self.has(OMIT_EDITOR_PROPERTIES);
        let mut properties = stored(resource)?;
        properties.retain(|p| !(omit && p.name.starts_with("__editor")));
        Ok(properties)
    }

    // ---- Text ----

    fn text(&mut self, resource: &Obj) -> Result<String> {
        let scene = match &resource.native_data {
            Native::Scene(scene) if self.path.ends_with(".tscn") => Some(scene.borrow().clone()),
            _ => None,
        };
        if let Some(scene) = &scene {
            for node in &scene.state.nodes {
                if let Some(instance) = scene.state.instance(node)?
                    && !self.external.contains_key(&instance.key())
                {
                    let id = format!("{}_{}", self.external.len() + 1, new_id());
                    self.external.insert(instance.key(), (instance, id));
                }
            }
        }
        let mut out = match &scene {
            Some(_) => "[gd_scene ".to_owned(),
            None => format!("[gd_resource type=\"{}\" ", resource.native),
        };
        let class = resource.class.as_ref().and_then(|c| c.global_name());
        if let Some(class) = class.filter(|_| scene.is_none()) {
            out += &format!("script_class=\"{class}\" ");
        }
        out += &format!("format={}]\n\n", if self.compat { 3 } else { 4 });

        self.name_external()?;
        let mut external: Vec<_> = self.external.values().collect();
        external.sort_by(|(_, a), (_, b)| natural(a, b));
        for (value, id) in &external {
            out += &format!(
                "[ext_resource type=\"{}\" path=\"{}\" id=\"{id}\"]\n",
                save_class(value),
                path_of(value)?
            );
        }
        if !external.is_empty() {
            out.push('\n');
        }

        let (main, others) = self.saved.split_last().context("nothing to save")?;
        let mut used = self.name_again(others)?;
        for other in others {
            let id = self.name(other, &mut used)?;
            out += &format!("[sub_resource type=\"{}\" id=\"{id}\"]\n", other.native);
            self.take_path(other, &id);
            self.internal.borrow_mut().insert(other.id, id);
            self.write_properties(other, &mut out)?;
            out.push('\n');
        }
        match &scene {
            Some(scene) => self.write_scene(&scene.state, &mut out)?,
            None => {
                out.push_str("[resource]\n");
                self.write_properties(main, &mut out)?;
            }
        }
        Ok(out)
    }

    /// Keeps the names that the file gave to other files when it was read or
    /// saved before.
    fn name_external(&mut self) -> Result<()> {
        let mut used: HashSet<Rc<str>> = HashSet::new();
        for (value, id) in self.external.values_mut() {
            let known = cache::id_in(&self.local, &path_of(value)?);
            if !known.is_empty() && used.insert(known.clone()) {
                *id = known.to_string();
            } else {
                // The order found stays.
                id.truncate(id.find('_').map_or(0, |at| at + 1));
            }
        }
        for (value, id) in self.external.values_mut() {
            if used.contains(&**id) {
                continue;
            }
            let new = loop {
                let new = format!("{id}{}", new_id());
                if used.insert(new.as_str().into()) {
                    break new;
                }
            };
            cache::set_id_in(&self.local, &path_of(value)?, &new);
            *id = new;
        }
        Ok(())
    }

    fn value(&self, value: &Value) -> Result<String> {
        let encode = |value: &Value| self.reference(value);
        let writer = Writer {
            compat: self.compat,
            pretty: true,
            encode: Some(&encode),
        };
        writer.text(value)
    }

    /// `_write_resource`.
    fn reference(&self, value: &Value) -> Result<String> {
        let null = || Ok("null".into());
        if matches!(value, Value::Object(o) if is_skipped(o)) {
            return null();
        }
        if let Some((_, id)) = self.external.get(&value.key()) {
            return Ok(format!("ExtResource(\"{id}\")"));
        }
        let Value::Object(object) = value else {
            bail!("a script was not found before it was written")
        };
        if let Some(id) = self.internal.borrow().get(&object.id) {
            return Ok(format!("SubResource(\"{id}\")"));
        }
        if object.is_built_in() {
            return refused(
                "null".into(),
                "Method/function failed. Returning: \"null\"",
                "Resource was not pre cached for the resource section, bug?",
            );
        }
        // The resource refers to itself.
        ensure!(
            *object.resource_path() == *self.local,
            "a resource was not found before it was written"
        );
        null()
    }

    fn write_properties(&self, resource: &Obj, out: &mut String) -> Result<()> {
        for property in self.properties(resource)? {
            let null = property.kind == T::Object as i64 && !property.value.truthy();
            if property.is_default() || null {
                continue;
            }
            self.write_property(&property.name, &property.value, out)?;
        }
        Ok(())
    }
    fn write_property(&self, name: &str, value: &Value, out: &mut String) -> Result<()> {
        let value = self
            .value(value)
            .with_context(|| format!("the property {name}"))?;
        *out += &format!("{} = {value}\n", super::config::property_name(name));
        Ok(())
    }

    fn write_scene(&self, state: &State, out: &mut String) -> Result<()> {
        let ids = |ids: &[i64]| {
            let ids: Vec<_> = ids.iter().map(i64::to_string).collect();
            format!("PackedInt32Array({})", ids.join(", "))
        };
        let quoted = |names: &[Rc<str>]| {
            let names: Vec<_> = names.iter().map(|n| format!("\"{}\"", escape(n))).collect();
            names.join(", ")
        };
        for (i, node) in state.nodes.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            *out += &format!("[node name=\"{}\"", escape(&state.name(node.name)?));
            if node.class != super::state::INSTANTIATED {
                *out += &format!(" type=\"{}\"", state.name(node.class)?);
            }
            if let Some(parent) = state.parent(node)? {
                *out += &format!(" parent=\"{}\"", escape(&simplified(&parent)));
                let path = state.ids_to(node.parent);
                if !path.is_empty() {
                    *out += &format!(" parent_id_path={}", ids(path));
                }
            }
            if node.index >= 0 {
                *out += &format!(" index=\"{}\"", node.index);
            }
            if let Some(id) = state.ids.borrow().get(i).filter(|id| **id != 0) {
                *out += &format!(" unique_id={id}");
            }
            let paths: Vec<_> = (node.properties.iter())
                .filter(|(name, _)| name & FLAG != 0)
                .map(|(name, _)| state.name(name & !FLAG))
                .collect::<Result<_>>()?;
            if !paths.is_empty() {
                *out += &format!(" node_paths=PackedStringArray({})", quoted(&paths));
            }
            let mut groups: Vec<_> = (node.groups.iter())
                .map(|group| state.name(*group))
                .collect::<Result<_>>()?;
            if !groups.is_empty() {
                groups.sort();
                *out += &format!(" groups=[{}]", quoted(&groups));
            }
            if let Some(instance) = state.instance(node)? {
                *out += &format!(" instance={}", self.value(&instance)?);
            }
            out.push_str("]\n");
            for (name, value) in &node.properties {
                self.write_property(&state.name(name & !FLAG)?, &state.value(*value)?, out)?;
            }
        }
        for (i, link) in state.links.iter().enumerate() {
            if i == 0 {
                out.push('\n');
            }
            let path = |id: i64| Ok::<_, anyhow::Error>(escape(&simplified(&state.path(id)?)));
            *out += &format!(
                "[connection signal=\"{}\" from=\"{}\" to=\"{}\" method=\"{}\"",
                escape(&state.name(link.signal)?),
                path(link.from)?,
                path(link.to)?,
                escape(&state.name(link.method)?)
            );
            if link.flags != PERSIST {
                *out += &format!(" flags={}", link.flags);
            }
            if link.unbinds > 0 {
                *out += &format!(" unbinds={}", link.unbinds);
            }
            if !link.binds.is_empty() {
                let binds = link.binds.iter().map(|i| state.value(*i));
                let binds = super::value::array(binds.collect::<Result<_>>()?);
                *out += &format!(" binds= {}", self.value(&binds)?);
            }
            out.push_str("]\n");
        }
        for (i, path) in state.editable.iter().enumerate() {
            if i == 0 {
                out.push('\n');
            }
            *out += &format!("[editable path=\"{}\"]\n", escape(path));
        }
        Ok(())
    }

    // ---- Binary ----

    fn binary(&mut self, resource: &Obj) -> Result<Vec<u8>> {
        let mut out = Bytes::default();
        if !self.has(COMPRESS) {
            out.bytes.extend(b"RSRC");
        }
        let big_endian = self.has(SAVE_BIG_ENDIAN);
        out.word(big_endian.into());
        out.word(0);
        out.big_endian = big_endian;
        [4, 8, 6].into_iter().for_each(|word| out.word(word));
        out.string(&resource.native);
        out.long(0);
        // Resources have names, there are UIDs, and maybe the name of a class.
        let class = resource.class.as_ref().and_then(|c| c.global_name());
        out.word(1 | 2 | if class.is_some() { 8 } else { 0 });
        out.long(u64::MAX);
        if let Some(class) = class {
            out.string(&class);
        }
        (0..11).for_each(|_| out.word(0));

        let mut contents = vec![];
        for resource in self.saved.clone() {
            let mut properties = vec![];
            for property in self.properties(&resource)? {
                let (name, _) = self.strings.insert_full(property.name.clone());
                if !property.is_default() {
                    properties.push((name as u32, property.value));
                }
            }
            contents.push((resource, properties));
        }
        out.word(self.strings.len() as u32);
        self.strings.iter().for_each(|s| out.string(s));

        out.word(self.external.len() as u32);
        for (value, _) in self.external.values() {
            out.string(save_class(value));
            let path = path_of(value)?;
            out.string(&match self.has(RELATIVE_PATHS) {
                true => path_to_file(folder(self.path), &path),
                false => path.to_string(),
            });
            out.long(u64::MAX);
        }

        out.word(self.saved.len() as u32);
        let mut used = self.name_again(&self.saved)?;
        let mut places = vec![];
        let mut indices = HashMap::new();
        for resource in &self.saved {
            if resource.is_built_in() {
                let id = self.name(resource, &mut used)?;
                out.string(&format!("local://{id}"));
                self.take_path(resource, &id);
            } else {
                out.string(&resource.resource_path());
            }
            places.push(out.bytes.len());
            out.long(0);
            indices.insert(resource.id, indices.len() as u32);
        }
        for ((resource, properties), place) in contents.iter().zip(places) {
            let mut offset = (out.bytes.len() as u64).to_le_bytes();
            if big_endian {
                offset.reverse();
            }
            out.bytes[place..place + 8].copy_from_slice(&offset);
            out.string(&resource.native);
            out.word(properties.len() as u32);
            for (name, value) in properties {
                out.word(*name);
                self.write(value, &indices, &mut out)?;
            }
        }
        out.bytes.extend(b"RSRC");
        Ok(out.bytes)
    }

    /// `write_variant`.
    fn write(&self, value: &Value, indices: &HashMap<u64, u32>, out: &mut Bytes) -> Result<()> {
        match value {
            Value::Nil => out.word(1),
            Value::Bool(b) => out.words([2, (*b).into()]),
            Value::Int(i) => match i32::try_from(*i) {
                Ok(i) => out.words([3, i as u32]),
                Err(_) => {
                    out.word(40);
                    out.long(*i as u64);
                }
            },
            Value::Float(f) if f64::from(*f as f32) == *f => {
                out.word(4);
                out.single(*f);
            }
            Value::Float(f) => {
                out.word(41);
                out.long(f.to_bits());
            }
            Value::Str(s) => {
                out.word(5);
                out.string(s);
            }
            Value::Name(s) => {
                out.word(44);
                out.string(s);
            }
            Value::Path(path) => {
                let (names, subnames) = parts(path);
                out.word(22);
                out.half(names.len() as u16);
                let absolute = if path.starts_with('/') { 0x8000 } else { 0 };
                out.half(subnames.len() as u16 | absolute);
                for name in names.into_iter().chain(subnames) {
                    match self.strings.get_index_of(name) {
                        Some(index) => out.word(index as u32),
                        None => {
                            out.word((name.len() as u32 + 1) | 0x8000_0000);
                            out.characters(name);
                        }
                    }
                }
            }
            Value::Math(t, c) => {
                out.word(math_kind(*t)?);
                let (_, integers) = components(*t).context("expected a math type")?;
                let c = match t {
                    T::Basis | T::Transform3D => rows(c),
                    _ => c.to_vec(),
                };
                for c in c {
                    match integers {
                        true => out.word(c as i32 as u32),
                        false => out.single(c),
                    }
                }
            }
            Value::Array(a) => {
                let items = a.items.borrow();
                out.words([30, items.len() as u32]);
                for item in &*items {
                    self.write(item, indices, out)?;
                }
            }
            Value::Dict(d) => {
                let map = d.map.borrow();
                out.words([26, map.len() as u32]);
                for (key, value) in map.values() {
                    self.write(key, indices, out)?;
                    self.write(value, indices, out)?;
                }
            }
            Value::Packed(t, a) => write_packed(*t, &a.items.borrow(), out)?,
            Value::Empty(T::Object) => out.words([24, 0]),
            Value::Rid(_) | Value::Empty(T::Rid) => {
                warn("Can't save RIDs.");
                out.words([23, 0]);
            }
            Value::Empty(T::Signal) | Value::Signal(..) => {
                warn("Can't save Signals.");
                out.word(43);
            }
            Value::Empty(_) | Value::Callable(_) => {
                warn("Can't save Callables.");
                out.word(42);
            }
            Value::Object(o) if o.freed.get() || !o.is_native("Resource") || is_skipped(o) => {
                out.words([24, 0]);
            }
            Value::Object(o) if o.is_built_in() => match indices.get(&o.id) {
                Some(index) => out.words([24, 2, *index]),
                None => bail!("a resource was not found before it was written"),
            },
            Value::Object(_) | Value::Class(_) => {
                // One that refers to itself gets the first number.
                let index = self.external.get_index_of(&value.key()).unwrap_or(0);
                out.words([24, 3, index as u32]);
            }
            Value::Native(_) => out.words([24, 0]),
        }
        Ok(())
    }
}

#[derive(Default)]
struct Bytes {
    bytes: Vec<u8>,
    big_endian: bool,
}

impl Bytes {
    fn put<const N: usize>(&mut self, mut bytes: [u8; N]) {
        if self.big_endian {
            bytes.reverse();
        }
        self.bytes.extend(bytes);
    }
    fn half(&mut self, n: u16) {
        self.put(n.to_le_bytes());
    }
    fn word(&mut self, n: u32) {
        self.put(n.to_le_bytes());
    }
    fn words<const N: usize>(&mut self, words: [u32; N]) {
        words.into_iter().for_each(|word| self.word(word));
    }
    fn long(&mut self, n: u64) {
        self.put(n.to_le_bytes());
    }
    fn single(&mut self, n: f64) {
        self.put((n as f32).to_le_bytes());
    }
    fn characters(&mut self, s: &str) {
        self.bytes.extend(s.as_bytes());
        self.bytes.push(0);
    }
    fn string(&mut self, s: &str) {
        self.word(s.len() as u32 + 1);
        self.characters(s);
    }
}

fn math_kind(t: T) -> Result<u32> {
    Ok(match t {
        T::Vector2 => 10,
        T::Rect2 => 11,
        T::Vector3 => 12,
        T::Plane => 13,
        T::Quaternion => 14,
        T::Aabb => 15,
        T::Basis => 16,
        T::Transform3D => 17,
        T::Transform2D => 18,
        T::Color => 20,
        T::Vector2i => 45,
        T::Rect2i => 46,
        T::Vector3i => 47,
        T::Vector4 => 50,
        T::Vector4i => 51,
        T::Projection => 52,
        _ => bail!("expected a math type"),
    })
}

fn write_packed(t: T, items: &[Value], out: &mut Bytes) -> Result<()> {
    let kind = match t {
        T::PackedByteArray => 31,
        T::PackedInt32Array => 32,
        T::PackedFloat32Array => 33,
        T::PackedStringArray => 34,
        T::PackedVector3Array => 35,
        T::PackedColorArray => 36,
        T::PackedVector2Array => 37,
        T::PackedInt64Array => 48,
        T::PackedFloat64Array => 49,
        T::PackedVector4Array => 53,
        _ => bail!("expected a packed array"),
    };
    out.words([kind, items.len() as u32]);
    for item in items {
        match (packed_element(t), item) {
            ((_, 1), _) => out.bytes.push(item.to_int()? as u8),
            ((T::Int, 4), _) => out.word(item.to_int()? as u32),
            ((T::Int, _), _) => out.long(item.to_int()? as u64),
            ((T::Float, 4), _) => out.single(item.to_float()?),
            ((T::Float, _), _) => out.long(item.to_float()?.to_bits()),
            ((T::String, _), _) => out.string(&item.to_text()?),
            (_, Value::Math(_, c)) => c.iter().for_each(|c| out.single(*c)),
            _ => bail!("expected a vector"),
        }
    }
    if t == T::PackedByteArray {
        out.bytes.extend(std::iter::repeat_n(
            0,
            items.len().next_multiple_of(4) - items.len(),
        ));
    }
    Ok(())
}

/// `FileAccessCompressed`.
fn compress(content: &[u8]) -> Vec<u8> {
    // There is a last block even when it is empty.
    let blocks: Vec<_> = (0..content.len() / BLOCK + 1)
        .map(|i| {
            let block = &content[i * BLOCK..content.len().min((i + 1) * BLOCK)];
            compress_to_vec(block, CompressionLevel::Fastest)
        })
        .collect();
    let mut out = Bytes::default();
    out.bytes.extend(b"RSCC");
    out.words([ZSTD, BLOCK as u32, content.len() as u32]);
    blocks.iter().for_each(|b| out.word(b.len() as u32));
    blocks.iter().for_each(|b| out.bytes.extend(b));
    out.bytes.extend(b"RSCC");
    out.bytes
}

// ---- Paths and names ----

/// `String::get_base_dir`, for a path in the project or for the user.
fn folder(path: &str) -> &str {
    let start = path.find("://").map_or(0, |at| at + 3);
    match path[start..].rfind('/') {
        Some(at) => &path[..start + at],
        None => &path[..start],
    }
}

/// `String::path_to_file`, from a folder.
fn path_to_file(from: &str, path: &str) -> String {
    let to = folder(path);
    let split = |path: &str| -> Option<(String, Vec<String>)> {
        let (root, rest) = path.split_once("://")?;
        let rest = rest.trim_end_matches('/');
        Some((root.into(), rest.split('/').map(str::to_owned).collect()))
    };
    let (Some((root, from)), Some((other, to))) = (split(from), split(to)) else {
        return path.to_owned();
    };
    if root != other {
        return path.to_owned();
    }
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut relative = "../".repeat(from.len() - common);
    for folder in &to[common..] {
        relative += &format!("{folder}/");
    }
    if relative.is_empty() {
        relative = "./".into();
    }
    relative + path.rsplit('/').next().unwrap_or_default()
}

/// `String::naturalnocasecmp_to`, for the names of resources.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) else {
            return a.len().cmp(&b.len());
        };
        let order = match (x.is_ascii_digit(), y.is_ascii_digit()) {
            (true, true) => {
                let number = |s: &mut &str| {
                    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
                    let digits = s[..end].trim_start_matches('0').to_owned();
                    *s = &s[end..];
                    (digits.len(), digits)
                };
                number(&mut a).cmp(&number(&mut b))
            }
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => {
                (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
                x.to_ascii_uppercase().cmp(&y.to_ascii_uppercase())
            }
        };
        if order.is_ne() {
            return order;
        }
    }
}

/// The `CacheMode` of `ResourceLoader.load`.
pub fn mode(mode: i64) -> Result<Mode> {
    Ok(match mode {
        0 => Mode::Ignore,
        1 => Mode::Reuse,
        2 => Mode::Replace,
        _ => bail!("loading again what a resource refers to is unsupported"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_by_their_numbers() {
        let mut names = ["10_a", "2_b", "2_A", "Shader", "01_z", "1_b"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["1_b", "01_z", "2_A", "2_b", "10_a", "Shader"]);
    }

    #[test]
    fn relative_paths_are_those_of_godot() {
        for (from, to, expected) in [
            ("res://", "res://a.tres", "./a.tres"),
            ("res://a", "res://a/b.tres", "./b.tres"),
            ("res://a", "res://a/c/b.tres", "c/b.tres"),
            ("user://", "res://a.tres", "res://a.tres"),
        ] {
            assert_eq!(path_to_file(from, to), expected, "{from} {to}");
        }
    }

    #[test]
    fn a_compressed_file_reads_back() {
        for len in [0, 10, BLOCK, BLOCK + 1, 3 * BLOCK] {
            let content: Vec<u8> = (0..len).map(|i| (i * i % 251) as u8).collect();
            let file = compress(&content);
            assert_eq!(
                super::super::binary::decompress(&file[4..]).unwrap(),
                content
            );
        }
    }
}
