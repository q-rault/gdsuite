//! Text scenes and resources. Every section, field and property it meets is
//! either applied or refused.
use super::{
    binary,
    object::{Native, Obj},
    ops, system,
    value::{Callable, Dict, Value, array, math, text},
    vm,
};
use crate::project;
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use gdsyntax::resource::{self, AstNode, Section, Value as Written};
use std::{collections::HashMap, rc::Rc};

pub struct Scene {
    /// Empty for a scene inside another file.
    path: Rc<str>,
    nodes: Vec<Entry>,
    connections: Vec<Connection>,
}

/// One `[node]`.
struct Entry {
    name: String,
    class: Option<String>,
    parent: Option<String>,
    instance: Option<Rc<Scene>>,
    script: Option<Value>,
    properties: Vec<(String, Value)>,
    /// The properties that name a node by its path.
    paths: Vec<String>,
    groups: Vec<Value>,
    index: Option<i64>,
}

struct Connection {
    signal: String,
    from: String,
    to: String,
    method: String,
    flags: i64,
    unbinds: usize,
    binds: Vec<Value>,
}

const PERSIST: i64 = 2;

/// The sections of one file, and the resources they refer to by id.
struct File {
    path: String,
    external: HashMap<String, Value>,
    internal: HashMap<String, Value>,
}

fn fields(section: &Section, allowed: &[&str]) -> Result<()> {
    for field in section.header().context("missing header")?.fields() {
        let name = field.name().context("missing field name")?;
        ensure!(
            allowed.contains(&name.as_str()),
            "unsupported field {name} in [{}]",
            section.name().unwrap_or_default()
        );
    }
    Ok(())
}
fn required(section: &Section, name: &str) -> Result<String> {
    section
        .field_str(name)
        .with_context(|| format!("[{}] has no {name}", section.name().unwrap_or_default()))
}

/// A value that refers to no resource.
pub fn written(v: &Written) -> Result<Value> {
    let file = File {
        path: String::new(),
        external: HashMap::new(),
        internal: HashMap::new(),
    };
    file.value(v)
}

impl File {
    fn value(&self, v: &Written) -> Result<Value> {
        if v.is_null() {
            return Ok(Value::Nil);
        }
        if let Some(b) = v.as_bool() {
            return Ok(Value::Bool(b));
        }
        if let Some(i) = v.as_int() {
            return Ok(Value::Int(i));
        }
        if let Some(f) = v.as_float() {
            return Ok(Value::Float(f));
        }
        if let Some(s) = v.as_str() {
            let written = v.syntax().text().to_string();
            return Ok(if written.trim_start().starts_with('&') {
                Value::Name(s.into())
            } else {
                text(s)
            });
        }
        if let Some(id) = v.ext_resource_id() {
            return self.resource(&self.external, &id);
        }
        if let Some(id) = v.sub_resource_id() {
            return self.resource(&self.internal, &id);
        }
        let values = |items: Vec<Written>| -> Result<Vec<Value>> {
            items.iter().map(|i| self.value(i)).collect()
        };
        let Some(name) = v.constructor() else {
            let written = v.syntax().text().to_string();
            return if written.trim_start().starts_with('[') {
                values(v.items()).map(array)
            } else if written.trim_start().starts_with('{') {
                self.dictionary(v)
            } else {
                bail!("unsupported value {written}")
            };
        };
        // The declared type of the property gives the elements theirs.
        match name.as_str() {
            "Array" => return values(v.items()).map(array),
            "Dictionary" => return self.dictionary(v),
            _ => {}
        }
        let t = T::from_name(&name).with_context(|| format!("unsupported value {name}(...)"))?;
        let args = values(v.items())?;
        match t {
            T::PackedStringArray
            | T::PackedByteArray
            | T::PackedInt32Array
            | T::PackedInt64Array
            | T::PackedFloat32Array
            | T::PackedFloat64Array => {
                ensure!(
                    t != T::PackedByteArray || args.iter().all(|a| matches!(a, Value::Int(_))),
                    "base64 bytes are unsupported"
                );
                array(args).cast(t)
            }
            T::PackedVector2Array | T::PackedVector3Array | T::PackedColorArray => {
                let (element, size) = match t {
                    T::PackedVector2Array => (T::Vector2, 2),
                    T::PackedVector3Array => (T::Vector3, 3),
                    _ => (T::Color, 4),
                };
                let items = args
                    .chunks(size)
                    .map(|c| ops::construct(element, c.to_vec()))
                    .collect::<Result<_>>()?;
                array(items).cast(t)
            }
            // Files have rows where values have columns.
            T::Basis | T::Transform3D => {
                let n = args
                    .iter()
                    .map(Value::to_float)
                    .collect::<Result<Vec<_>>>()?;
                ensure!(
                    n.len() == if t == T::Basis { 9 } else { 12 },
                    "invalid {name}"
                );
                let columns = (0..3).flat_map(|c| [n[c], n[c + 3], n[c + 6]]);
                Ok(math(t, columns.chain(n[9..].iter().copied())))
            }
            T::Projection | T::Object | T::Callable | T::Signal | T::Rid => {
                bail!("unsupported value {name}(...)")
            }
            _ => ops::construct(t, args),
        }
    }

    fn dictionary(&self, v: &Written) -> Result<Value> {
        let dict = Dict::default();
        for entry in v.entries() {
            let key = self.value(&entry.key().context("missing key")?)?;
            dict.set(key, self.value(&entry.value().context("missing value")?)?)?;
        }
        Ok(Value::Dict(dict.into()))
    }

    fn resource(&self, found: &HashMap<String, Value>, id: &str) -> Result<Value> {
        found
            .get(id)
            .cloned()
            .with_context(|| format!("unknown resource id {id}"))
    }

    fn properties(&self, section: &Section) -> Result<Vec<(String, Value)>> {
        section
            .properties()
            .map(|p| {
                let key = p.key();
                let value = self
                    .value(&p.value().context("missing property value")?)
                    .with_context(|| format!("property {key}"))?;
                Ok((key, value))
            })
            .collect()
    }

    /// Reads an `[ext_resource]` or a `[sub_resource]`.
    fn add(&mut self, section: &Section) -> Result<bool> {
        match section.name().as_deref() {
            Some("ext_resource") => {
                fields(section, &["type", "path", "id", "uid"])?;
                let path = required(section, "path")?;
                let uid = section.field_str("uid");
                let uid = uid.and_then(|uid| project::uid(uid.strip_prefix("uid://")?));
                let resource = external(&self.path, &path, uid)?;
                self.external.insert(required(section, "id")?, resource);
            }
            Some("sub_resource") => {
                fields(section, &["type", "id"])?;
                let id = required(section, "id")?;
                let path = format!("{}::{id}", self.path);
                let object = match vm::cached(&path) {
                    Some(known) => known,
                    None => {
                        let class = required(section, "type")?;
                        make(&class, &path, self.properties(section)?)?
                    }
                };
                self.internal.insert(id, Value::Object(object));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn node(&self, section: &Section) -> Result<Entry> {
        fields(
            section,
            &[
                "name",
                "type",
                "parent",
                "instance",
                "groups",
                "index",
                "node_paths",
                "unique_id",
            ],
        )?;
        let list = |field: &str| -> Result<Vec<Value>> {
            match section.field(field) {
                Some(v) => self.value(&v)?.items().context("expected a list"),
                None => Ok(vec![]),
            }
        };
        let instance = match section.field("instance") {
            Some(v) => match self.value(&v)? {
                Value::Object(o) => match &o.native_data {
                    Native::Scene(scene) => Some(scene.clone()),
                    _ => bail!("expected a scene to instance"),
                },
                _ => bail!("expected a scene to instance"),
            },
            None => None,
        };
        let mut properties = self.properties(section)?;
        let script = properties
            .iter()
            .position(|(key, _)| key == "script")
            .map(|at| properties.remove(at).1);
        Ok(Entry {
            name: required(section, "name")?,
            class: section.field_str("type"),
            parent: section.field_str("parent"),
            instance,
            script,
            properties,
            paths: list("node_paths")?
                .iter()
                .map(|p| Ok(p.to_text()?.to_string()))
                .collect::<Result<_>>()?,
            groups: list("groups")?,
            // Written as a string.
            index: match section.field("index") {
                Some(v) => Some(
                    v.as_int()
                        .or_else(|| v.as_str()?.parse().ok())
                        .context("invalid node index")?,
                ),
                None => None,
            },
        })
    }

    fn connection(&self, section: &Section) -> Result<Connection> {
        fields(
            section,
            &[
                "signal", "from", "to", "method", "flags", "unbinds", "binds",
            ],
        )?;
        let number = |name: &str, default| {
            section
                .field(name)
                .map_or(Ok(default), |v| v.as_int().context("expected a number"))
        };
        Ok(Connection {
            signal: required(section, "signal")?,
            from: required(section, "from")?,
            to: required(section, "to")?,
            method: required(section, "method")?,
            flags: number("flags", PERSIST)?,
            unbinds: usize::try_from(number("unbinds", 0)?)?,
            binds: match section.field("binds") {
                Some(v) => self.value(&v)?.items().context("expected a list")?,
                None => vec![],
            },
        })
    }
}

/// An object of an engine class, with the script a file gives it.
fn create(class: &str, script: Option<&Value>) -> Result<Obj> {
    match script {
        Some(Value::Class(script)) => vm::instantiate_as(class, script, vec![]),
        Some(Value::Nil) | None => Ok(Obj::new(class, None)),
        _ => bail!("expected a script"),
    }
}

/// A resource of this class with the properties of a file, in their order.
pub fn make(class: &str, path: &str, mut properties: Vec<(String, Value)>) -> Result<Obj> {
    let mut take = |name: &str| {
        let at = properties.iter().position(|(key, _)| key == name)?;
        Some(properties.remove(at).1)
    };
    let script = take("script");
    let object = match class {
        "AudioStreamWAV" | "PackedScene" => {
            ensure!(
                matches!(script, Some(Value::Nil) | None),
                "a {class} with a script is unsupported"
            );
            let data = match class {
                "PackedScene" => {
                    let bundle = take("_bundled").context("the scene is empty")?;
                    Native::Scene(Scene::unbundle(path, &bundle)?.into())
                }
                _ => Native::Sound(super::canvas::wave(&std::mem::take(&mut properties))?),
            };
            Obj::with(class, None, data)
        }
        "Resource" => create(class, script.as_ref())?,
        _ => bail!("the resource class {class} is unsupported"),
    };
    object.set_native_property("resource_path", text(path))?;
    if path.contains("::") {
        vm::cache(path, &object);
    }
    for (key, value) in properties {
        ensure!(
            key != "resource_local_to_scene" || !value.truthy(),
            "resources local to a scene are unsupported"
        );
        assign(&object, &key, value)?;
    }
    Ok(object)
}

/// The numbers of a bundled scene, one after the other.
struct Numbers(std::vec::IntoIter<Value>);
impl Numbers {
    fn next(&mut self) -> Result<i64> {
        self.0.next().context("the scene is truncated")?.to_int()
    }
}

/// What a bundled scene refers to by number.
struct Bundle {
    names: Vec<Value>,
    variants: Vec<Value>,
    node_paths: Vec<Value>,
    /// The path of each node read so far.
    places: Vec<String>,
}
impl Bundle {
    fn of(items: &[Value], index: i64) -> Result<&Value> {
        let found = usize::try_from(index).ok().and_then(|i| items.get(i));
        found.with_context(|| format!("the scene has no item {index}"))
    }
    fn name(&self, index: i64) -> Result<String> {
        Ok(Self::of(&self.names, index)?.to_text()?.to_string())
    }
    fn variant(&self, index: i64) -> Result<Value> {
        Self::of(&self.variants, index).cloned()
    }
    /// The path of a node, which a flag gives in place of its number.
    fn place(&self, id: i64) -> Result<String> {
        if id & IS_PATH != 0 {
            let path = Self::of(&self.node_paths, id & ID)?;
            return Ok(path.to_text()?.to_string());
        }
        let place = usize::try_from(id).ok().and_then(|i| self.places.get(i));
        place.cloned().with_context(|| format!("unknown node {id}"))
    }
}

const IS_PATH: i64 = 1 << 30;
/// The same flag on the scene of a node, and on the name of a property.
const IS_PLACEHOLDER: i64 = IS_PATH;
const IS_NODE: i64 = IS_PATH;
const ID: i64 = (1 << 24) - 1;
/// The type of a node that another scene makes.
const INSTANTIATED: i64 = 0x7FFF_FFFF;
const NAME_BITS: u32 = 18;

impl Scene {
    /// The scene that a PackedScene keeps in `_bundled`.
    fn unbundle(path: &str, bundle: &Value) -> Result<Self> {
        let Value::Dict(fields) = bundle else {
            bail!("expected a dictionary in _bundled")
        };
        let field = |name: &str| fields.get(&text(name));
        let number = |name: &str, default: Option<i64>| match field(name) {
            Some(v) => v.to_int(),
            None => default.with_context(|| format!("the scene has no {name}")),
        };
        let list = |name: &str| match field(name) {
            Some(v) => v
                .items()
                .with_context(|| format!("expected a list in {name}")),
            None => Ok(vec![]),
        };
        let version = number("version", Some(1))?;
        ensure!(
            (1..=3).contains(&version),
            "the version {version} of scenes is unsupported"
        );
        let base = number("base_scene", Some(-1))?;
        let mut bundle = Bundle {
            names: list("names")?,
            variants: list("variants")?,
            node_paths: list("node_paths")?,
            places: vec![],
        };
        let mut scene = Self {
            path: if path.contains("::") { "" } else { path }.into(),
            nodes: vec![],
            connections: vec![],
        };
        let mut numbers = Numbers(list("nodes")?.into_iter());
        for i in 0..number("node_count", None)? {
            let node = bundle.node(&mut numbers, if i == 0 { base } else { -1 })?;
            scene.nodes.push(node);
        }
        ensure!(!scene.nodes.is_empty(), "the scene has no root node");
        let mut numbers = Numbers(list("conns")?.into_iter());
        for _ in 0..number("conn_count", None)? {
            scene.connections.push(Connection {
                from: bundle.place(numbers.next()?)?,
                to: bundle.place(numbers.next()?)?,
                signal: bundle.name(numbers.next()?)?,
                method: bundle.name(numbers.next()?)?,
                flags: numbers.next()?,
                binds: (0..numbers.next()?)
                    .map(|_| bundle.variant(numbers.next()?))
                    .collect::<Result<_>>()?,
                unbinds: match version {
                    3 => usize::try_from(numbers.next()?)?,
                    _ => 0,
                },
            });
        }
        Ok(scene)
    }
}

impl Bundle {
    /// Reads the next node. `base` is the scene that the root inherits.
    fn node(&mut self, numbers: &mut Numbers, base: i64) -> Result<Entry> {
        let (parent, owner) = (numbers.next()?, numbers.next()?);
        let class = numbers.next()?;
        let name = numbers.next()? as u32;
        let instance = numbers.next()?;
        let index = i64::from(name >> NAME_BITS) - 1;
        let name = self.name(i64::from(name & ((1 << NAME_BITS) - 1)))?;
        let is_root = self.places.is_empty();
        ensure!(
            (parent == -1) == is_root,
            "only the first node of a scene is its root"
        );
        let instance = if base >= 0 { base } else { instance };
        let class = match class {
            INSTANTIATED => None,
            _ if base >= 0 => None,
            class => Some(self.name(class)?),
        };
        ensure!(
            owner
                == if is_root || (class.is_none() && instance < 0) {
                    -1
                } else {
                    0
                },
            "the owner of the node {name} is unsupported"
        );
        let instance = match instance {
            ..0 => None,
            _ if instance & IS_PLACEHOLDER != 0 => {
                bail!("the placeholder {name} of a scene is unsupported")
            }
            instance => match self.variant(instance)? {
                Value::Object(ref o) if let Native::Scene(scene) = &o.native_data => {
                    Some(scene.clone())
                }
                _ => bail!("expected a scene to instance"),
            },
        };
        let parent = match is_root {
            true => None,
            false => Some(self.place(parent)?),
        };
        self.places.push(match parent.as_deref() {
            None => ".".into(),
            Some("." | "") => name.clone(),
            Some(parent) => format!("{parent}/{name}"),
        });
        let (mut script, mut properties, mut paths) = (None, vec![], vec![]);
        for _ in 0..numbers.next()? {
            let (key, value) = (numbers.next()?, self.variant(numbers.next()?)?);
            let is_node = key & IS_NODE != 0;
            let key = self.name(key & !IS_NODE)?;
            if key == "script" {
                script = Some(value);
                continue;
            }
            if is_node {
                paths.push(key.clone());
            }
            properties.push((key, value));
        }
        Ok(Entry {
            name,
            class,
            parent,
            instance,
            script,
            properties,
            paths,
            groups: (0..numbers.next()?)
                .map(|_| {
                    self.name(numbers.next()?)
                        .map(|group| Value::Name(group.as_str().into()))
                })
                .collect::<Result<_>>()?,
            index: (index >= 0).then_some(index),
        })
    }
}

/// `Object.set`, as loaders call it. A property neither the class nor the
/// script has is ignored, as in Godot.
fn assign(object: &Obj, key: &str, value: Value) -> Result<()> {
    if let Some(name) = key.strip_prefix("metadata/") {
        object.set_meta(name, value);
        return Ok(());
    }
    // Every instance gets its own arrays and dictionaries.
    let value = match value {
        Value::Array(_) | Value::Dict(_) => super::builtins::duplicate(&value, false)?,
        value => value,
    };
    if let Some(ty) = object.class.as_ref().and_then(|c| c.variable_type(key)) {
        // A file can leave out the type of the elements. A value of another
        // type is ignored.
        let value = match &value {
            Value::Array(a) if a.ty.is_none() => value.convert(ty),
            Value::Dict(d) if d.ty.is_none() => value.convert(ty),
            _ => Ok(value),
        };
        return value
            .and_then(|value| vm::try_set_member(object, key, value))
            .with_context(|| format!("property {key}"));
    }
    object
        .set_native_property(key, value)
        .with_context(|| format!("property {key}"))?;
    Ok(())
}

/// The extensions of the classes Godot saves in its binary format.
const BINARY: [&str; 24] = [
    "anim",
    "atlastex",
    "curvetex",
    "dpitex",
    "fontdata",
    "lmbake",
    "material",
    "mesh",
    "meshlib",
    "meshtex",
    "mp3str",
    "multimesh",
    "occ",
    "oggvorbisstr",
    "phymat",
    "repl",
    "res",
    "sample",
    "scn",
    "shape",
    "stylebox",
    "tex",
    "theme",
    "translation",
];
/// Those of its other loaders, but for text scenes and resources.
const OTHERS: [&str; 22] = [
    "ccube",
    "ccubearray",
    "crt",
    "ctex",
    "ctex3d",
    "ctexarray",
    "dds",
    "gd",
    "gdc",
    "gdextension",
    "gdshader",
    "gdshaderinc",
    "image",
    "json",
    "key",
    "ktx",
    "ktx2",
    "mo",
    "ogv",
    "po",
    "pub",
    "stex",
];

fn extension(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, e)| e)
}
pub fn is_text(path: &str) -> bool {
    matches!(extension(path), "tscn" | "tres")
}
pub fn is_binary(path: &str) -> bool {
    BINARY.contains(&extension(path))
}
/// Whether Godot loads files with this extension that it didn't import.
pub fn is_recognized(path: &str) -> bool {
    is_text(path) || is_binary(path) || OTHERS.contains(&extension(path))
}

/// The resource a file refers to. Its UID comes first, when it is known.
pub fn external(from: &str, path: &str, uid: Option<u64>) -> Result<Value> {
    match uid.and_then(system::with_uid) {
        Some(path) => vm::load(&path),
        None => vm::load(&gdanalyzer::project::resolve_path(from, path)),
    }
}

pub fn load(path: &str) -> Result<Obj> {
    let file = &*system::remapped(path)?;
    let object = match extension(file) {
        "tscn" => {
            let scene = read_scene(path, file)?;
            Obj::with("PackedScene", None, Native::Scene(scene.into()))
        }
        "tres" => read_resource(path, file)?,
        _ if is_binary(file) => binary::read(path, &system::read_bytes(file)?)?,
        "gdshader" => Obj::with("Shader", None, Native::Shader(shader_mode(file)?)),
        "wav" => Obj::with(
            "AudioStreamWAV",
            None,
            Native::Sound(crate::wav::import(&system::read_bytes(file)?)?),
        ),
        _ => bail!("loading {file} is unsupported"),
    };
    object.set_native_property("resource_path", text(path))?;
    Ok(object)
}

fn sections(path: &str, kind: &str) -> Result<Vec<Section>> {
    let parsed = resource::parse(system::read_text(path)?);
    ensure!(
        !parsed.has_errors(),
        "invalid {path}: {:?}",
        parsed.errors()
    );
    let sections: Vec<_> = parsed.file().sections().collect();
    let header = sections.first().context("the file is empty")?;
    ensure!(
        header.name().as_deref() == Some(kind)
            && matches!(header.field("format").and_then(|v| v.as_int()), Some(3 | 4)),
        "{path} is not a {kind} of format 3 or 4"
    );
    fields(
        header,
        &["type", "script_class", "load_steps", "format", "uid"],
    )?;
    Ok(sections)
}

/// Reads the text resource at `path`, whose content is in `file`.
fn read_resource(path: &str, file: &str) -> Result<Obj> {
    let sections = sections(file, "gd_resource")?;
    let class = required(&sections[0], "type")?;
    let mut file = File {
        path: path.into(),
        external: HashMap::new(),
        internal: HashMap::new(),
    };
    let mut object = None;
    for section in &sections[1..] {
        if section.name().as_deref() == Some("resource") && object.is_none() {
            // It gets its path once it has its properties.
            object = Some(make(&class, "", file.properties(section)?)?);
        } else {
            ensure!(
                file.add(section)?,
                "unsupported section [{}] in {path}",
                section.name().unwrap_or_default()
            );
        }
    }
    object.with_context(|| format!("{path} has no [resource]"))
}

fn read_scene(path: &str, file: &str) -> Result<Scene> {
    let sections = sections(file, "gd_scene")?;
    let mut file = File {
        path: path.into(),
        external: HashMap::new(),
        internal: HashMap::new(),
    };
    let mut scene = Scene {
        path: path.into(),
        nodes: vec![],
        connections: vec![],
    };
    for section in &sections[1..] {
        match section.name().as_deref() {
            Some("node") => {
                let node = file.node(section)?;
                ensure!(
                    node.parent.is_none() == scene.nodes.is_empty(),
                    "only the first node of {path} is its root"
                );
                scene.nodes.push(node);
            }
            Some("connection") => scene.connections.push(file.connection(section)?),
            // Only the editor uses it.
            Some("editable") => {}
            _ => ensure!(
                file.add(section)?,
                "unsupported section [{}] in {path}",
                section.name().unwrap_or_default()
            ),
        }
    }
    ensure!(!scene.nodes.is_empty(), "{path} has no root node");
    Ok(scene)
}

fn shader_mode(path: &str) -> Result<i64> {
    let source = system::read_text(path)?;
    let declaration = source.split_once(';').context("missing shader type")?.0;
    let words: Vec<_> = declaration.split_whitespace().collect();
    Ok(match words.as_slice() {
        ["shader_type", "spatial"] => 0,
        ["shader_type", "canvas_item"] => 1,
        _ => bail!("unsupported shader declaration"),
    })
}

impl Scene {
    pub fn instantiate(&self) -> Result<Obj> {
        self.make(None)
    }

    /// An instance, for itself or for a scene that inherits this one.
    fn make(&self, heir: Option<&mut Vec<(Obj, String, Value)>>) -> Result<Obj> {
        let root = self.build(heir)?;
        if !self.path.is_empty() {
            *root.data().scene_path.borrow_mut() = self.path.clone();
        }
        root.scene_ready()?;
        Ok(root)
    }

    /// Gives the properties that hold nodes their nodes.
    fn resolve(paths: Vec<(Obj, String, Value)>) -> Result<()> {
        for (node, property, value) in paths {
            let find = |path: &Value| -> Result<Value> {
                Ok(node
                    .node(&path.to_text()?)?
                    .map_or(Value::Nil, Value::Object))
            };
            let value = match &value {
                Value::Array(items) => {
                    let items = items.items.borrow().clone();
                    array(items.iter().map(find).collect::<Result<_>>()?)
                }
                Value::Dict(_) => bail!("dictionaries of nodes are unsupported in a scene"),
                path => find(path)?,
            };
            assign(&node, &property, value)?;
        }
        Ok(())
    }

    /// Makes the nodes and connects them. A scene that inherits this one finds
    /// the nodes of its properties itself, once it has its own.
    fn build(&self, heir: Option<&mut Vec<(Obj, String, Value)>>) -> Result<Obj> {
        let mut paths = vec![];
        let mut root: Option<Obj> = None;
        for entry in &self.nodes {
            let parent = match (&root, &entry.parent) {
                (Some(root), Some(path)) => Some(
                    root.node(path)?
                        .with_context(|| format!("unknown parent {path}"))?,
                ),
                _ => None,
            };
            let mut exists = false;
            let node = if let Some(scene) = &entry.instance {
                match root {
                    None => scene.make(Some(&mut paths))?,
                    Some(_) => scene.instantiate()?,
                }
            } else if let Some(class) = &entry.class {
                create(class, entry.script.as_ref())?
            } else {
                exists = true;
                parent
                    .as_ref()
                    .context("the root node has no type")?
                    .node(&entry.name)?
                    .with_context(|| format!("unknown node {}", entry.name))?
            };
            if let Some(Value::Class(script)) = &entry.script {
                ensure!(
                    node.class.as_ref().is_some_and(|c| Rc::ptr_eq(c, script)),
                    "changing the script of an instanced node is unsupported"
                );
            }
            for (key, value) in &entry.properties {
                if entry.paths.contains(key) {
                    paths.push((node.clone(), key.clone(), value.clone()));
                } else {
                    assign(&node, key, value.clone())
                        .with_context(|| format!("node {}", entry.name))?;
                }
            }
            for group in &entry.groups {
                node.add_to_group(group)?;
            }
            if exists {
                continue;
            }
            node.name_node(&entry.name);
            let (Some(parent), Some(root)) = (parent, &root) else {
                root = Some(node);
                continue;
            };
            parent.attach(&node)?;
            if let Some(index) = entry.index
                && index >= 0
            {
                let last =
                    vm::call_method(&Value::Object(parent.clone()), "get_child_count", vec![])?;
                if index < last.to_int()? - 1 {
                    parent.move_child(&node, index)?;
                }
            }
            node.own(root);
        }
        let root = root.context("the scene has no root")?;
        match heir {
            Some(heir) => heir.append(&mut paths),
            None => Self::resolve(paths)?,
        }
        for c in &self.connections {
            let (Some(from), Some(to)) = (root.node(&c.from)?, root.node(&c.to)?) else {
                continue;
            };
            let mut callable = Value::Callable(
                Callable::Method(Value::Object(to), c.method.as_str().into()).into(),
            );
            if !c.binds.is_empty() {
                callable = Value::Callable(Callable::Bind(callable, c.binds.clone()).into());
            }
            if c.unbinds > 0 {
                callable = Value::Callable(Callable::Unbind(callable, c.unbinds).into());
            }
            from.connect(&c.signal, callable, c.flags | PERSIST)?;
        }
        Ok(root)
    }
}
