//! Text scenes and resources. Every section, field and property it meets is
//! either applied or refused.
use super::{
    binary,
    cache::{self, Mode},
    extension::{self, engine},
    faults::refused,
    object::{Native, Obj},
    ops, saver,
    state::{FLAG, INSTANTIATED, Link, Node, PERSIST, State, simplified},
    system,
    value::{Callable, Dict, Value, array, components, math, packed_element, packed_ints, text},
    vm,
    writer::from_base64,
};
use crate::project;
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::{DataType, TypeSource, VariantType as T};
use gdsyntax::resource::{self, AstNode, Section, Value as Written};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// A scene ready to make its nodes, and the state it was read from.
#[derive(Default)]
pub struct Scene {
    pub state: State,
    nodes: Vec<Entry>,
    connections: Vec<Connection>,
}

struct Entry {
    name: Rc<str>,
    class: Option<Rc<str>>,
    parent: Option<String>,
    instance: Option<Obj>,
    script: Option<Value>,
    properties: Vec<(Rc<str>, Value)>,
    /// The properties that name a node by its path.
    paths: Vec<Rc<str>>,
    groups: Vec<Value>,
    index: Option<i64>,
}

struct Connection {
    signal: Rc<str>,
    from: String,
    to: String,
    method: Rc<str>,
    flags: i64,
    unbinds: usize,
    binds: Vec<Value>,
}

/// The sections of one file, and the resources they refer to by id.
struct File {
    path: String,
    mode: Mode,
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
    File::new("", Mode::Reuse).value(v)
}

/// The values with the types of elements that `like` has, if it holds some too.
fn retyped(value: Value, like: &Value) -> Result<Value> {
    let typed = |t: T, types: Vec<DataType>| DataType {
        container_element_types: types,
        ..DataType::builtin(t, TypeSource::AnnotatedExplicit)
    };
    match (&value, like) {
        (Value::Array(a), Value::Array(b)) => match (&a.ty, &b.ty) {
            (None, None) => Ok(value),
            (Some(a), Some(b)) if a.same_as(b) => Ok(value),
            (_, ty) => {
                let plain = array(a.items.borrow().clone());
                match ty {
                    Some(ty) => plain.convert(&typed(T::Array, vec![(**ty).clone()])),
                    None => Ok(plain),
                }
            }
        },
        (Value::Dict(a), Value::Dict(b)) => match (&a.ty, &b.ty) {
            (None, None) => Ok(value),
            (Some(a), Some(b)) if a[0].same_as(&b[0]) && a[1].same_as(&b[1]) => Ok(value),
            (_, ty) => {
                let plain = Dict::default();
                for (key, value) in a.map.borrow().values() {
                    plain.set(key.clone(), value.clone())?;
                }
                match ty {
                    Some(ty) => Value::Dict(plain.into())
                        .convert(&typed(T::Dictionary, ty.iter().cloned().collect())),
                    None => Ok(Value::Dict(plain.into())),
                }
            }
        },
        _ => Ok(value),
    }
}

impl File {
    fn new(path: &str, mode: Mode) -> Self {
        Self {
            path: path.into(),
            mode,
            external: HashMap::new(),
            internal: HashMap::new(),
        }
    }

    /// The type of elements that a file writes: `int`, `Node`,
    /// `ExtResource("2")`.
    fn element(&self, written: &str) -> Result<DataType> {
        const SOURCE: TypeSource = TypeSource::AnnotatedExplicit;
        if written == "Variant" {
            return Ok(DataType::variant());
        }
        if let Some(t) = T::from_name(written) {
            return Ok(DataType::builtin(t, SOURCE));
        }
        if engine().classes.contains_key(written) {
            return Ok(DataType::native(written, SOURCE));
        }
        let parsed = resource::parse_config(format!("[type]\nof={written}"));
        let section = parsed.file().section("type");
        let value = section.and_then(|s| s.property("of"));
        match self.value(&value.context("expected a type")?)? {
            Value::Class(class) => Ok(class.instance_type()),
            _ => bail!("unknown type {written}"),
        }
    }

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
        match name.as_str() {
            "Array" | "Dictionary" => {
                let (value, count) = match name.as_str() {
                    "Array" => (values(v.items()).map(array)?, 1),
                    _ => (self.dictionary(v)?, 2),
                };
                let types = (v.type_arguments().iter())
                    .map(|written| self.element(written))
                    .collect::<Result<Vec<_>>>()?;
                let t = value.kind();
                return match types.len() {
                    0 => Ok(value),
                    n if n == count => value.convert(&DataType {
                        container_element_types: types,
                        ..DataType::builtin(t, TypeSource::AnnotatedExplicit)
                    }),
                    _ => bail!("expected {count} types of elements"),
                };
            }
            "RID" if let [id] = v.items().as_slice() => {
                return Ok(Value::rid(self.value(id)?.to_int()? as u64));
            }
            "Resource" => {
                let parts = values(v.items())?;
                let (uid, path) = match parts.as_slice() {
                    [path] => (None, path.to_text()?),
                    [uid, path] => (Some(uid.to_text()?), path.to_text()?),
                    _ => bail!("expected a path in Resource(...)"),
                };
                let uid = uid.and_then(|uid| project::uid(uid.strip_prefix("uid://")?));
                return external("res://", &path, uid);
            }
            "Object" => return self.object(v),
            "Callable" | "Signal" | "RID" if v.items().is_empty() => {
                return Ok(Value::Empty(T::from_name(&name).context("unknown type")?));
            }
            _ => {}
        }
        let t = T::from_name(&name).with_context(|| format!("unsupported value {name}(...)"))?;
        let args = values(v.items())?;
        if t == T::PackedByteArray
            && let [Value::Str(written)] = args.as_slice()
        {
            let bytes = from_base64(written).context("invalid base64 bytes")?;
            return Ok(packed_ints(t, bytes.into_iter().map(i64::from)));
        }
        match t {
            T::PackedStringArray
            | T::PackedByteArray
            | T::PackedInt32Array
            | T::PackedInt64Array
            | T::PackedFloat32Array
            | T::PackedFloat64Array => array(args).cast(t),
            T::PackedVector2Array
            | T::PackedVector3Array
            | T::PackedColorArray
            | T::PackedVector4Array => {
                let element = packed_element(t).0;
                let (size, _) = components(element).context("expected a vector")?;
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
            T::Projection => {
                let parts = (args.iter().map(Value::to_float)).collect::<Result<Vec<_>>>()?;
                ensure!(parts.len() == 16, "invalid {name}");
                Ok(math(t, parts))
            }
            T::Object | T::Callable | T::Signal | T::Rid => {
                bail!("unsupported value {name}(...)")
            }
            _ => ops::construct(t, args),
        }
    }

    /// `Object(Class,"property":value,...)`.
    fn object(&self, v: &Written) -> Result<Value> {
        let class = v.type_arguments().into_iter().next();
        let class = class.context("expected a class in Object(...)")?;
        let object = create(&class, None).context("unsupported Object(...)")?;
        for entry in v.entries() {
            let key = entry.key().context("missing key")?;
            let key = self.value(&key)?.to_text()?;
            let value = entry.value().context("missing value")?;
            assign(&object, &key, self.value(&value)?)?;
        }
        Ok(Value::Object(object))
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
                let id = required(section, "id")?;
                let found = match &resource {
                    Value::Object(resource) => resource.resource_path(),
                    Value::Class(class) => class.resource_path().into(),
                    _ => bail!("expected a resource"),
                };
                // Saving the file again gives it the same one.
                cache::set_id_in(&self.path, &found, &id);
                self.external.insert(id, resource);
            }
            Some("sub_resource") => {
                fields(section, &["type", "id"])?;
                let id = required(section, "id")?;
                let class = required(section, "type")?;
                let object = inside(&self.path, &id, &class, self.mode, || {
                    self.properties(section)
                })?;
                self.internal.insert(id, Value::Object(object));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The numbers of a path, in the header of a section.
    fn ids(&self, section: &Section, field: &str) -> Result<Vec<i64>> {
        match section.field(field) {
            Some(v) => (self.value(&v)?.items())
                .context("expected a list")?
                .iter()
                .map(Value::to_int)
                .collect(),
            None => Ok(vec![]),
        }
    }

    /// `ResourceLoaderText::_parse_node_tag`, for a `[node]`.
    fn node(&self, section: &Section, state: &mut State) -> Result<()> {
        fields(
            section,
            &[
                "name",
                "type",
                "parent",
                "parent_id_path",
                "instance",
                "instance_placeholder",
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
        let integer = |field: &str, default: i64| match section.field(field) {
            // An index is written as a string.
            Some(v) => (v.as_int().or_else(|| v.as_str()?.parse().ok()))
                .with_context(|| format!("invalid {field} of a node")),
            None => Ok(default),
        };
        let is_first = state.nodes.is_empty();
        let name = state.add_name(required(section, "name")?);
        let mut node = Node {
            parent: -1,
            owner: -1,
            class: INSTANTIATED,
            name,
            instance: -1,
            index: integer("index", -1)?,
            properties: vec![],
            groups: vec![],
        };
        if let Some(parent) = section.field_str("parent") {
            let parent = match parent.as_str() {
                "." => parent,
                parent if parent.starts_with("./") => parent.into(),
                parent => format!("./{parent}"),
            };
            node.parent = state.add_path(parent, self.ids(section, "parent_id_path")?);
        }
        let id = integer("unique_id", 0)?;
        if let Some(class) = section.field_str("type") {
            node.class = state.add_name(class);
        }
        let paths = list("node_paths")?;
        let paths: Vec<_> = paths.iter().map(Value::to_text).collect::<Result<_>>()?;
        if let Some(v) = section.field("instance") {
            let scene = state.add_value(self.value(&v)?);
            match is_first && node.parent == -1 {
                true => state.base = Some(scene),
                false => node.instance = scene,
            }
        }
        if let Some(path) = section.field_str("instance_placeholder") {
            node.instance = state.add_value(text(path)) | FLAG;
        }
        if node.parent != -1 && (node.class != INSTANTIATED || node.instance != -1) {
            node.owner = 0;
        }
        for group in list("groups")? {
            node.groups.push(state.add_name(group.to_text()?));
        }
        for (key, value) in self.properties(section)? {
            let is_node = paths.iter().any(|path| **path == *key);
            let name = state.add_name(key) | if is_node { FLAG } else { 0 };
            node.properties.push((name, state.add_value(value)));
        }
        state.nodes.push(node);
        state.ids.get_mut().push(id);
        Ok(())
    }

    fn connection(&self, section: &Section, state: &mut State) -> Result<()> {
        fields(
            section,
            &[
                "signal",
                "from",
                "to",
                "method",
                "flags",
                "unbinds",
                "binds",
                "from_uid_path",
                "to_uid_path",
            ],
        )?;
        let number = |name: &str, default| {
            section
                .field(name)
                .map_or(Ok(default), |v| v.as_int().context("expected a number"))
        };
        let binds = match section.field("binds") {
            Some(v) => self.value(&v)?.items().context("expected a list")?,
            None => vec![],
        };
        let binds = binds.into_iter().map(|v| state.add_value(v)).collect();
        let (from, to) = (required(section, "from")?, required(section, "to")?);
        // The order in which Godot, as GCC compiles it, adds them.
        let method = state.add_name(required(section, "method")?);
        let signal = state.add_name(required(section, "signal")?);
        let to = state.add_path(simplified(&to), self.ids(section, "to_uid_path")?);
        let from = state.add_path(simplified(&from), self.ids(section, "from_uid_path")?);
        let link = Link {
            binds,
            from,
            to,
            signal,
            method,
            flags: number("flags", PERSIST)?,
            unbinds: number("unbinds", 0)?,
        };
        state.links.push(link);
        Ok(())
    }
}

/// The resource with this name in a file, whose properties are only read when
/// they are needed.
pub fn inside(
    file: &str,
    id: &str,
    class: &str,
    mode: Mode,
    properties: impl FnOnce() -> Result<Vec<(String, Value)>>,
) -> Result<Obj> {
    let path = format!("{file}::{id}");
    let known = cache::get(&path).filter(|_| mode != Mode::Ignore);
    let place = |object: &Obj| {
        match mode {
            Mode::Ignore => object.set_path_cache(&path),
            _ => object.set_path(&path, mode == Mode::Replace),
        }
        object.set_unique_id(id)
    };
    match known {
        Some(known) if mode == Mode::Reuse => Ok(known),
        Some(known) if *known.native == *class => {
            let properties = properties()?;
            place(&known)?;
            fill(&known, properties)?;
            Ok(known)
        }
        _ => make(class, properties()?, place),
    }
}

/// An object of an engine class, with the script a file gives it.
fn create(class: &str, script: Option<&Value>) -> Result<Obj> {
    match script {
        Some(Value::Class(script)) => vm::instantiate_as(class, script, vec![]),
        Some(Value::Nil) | None => vm::create(class),
        _ => bail!("expected a script"),
    }
}

/// Takes the script out of the properties of a file.
fn script_of<K: AsRef<str>>(properties: &mut Vec<(K, Value)>) -> Option<Value> {
    let at = properties
        .iter()
        .position(|(key, _)| key.as_ref() == "script")?;
    Some(properties.remove(at).1)
}

/// A resource of this class with the properties of a file, in their order. Its
/// setters already find the path that `place` gives it.
pub fn make(
    class: &str,
    mut properties: Vec<(String, Value)>,
    place: impl FnOnce(&Obj) -> Result<()>,
) -> Result<Obj> {
    let script = script_of(&mut properties);
    let object = match class {
        "AudioStreamWAV" | "PackedScene" => {
            ensure!(
                matches!(script, Some(Value::Nil) | None),
                "a {class} with a script is unsupported"
            );
            let (sound, others): (Vec<_>, Vec<_>) = std::mem::take(&mut properties)
                .into_iter()
                .partition(|(key, _)| {
                    let common = ["resource_", "metadata/"];
                    class == "AudioStreamWAV" && !common.iter().any(|c| key.starts_with(c))
                });
            properties = others;
            if sound.is_empty() {
                Obj::new(class, None)
            } else {
                let data = Native::Sound(super::canvas::wave(&sound)?);
                let object = Obj::with(class, None, data);
                for (key, value) in sound {
                    object.keep_property(&key, value);
                }
                object
            }
        }
        class
            if matches!(class, "Resource" | "JSON")
                || vm::inherits(class, "InputEvent")
                || vm::inherits(class, "Shortcut")
                || extension::class(class).is_some() =>
        {
            create(class, script.as_ref())?
        }
        _ => bail!("the resource class {class} is unsupported"),
    };
    place(&object)?;
    fill(&object, properties)?;
    Ok(object)
}

/// Gives a resource the properties of a file.
fn fill(object: &Obj, mut properties: Vec<(String, Value)>) -> Result<()> {
    if let Some(script) = script_of(&mut properties) {
        saver::check_script(object, &script)?;
    }
    for (key, value) in properties {
        ensure!(
            key != "resource_local_to_scene" || !value.truthy(),
            "resources local to a scene are unsupported"
        );
        assign(object, &key, value)?;
    }
    Ok(())
}

impl Scene {
    pub fn new(state: State) -> Result<Self> {
        let mut nodes = vec![];
        for (i, node) in state.nodes.iter().enumerate() {
            let name = state.name(node.name)?;
            nodes.push(Entry::new(&state, i, node).with_context(|| format!("the node {name}"))?);
        }
        let connections = (state.links.iter())
            .map(|link| {
                Ok(Connection {
                    signal: state.name(link.signal)?,
                    from: state.path(link.from)?,
                    to: state.path(link.to)?,
                    method: state.name(link.method)?,
                    flags: link.flags,
                    unbinds: usize::try_from(link.unbinds)?,
                    binds: (link.binds.iter().map(|i| state.value(*i))).collect::<Result<_>>()?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            state,
            nodes,
            connections,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

impl Entry {
    fn new(state: &State, i: usize, node: &Node) -> Result<Self> {
        let is_root = i == 0;
        ensure!(
            (node.parent == -1) == is_root,
            "only the first node of a scene is its root"
        );
        ensure!(
            node.instance < 0 || node.instance & FLAG == 0,
            "the placeholder of a scene is unsupported"
        );
        let instance = match state.instance(node)? {
            Some(Value::Object(scene)) if matches!(scene.native_data, Native::Scene(_)) => {
                Some(scene)
            }
            Some(_) => bail!("expected a scene to instance"),
            None => None,
        };
        let class = match node.class {
            INSTANTIATED => None,
            _ if is_root && state.base.is_some() => None,
            class => Some(state.name(class)?),
        };
        let owned = !is_root && (class.is_some() || instance.is_some());
        ensure!(
            node.owner == if owned { 0 } else { -1 },
            "the owner of the node is unsupported"
        );
        let mut paths = vec![];
        let mut properties = (node.properties.iter())
            .map(|(name, value)| {
                let key = state.name(name & !FLAG)?;
                if name & FLAG != 0 {
                    paths.push(key.clone());
                }
                Ok((key, state.value(*value)?))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            name: state.name(node.name)?,
            class,
            parent: state.parent(node)?,
            instance,
            script: script_of(&mut properties),
            properties,
            paths,
            groups: (node.groups.iter())
                .map(|group| state.name(*group).map(Value::Name))
                .collect::<Result<_>>()?,
            index: (node.index >= 0).then_some(node.index),
        })
    }
}

/// `Object.set`, as loaders call it. A property neither the class nor the
/// script has is ignored, as in Godot.
pub fn assign(object: &Obj, key: &str, value: Value) -> Result<()> {
    // Every instance gets its own arrays and dictionaries.
    let is_container = matches!(value, Value::Array(_) | Value::Dict(_));
    let value = match is_container {
        true => super::saver::duplicate_value(&value, None)?,
        false => value,
    };
    if let Some(name) = key.strip_prefix("metadata/") {
        return object.set_meta(name, value);
    }
    if object
        .class
        .as_ref()
        .and_then(|c| c.variable_type(key))
        .is_some()
    {
        // The variable decides of the type of the elements. A value of
        // another type is ignored.
        let value = match is_container {
            true => vm::get_member(&Value::Object(object.clone()), key)
                .and_then(|current| retyped(value, &current)),
            false => Ok(value),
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

/// Loaders ignore the case of an extension.
fn extension(path: &str) -> String {
    let found = path.rsplit_once('.');
    found.map_or_else(String::new, |(_, e)| e.to_lowercase())
}
pub fn is_text(path: &str) -> bool {
    matches!(&*extension(path), "tscn" | "tres")
}
pub fn is_binary(path: &str) -> bool {
    BINARY.contains(&&*extension(path))
}
/// Whether Godot loads files with this extension that it didn't import.
pub fn is_recognized(path: &str) -> bool {
    is_text(path) || is_binary(path) || OTHERS.contains(&&*extension(path))
}

/// Whether the loader of this file takes it when this class is expected.
pub fn is_expected(path: &str, class: &str) -> Result<bool> {
    Ok(match (&*extension(path), class) {
        (_, "") | ("res", _) | ("scn", "PackedScene" | "Resource") => true,
        ("tscn", class) => class == "PackedScene",
        ("tres", class) => class != "PackedScene",
        ("gd" | "gdc", "Script" | "GDScript") => true,
        ("json", class) => class == "JSON",
        _ => bail!("loading {path} as a {class} is unsupported"),
    })
}

/// The resource a file refers to. Its UID comes first, when it is known.
pub fn external(from: &str, path: &str, uid: Option<u64>) -> Result<Value> {
    match uid.and_then(system::with_uid) {
        Some(path) => vm::load(&path),
        None => vm::load(&gdanalyzer::project::resolve_path(from, path)),
    }
}

/// The resource of a file, which doesn't have its path yet.
pub fn load(path: &str, mode: Mode) -> Result<Obj> {
    let file = &*system::remapped(path)?;
    Ok(match extension(file).as_str() {
        "tscn" => {
            let scene = RefCell::new(read_scene(path, file, mode)?.into());
            Obj::with("PackedScene", None, Native::Scene(scene))
        }
        "tres" => read_resource(path, file, mode)?,
        _ if is_binary(file) => binary::read(path, &system::read_bytes(file)?, mode)?,
        "gdshader" => Obj::with("Shader", None, Native::Shader(shader_mode(file)?)),
        "wav" => Obj::with(
            "AudioStreamWAV",
            None,
            Native::Sound(crate::wav::import(&system::read_bytes(file)?)?),
        ),
        "json" => {
            let json = super::json::load(file)?.context("it isn't JSON")?;
            Obj::with("JSON", None, Native::Json(json))
        }
        _ => bail!("loading {file} is unsupported"),
    })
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
fn read_resource(path: &str, file: &str, mode: Mode) -> Result<Obj> {
    let sections = sections(file, "gd_resource")?;
    let class = required(&sections[0], "type")?;
    let mut file = File::new(path, mode);
    let mut object = None;
    for section in &sections[1..] {
        if section.name().as_deref() == Some("resource") && object.is_none() {
            let known =
                cache::get(path).filter(|known| mode == Mode::Replace && *known.native == *class);
            let properties = file.properties(section)?;
            object = Some(match known {
                Some(known) => {
                    fill(&known, properties)?;
                    known
                }
                None => make(&class, properties, |_| Ok(()))?,
            });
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

fn read_scene(path: &str, file: &str, mode: Mode) -> Result<Scene> {
    let sections = sections(file, "gd_scene")?;
    let mut file = File::new(path, mode);
    let mut state = State::default();
    for section in &sections[1..] {
        match section.name().as_deref() {
            Some("node") => file.node(section, &mut state)?,
            Some("connection") => file.connection(section, &mut state)?,
            Some("editable") => {
                fields(section, &["path"])?;
                let editable = simplified(&required(section, "path")?);
                state.editable.push(editable.into());
            }
            _ => ensure!(
                file.add(section)?,
                "unsupported section [{}] in {path}",
                section.name().unwrap_or_default()
            ),
        }
    }
    ensure!(!state.nodes.is_empty(), "{path} has no node");
    Scene::new(state)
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

/// `PackedScene.instantiate`. Godot reports an empty scene.
pub fn instantiate(scene: &Obj) -> Result<Option<Obj>> {
    instance(scene, None)
}

/// An instance, for itself or for a scene that inherits this one.
fn instance(resource: &Obj, heir: Option<&mut Paths>) -> Result<Option<Obj>> {
    let Native::Scene(scene) = &resource.native_data else {
        bail!("expected a scene")
    };
    let scene = scene.borrow().clone();
    let path = resource.resource_path();
    if scene.is_empty() {
        let why = format!(
            "Failed to instantiate scene state of \"{path}\", node count is 0. Make sure the \
             PackedScene resource is valid."
        );
        return refused(
            None,
            "Condition \"nc == 0\" is true. Returning: nullptr",
            &why,
        );
    }
    let root = scene.build(heir)?;
    if !cache::is_built_in(&path) {
        *root.data().scene_path.borrow_mut() = path;
    }
    root.scene_ready()?;
    Ok(Some(root))
}

/// The properties that hold nodes, with the paths of these.
type Paths = Vec<(Obj, Rc<str>, Value)>;

impl Scene {
    /// Gives the properties that hold nodes their nodes.
    fn resolve(paths: Paths) -> Result<()> {
        for (node, property, value) in paths {
            let find = |path: &Value| -> Result<Value> {
                let found = match path.as_text() {
                    Some(path) => node.node(&path)?,
                    None => None,
                };
                Ok(found.map_or(Value::Empty(T::Object), Value::Object))
            };
            let value = match &value {
                Value::Array(items) => {
                    let items = items.items.borrow().clone();
                    array(items.iter().map(find).collect::<Result<_>>()?)
                }
                // They join those that the property has.
                Value::Dict(paths) => {
                    let current = vm::get_member(&Value::Object(node.clone()), &property)?;
                    let Value::Dict(dict) = super::saver::duplicate_value(&current, None)? else {
                        bail!("expected a dictionary in {property}")
                    };
                    let holds_nodes = |i: usize| {
                        let ty = dict.ty.as_ref().map(|ty| &ty[i]);
                        ty.is_some_and(|ty| vm::inherits(&ty.native_type, "Node"))
                    };
                    let (keys, items) = (holds_nodes(0), holds_nodes(1));
                    for (key, item) in paths.map.borrow().values() {
                        let key = if keys { find(key)? } else { key.clone() };
                        dict.set(key, if items { find(item)? } else { item.clone() })?;
                    }
                    Value::Dict(dict)
                }
                path => find(path)?,
            };
            assign(&node, &property, value)?;
        }
        Ok(())
    }

    /// Makes the nodes and connects them. A scene that inherits this one finds
    /// the nodes of its properties itself, once it has its own.
    fn build(&self, heir: Option<&mut Paths>) -> Result<Obj> {
        let mut paths = vec![];
        let mut root: Option<Obj> = None;
        for (i, entry) in self.nodes.iter().enumerate() {
            let parent = match (&root, &entry.parent) {
                (Some(root), Some(path)) => Some(
                    root.node(path)?
                        .with_context(|| format!("unknown parent {path}"))?,
                ),
                _ => None,
            };
            let mut exists = false;
            let node = if let Some(scene) = &entry.instance {
                let made = match root {
                    None => instance(scene, Some(&mut paths))?,
                    Some(_) => instantiate(scene)?,
                };
                made.with_context(|| format!("the scene of the node {} is empty", entry.name))?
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
            if let Some(id) = self.state.ids.borrow_mut().get_mut(i) {
                // The scene takes the number that a node has in its own.
                match exists {
                    true => *id = node.data().unique_id.get(),
                    false => node.data().unique_id.set(*id),
                }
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
                node.add_to_group(group, true)?;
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
            let mut callable =
                Value::Callable(Callable::Method(Value::Object(to), c.method.clone()).into());
            if !c.binds.is_empty() {
                callable = Value::Callable(Callable::Bind(callable, c.binds.clone()).into());
            }
            if c.unbinds > 0 {
                callable = Value::Callable(Callable::Unbind(callable, c.unbinds).into());
            }
            from.connect(&c.signal, callable, c.flags | PERSIST)?;
        }
        for path in &self.state.editable {
            if let Some(node) = root.node(path)? {
                node.data().editable.set(true);
            }
        }
        Ok(root)
    }
}
