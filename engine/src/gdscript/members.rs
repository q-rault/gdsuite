//! The lists of properties, methods, signals and constants an object and a
//! script have, in Godot's order.
use super::{
    faults::{Fault, failed, report},
    hash::{finish, mix, start, string},
    object::Obj,
    resource::written,
    typing::{self, builtin},
    value::{Arr, Dict, Value, array, packed_element, text},
    vm::{self, Class},
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{
    ast::{Kind, Member, MemberKind, NodeId, PropertyStyle},
    engine::engine,
    types::{DataType, TypeKind, TypeSource, VariantType as T},
};
use std::{
    cell::{Cell, OnceCell},
    collections::HashMap,
    rc::Rc,
};

/// What ClassDB has, as conformance/members.py writes it.
const NATIVE: &str = include_str!("members.tres");

// PropertyUsageFlags.
const STORAGE: i64 = 2;
const EDITOR: i64 = 4;
const DEFAULT: i64 = STORAGE | EDITOR;
const INTERNAL: i64 = 8;
const GROUP: i64 = 64;
const CATEGORY: i64 = 128;
const SUBGROUP: i64 = 256;
const SCRIPT_VARIABLE: i64 = 4096;
const CLASS_IS_ENUM: i64 = 65536;
const NIL_IS_VARIANT: i64 = 131_072;
const NEVER_DUPLICATE: i64 = 1 << 20;

// MethodFlags.
const NORMAL: i64 = 1;
const CONST: i64 = 4;
const VARARG: i64 = 16;
const STATIC: i64 = 32;
const VIRTUAL_REQUIRED: i64 = 128;

/// `PropertyInfo`.
#[derive(Clone)]
struct Property {
    name: Rc<str>,
    class_name: Rc<str>,
    kind: i64,
    hint: i64,
    hint_string: Rc<str>,
    usage: i64,
}

impl Property {
    fn new(kind: T, name: &str) -> Self {
        Self {
            name: name.into(),
            class_name: "".into(),
            kind: kind as i64,
            hint: 0,
            hint_string: "".into(),
            usage: DEFAULT,
        }
    }

    fn value(&self) -> Result<Value> {
        let dict = Dict::default();
        dict.set(text("name"), Value::Str(self.name.clone()))?;
        dict.set(text("class_name"), Value::Name(self.class_name.clone()))?;
        dict.set(text("type"), Value::Int(self.kind))?;
        dict.set(text("hint"), Value::Int(self.hint))?;
        dict.set(text("hint_string"), Value::Str(self.hint_string.clone()))?;
        dict.set(text("usage"), Value::Int(self.usage))?;
        Ok(Value::Dict(dict.into()))
    }

    /// Takes what a dictionary of a script says.
    fn update(&mut self, dict: &Dict) -> Result<()> {
        let get = |key: &str| dict.get(&text(key));
        if let Some(v) = get("name") {
            self.name = v.show()?.into();
        }
        if let Some(v) = get("class_name") {
            self.class_name = v.to_text()?;
        }
        if let Some(v) = get("type") {
            self.kind = v.to_int()?;
        }
        if let Some(v) = get("hint") {
            self.hint = v.to_int()?;
        }
        if let Some(v) = get("hint_string") {
            self.hint_string = v.show()?.into();
        }
        if let Some(v) = get("usage") {
            self.usage = i64::from(v.to_int()? as u32);
        }
        Ok(())
    }

    fn read(v: &Value) -> Result<Self> {
        let parts = v.items().context("expected a property")?;
        let part = |i: usize| parts.get(i).cloned();
        let mut found = Self::new(T::Nil, &part(0).context("no name")?.to_text()?);
        found.kind = part(1).context("no type")?.to_int()?;
        if let Some(v) = part(2) {
            found.hint = v.to_int()?;
        }
        if let Some(v) = part(3) {
            found.hint_string = v.to_text()?;
        }
        if let Some(v) = part(4) {
            found.usage = v.to_int()?;
        }
        if let Some(v) = part(5) {
            found.class_name = v.to_text()?;
        }
        Ok(found)
    }

    fn is_something(&self) -> bool {
        self.kind != 0 || self.usage & NIL_IS_VARIANT != 0
    }
    fn hash(&self, h: u32) -> u32 {
        let h = mix(self.kind as u32, h);
        match &*self.class_name {
            "" => h,
            name => mix(string(name), h),
        }
    }
}

/// `MethodInfo`.
#[derive(Clone)]
struct Method {
    name: Rc<str>,
    args: Vec<Property>,
    defaults: Vec<Value>,
    flags: i64,
    id: i64,
    returns: Property,
    hash: i64,
}

impl Method {
    fn new(
        name: &str,
        args: Vec<Property>,
        defaults: Vec<Value>,
        flags: i64,
        returns: Property,
    ) -> Result<Self> {
        // `MethodInfo::get_compatibility_hash`.
        let mut h = start(u32::from(returns.is_something()));
        h = mix(args.len() as u32, h);
        if returns.is_something() {
            h = returns.hash(h);
        }
        h = args.iter().fold(h, |h, arg| arg.hash(h));
        h = mix(defaults.len() as u32, h);
        for value in &defaults {
            h = mix(value.hash()?, h);
        }
        h = mix(u32::from(flags & CONST != 0), h);
        h = mix(u32::from(flags & VARARG != 0), h);
        Ok(Self {
            name: name.into(),
            args,
            defaults,
            flags,
            id: 0,
            returns,
            hash: i64::from(finish(h)),
        })
    }

    fn value(&self) -> Result<Value> {
        let dict = Dict::default();
        dict.set(text("name"), Value::Str(self.name.clone()))?;
        dict.set(text("hash"), Value::Int(self.hash))?;
        dict.set(text("args"), list(self.args.iter().map(Property::value))?)?;
        dict.set(text("default_args"), array(self.defaults.clone()))?;
        dict.set(text("flags"), Value::Int(self.flags))?;
        dict.set(text("id"), Value::Int(self.id))?;
        dict.set(text("return"), self.returns.value()?)?;
        Ok(Value::Dict(dict.into()))
    }

    fn read(v: &Value) -> Result<Self> {
        let parts = v.items().context("expected a method")?;
        let [name, id, hash, flags, returns, args, defaults] = parts.as_slice() else {
            bail!("expected the seven parts of a method")
        };
        let args = args.items().context("expected arguments")?;
        let args: Vec<_> = args.iter().map(Property::read).collect::<Result<_>>()?;
        let mut defaults = defaults.items().context("expected default values")?;
        for (value, arg) in defaults.iter_mut().rev().zip(args.iter().rev()) {
            // The file doesn't tell them apart.
            if matches!(value, Value::Nil) && arg.kind == T::Object as i64 {
                *value = Value::Empty(T::Object);
            }
        }
        Ok(Self {
            name: name.to_text()?,
            args,
            defaults,
            flags: flags.to_int()?,
            id: id.to_int()?,
            returns: Property::read(returns)?,
            hash: hash.to_int()?,
        })
    }
}

/// An `Array[Dictionary]`.
fn list(items: impl Iterator<Item = Result<Value>>) -> Result<Value> {
    let element = DataType::builtin(T::Dictionary, TypeSource::AnnotatedExplicit);
    Ok(Value::Array(Rc::new(Arr {
        items: items.collect::<Result<Vec<_>>>()?.into(),
        ty: Some(element.into()),
        ..Default::default()
    })))
}
fn properties(found: &[Property]) -> Result<Value> {
    list(found.iter().map(Property::value))
}
fn methods(found: &[Method]) -> Result<Value> {
    list(found.iter().map(Method::value))
}

// ---- Engine classes ----

/// What one class adds to those it inherits.
#[derive(Default)]
struct Native {
    properties: Vec<Property>,
    methods: Vec<Method>,
    virtuals: Vec<Method>,
    signals: Vec<Method>,
}

fn read_natives() -> Result<HashMap<String, Rc<Native>>> {
    let parsed = gdsyntax::resource::parse_config(NATIVE);
    ensure!(!parsed.has_errors(), "invalid members.tres");
    let mut classes = HashMap::new();
    for section in parsed.file().sections() {
        let mut class = Native::default();
        for property in section.properties() {
            let value = written(&property.value().context("missing value")?)?;
            match property.key().as_str() {
                "property" => class.properties.push(Property::read(&value)?),
                "method" => class.methods.push(Method::read(&value)?),
                "virtual" => class.virtuals.push(Method::read(&value)?),
                "signal" => class.signals.push(Method::read(&value)?),
                key => bail!("unknown key {key} in members.tres"),
            }
        }
        let name = section.name().context("a class has no name")?;
        classes.insert(name, class.into());
    }
    Ok(classes)
}

/// A class and those it inherits, nearest first.
fn natives(class: &str) -> Result<Vec<(&str, Rc<Native>)>> {
    thread_local! {
        static CLASSES: OnceCell<HashMap<String, Rc<Native>>> = const { OnceCell::new() };
    }
    CLASSES.with(|known| {
        if known.get().is_none() {
            let _ = known.set(read_natives()?);
        }
        let known = known.get().context("no classes")?;
        let mut chain = vec![];
        let mut name = class;
        while !name.is_empty() {
            let found = known
                .get(name)
                .with_context(|| format!("the members of {class} are unsupported"))?;
            chain.push((name, found.clone()));
            name = engine()
                .classes
                .get(name)
                .map_or("", |c| c.inherits.as_str());
        }
        Ok(chain)
    })
}

fn native_methods(class: &str) -> Result<Vec<Method>> {
    let chain = natives(class)?;
    let bound = chain.iter().flat_map(|(_, c)| &c.methods);
    let virtuals = chain.iter().flat_map(|(_, c)| &c.virtuals);
    Ok(bound.chain(virtuals).cloned().collect())
}
fn native_signals(class: &str) -> Result<Vec<Method>> {
    let chain = natives(class)?;
    let signals = chain.iter().rev().flat_map(|(_, c)| &c.signals);
    Ok(signals.cloned().collect())
}

/// What `_validate_property` of the engine's classes changes. It depends on
/// properties the engine doesn't have, and that keep their default value.
fn validate(class: &str, property: &mut Property) {
    let hidden: &[&str] = match class {
        "AudioStreamPlayer2D" => &["clip_children"],
        "Node" => &["process_thread_group_order", "process_thread_messages"],
        "Node3D" => &["basis", "quaternion"],
        _ => &[],
    };
    if hidden.contains(&&*property.name) {
        property.usage = 0;
    }
}

/// The properties of the classes below `Object`, which has none. Each can be changed by
/// every class of the object, then by its script.
fn native_properties(
    class: &str,
    own: impl Fn(&str, &mut Vec<Property>) -> Result<()>,
    check: impl Fn(&mut Property) -> Result<()>,
) -> Result<Vec<Property>> {
    let chain = natives(class)?;
    let mut found = vec![];
    for (name, members) in chain.iter().rev().skip(1) {
        found.push(Property {
            hint_string: (*name).into(),
            usage: CATEGORY,
            ..Property::new(T::Nil, name)
        });
        for property in &members.properties {
            let mut property = property.clone();
            for (name, _) in &chain {
                validate(name, &mut property);
            }
            check(&mut property)?;
            found.push(property);
        }
        own(name, &mut found)?;
    }
    let usage = if vm::inherits(class, "Script") {
        STORAGE
    } else {
        DEFAULT
    };
    found.push(Property {
        class_name: "Script".into(),
        hint: hint("RESOURCE_TYPE")?,
        hint_string: "Script".into(),
        usage: usage | INTERNAL | NEVER_DUPLICATE,
        ..Property::new(T::Object, "script")
    });
    Ok(found)
}

// ---- Types ----

/// The value of a `PropertyHint`.
fn hint(name: &str) -> Result<i64> {
    engine()
        .global_enum_members
        .get("PropertyHint")
        .and_then(|members| {
            members
                .iter()
                .find(|(member, _)| member.strip_prefix("PROPERTY_HINT_") == Some(name))
        })
        .map(|(_, value)| *value)
        .with_context(|| format!("unknown hint {name}"))
}

/// The name `class_name` gives the class of this type, if any.
fn global_name(ty: &DataType) -> Result<Option<String>> {
    let (script, node) = vm::declaration(ty)?;
    let data = script.tree.class(node);
    Ok(data
        .identifier
        .filter(|_| data.outer.is_none())
        .map(|id| script.tree.name_of(id)))
}

fn object_name(ty: &DataType) -> Result<String> {
    Ok(match ty.kind {
        TypeKind::Native => ty.native_type.clone(),
        _ => global_name(ty)?.unwrap_or_else(|| ty.native_type.clone()),
    })
}
fn enum_name(ty: &DataType) -> String {
    ty.native_type.replace("::", ".")
}

/// `Variant::is_type_shared`.
fn is_shared(t: T) -> bool {
    matches!(t, T::Object | T::Array | T::Dictionary) || packed_element(t).0 != T::Nil
}

/// `String::capitalize`, for the names an enum can have.
fn capitalize(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut words = String::new();
    for (i, c) in chars.iter().enumerate() {
        if let Some(previous) = i.checked_sub(1).map(|i| chars[i]) {
            let digit = |c: char| c.is_ascii_digit();
            let next_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
            let starts = previous.is_lowercase() && c.is_uppercase()
                || (previous.is_uppercase() || digit(previous)) && c.is_uppercase() && next_lower
                || digit(previous) && c.is_lowercase() && next_lower
                || (previous.is_uppercase() || previous.is_lowercase()) && digit(*c);
            if starts {
                words.push(' ');
            }
        }
        words.push(if *c == '_' { ' ' } else { *c });
    }
    let words = words.to_lowercase();
    let words: Vec<_> = words
        .split_whitespace()
        .map(|word| {
            let mut rest = word.chars();
            let first = rest.next().map(|c| c.to_uppercase().collect::<String>());
            first.unwrap_or_default() + rest.as_str()
        })
        .collect();
    words.join(" ")
}
fn enum_hint(ty: &DataType) -> Rc<str> {
    let values: Vec<_> = ty
        .enum_values
        .iter()
        .map(|(name, value)| format!("{}:{value}", capitalize(name)))
        .collect();
    values.join(",").into()
}

/// `DataType::to_property_info_hint_string`.
fn element_hint(ty: &DataType) -> Result<String> {
    ensure!(!ty.unknown, "an unknown type of elements is unsupported");
    Ok(match ty.kind {
        TypeKind::Builtin => ty.builtin_type.name().into(),
        TypeKind::Enum => enum_name(ty),
        TypeKind::Native | TypeKind::Script | TypeKind::Class => object_name(ty)?,
        _ => "Variant".into(),
    })
}

/// `DataType::to_property_info`.
fn property_of(ty: &DataType, name: &str) -> Result<Property> {
    let mut found = Property {
        usage: 0,
        ..Property::new(T::Nil, name)
    };
    if !ty.is_hard_type() || ty.is_variant() {
        found.usage = NIL_IS_VARIANT;
        return Ok(found);
    }
    found.kind = builtin(ty) as i64;
    match ty.kind {
        TypeKind::Builtin => {
            let element = |i| ty.get_container_element_type_or_variant(i);
            let typed = ty.container_element_types.iter().any(|t| !t.is_variant());
            match ty.builtin_type {
                T::Array if typed => {
                    found.hint = hint("ARRAY_TYPE")?;
                    found.hint_string = element_hint(&element(0))?.into();
                }
                T::Dictionary if typed => {
                    found.hint = hint("DICTIONARY_TYPE")?;
                    let (key, value) = (element_hint(&element(0))?, element_hint(&element(1))?);
                    found.hint_string = format!("{key};{value}").into();
                }
                _ => {}
            }
        }
        TypeKind::Enum if ty.is_meta_type => found.kind = T::Dictionary as i64,
        TypeKind::Enum => {
            found.usage = CLASS_IS_ENUM;
            found.class_name = enum_name(ty).into();
        }
        TypeKind::Native if ty.is_meta_type => found.class_name = "GDScriptNativeClass".into(),
        _ if ty.is_meta_type => found.class_name = "GDScript".into(),
        _ => found.class_name = object_name(ty)?.into(),
    }
    Ok(found)
}

/// The global functions Godot never calls while it analyzes a script.
const NOT_MATH: &[&str] = &[
    "bytes_to_var",
    "bytes_to_var_with_objects",
    "error_string",
    "hash",
    "instance_from_id",
    "is_instance_id_valid",
    "is_instance_valid",
    "is_same",
    "print",
    "print_rich",
    "print_verbose",
    "printerr",
    "printraw",
    "prints",
    "printt",
    "push_error",
    "push_warning",
    "rand_from_seed",
    "randf",
    "randf_range",
    "randfn",
    "randi",
    "randi_range",
    "randomize",
    "rid_allocate_id",
    "rid_from_int64",
    "seed",
    "str",
    "str_to_var",
    "type_convert",
    "type_string",
    "typeof",
    "var_to_bytes",
    "var_to_bytes_with_objects",
    "var_to_str",
    "weakref",
];

// ---- Exports ----

/// The hint of an annotation, and the type of the variables it takes.
fn annotation_hint(name: &str) -> Option<(&'static str, T)> {
    Some(match name {
        "@export" => ("NONE", T::Nil),
        "@export_enum" => ("ENUM", T::Nil),
        "@export_file" => ("FILE", T::String),
        "@export_file_path" => ("FILE_PATH", T::String),
        "@export_dir" => ("DIR", T::String),
        "@export_global_file" => ("GLOBAL_FILE", T::String),
        "@export_global_dir" => ("GLOBAL_DIR", T::String),
        "@export_multiline" => ("MULTILINE_TEXT", T::String),
        "@export_placeholder" => ("PLACEHOLDER_TEXT", T::String),
        "@export_range" => ("RANGE", T::Float),
        "@export_exp_easing" => ("EXP_EASING", T::Float),
        "@export_color_no_alpha" => ("COLOR_NO_ALPHA", T::Color),
        "@export_node_path" => ("NODE_PATH_VALID_TYPES", T::NodePath),
        "@export_flags" => ("FLAGS", T::Int),
        "@export_flags_2d_render" => ("LAYERS_2D_RENDER", T::Int),
        "@export_flags_2d_physics" => ("LAYERS_2D_PHYSICS", T::Int),
        "@export_flags_2d_navigation" => ("LAYERS_2D_NAVIGATION", T::Int),
        "@export_flags_3d_render" => ("LAYERS_3D_RENDER", T::Int),
        "@export_flags_3d_physics" => ("LAYERS_3D_PHYSICS", T::Int),
        "@export_flags_3d_navigation" => ("LAYERS_3D_NAVIGATION", T::Int),
        "@export_flags_avoidance" => ("LAYERS_AVOIDANCE", T::Int),
        _ => return None,
    })
}

/// `_find_narrowest_native_or_global_class`.
fn narrowest(ty: &DataType) -> Result<String> {
    if ty.is_meta_type {
        let native = ty.kind == TypeKind::Native;
        return Ok(if native { "Object" } else { "GDScript" }.into());
    }
    if ty.kind == TypeKind::Native {
        return Ok(ty.native_type.clone());
    }
    if let Some(name) = global_name(ty)? {
        return Ok(name);
    }
    let (script, node) = vm::declaration(ty)?;
    narrowest(&script.tree.class(node).base_type)
}

/// What `@export` tells of a type: the type, hint, hint string and class.
fn export(ty: &DataType, found: &mut Property) -> Result<()> {
    found.hint = 0;
    found.hint_string = "".into();
    found.kind = builtin(ty) as i64;
    match ty.kind {
        TypeKind::Builtin => {}
        TypeKind::Native | TypeKind::Script | TypeKind::Class => {
            let resource = vm::inherits(&ty.native_type, "Resource");
            found.hint = hint(if resource {
                "RESOURCE_TYPE"
            } else {
                "NODE_TYPE"
            })?;
            found.hint_string = narrowest(ty)?.into();
        }
        TypeKind::Enum if ty.is_meta_type => found.kind = T::Dictionary as i64,
        TypeKind::Enum => {
            found.hint = hint("ENUM")?;
            found.hint_string = enum_hint(ty);
            found.usage |= CLASS_IS_ENUM;
            found.class_name = enum_name(ty).into();
        }
        _ => found.usage |= NIL_IS_VARIANT,
    }
    Ok(())
}
/// The type and the hint of an element, as `PROPERTY_HINT_TYPE_STRING` writes them.
fn prefixed(found: &Property) -> String {
    match found.hint {
        0 => format!("{}:{}", found.kind, found.hint_string),
        hint => format!("{}/{hint}:{}", found.kind, found.hint_string),
    }
}
fn type_string(kind: T, hint_string: String, found: &Property) -> Result<Property> {
    Ok(Property {
        hint: hint("TYPE_STRING")?,
        hint_string: hint_string.into(),
        ..Property::new(kind, &found.name)
    })
}

impl Class {
    /// The values of an annotation's arguments, converted to the types it takes.
    fn arguments(self: &Rc<Self>, annotation: &str, arguments: &[NodeId]) -> Result<Vec<Value>> {
        let values = arguments.iter().enumerate();
        values
            .map(|(i, id)| match (annotation, self.evaluate(*id)?) {
                ("@export_range", v) if i < 3 => v.cast(T::Float),
                ("@export_custom", v) if i != 1 => v.cast(T::Int),
                (_, v) => v.cast(T::String),
            })
            .collect()
    }

    /// `VariableNode::export_info`, if an annotation exports the variable.
    fn export_info(self: &Rc<Self>, node: NodeId, name: &str) -> Result<Option<Property>> {
        let tree = self.tree();
        let Kind::Variable { a, .. } = &tree[node].kind else {
            bail!("expected a variable")
        };
        let ty = &tree[node].datatype;
        let found = tree[node]
            .annotations
            .iter()
            .find_map(|id| match &tree[*id].kind {
                Kind::Annotation { name, arguments } if name.starts_with("@export") => {
                    Some((name.as_str(), arguments))
                }
                _ => None,
            });
        let Some((annotation, arguments)) = found else {
            return Ok(None);
        };
        let arguments = self.arguments(annotation, arguments)?;
        let argument = |i: usize| arguments.get(i).map_or(Ok("".into()), Value::to_text);
        let mut found = Property::new(T::Nil, name);
        match annotation {
            "@export_storage" => {
                found = property_of(ty, name)?;
                found.usage |= STORAGE;
                return Ok(Some(found));
            }
            "@export_custom" => {
                found.kind = builtin(ty) as i64;
                found.hint = arguments.first().context("no hint")?.to_int()?;
                found.hint_string = argument(1)?;
                if let Some(usage) = arguments.get(2) {
                    found.usage = i64::from(usage.to_int()? as u32);
                }
                return Ok(Some(found));
            }
            "@export_tool_button" => {
                found.kind = T::Callable as i64;
                found.hint = hint("TOOL_BUTTON")?;
                found.hint_string = match arguments.len() {
                    1 => argument(0)?,
                    _ => format!("{},{}", argument(0)?, argument(1)?).into(),
                };
                found.usage = EDITOR;
                return Ok(Some(found));
            }
            _ => {}
        }
        let (name, kind) = annotation_hint(annotation)
            .with_context(|| format!("the annotation {annotation} is unsupported"))?;
        found.kind = kind as i64;
        found.hint = hint(name)?;
        let shown: Vec<_> = arguments.iter().map(Value::show).collect::<Result<_>>()?;
        found.hint_string = shown.join(",").into();

        // The type of the value, when the variable has none.
        let initial = a.initializer.map(|id| &tree[id].datatype);
        let mut of = match initial {
            Some(initial) if ty.is_variant() && initial.is_set() => initial.clone(),
            _ => ty.clone(),
        };
        ensure!(!of.unknown, "the type of an exported variable is unknown");
        let whole = builtin(&of);
        // Annotations of arrays are about their elements.
        let is_array = if whole == T::Array && of.has_container_element_type(0) {
            of = of.get_container_element_type_or_variant(0);
            true
        } else if packed_element(whole).0 != T::Nil {
            of = DataType::builtin(packed_element(whole).0, of.type_source);
            true
        } else {
            false
        };
        let element = (of.kind == TypeKind::Builtin
            && of.builtin_type == T::Dictionary
            && of.has_container_element_type(0))
        .then(|| {
            let value = of.get_container_element_type_or_variant(1);
            of = of.get_container_element_type_or_variant(0);
            value
        });
        match annotation {
            "@export_range" if builtin(&of) == T::Int => found.kind = T::Int as i64,
            "@export_multiline" if element.is_some() || builtin(&of) == T::Dictionary => {
                // Godot looks at the type of the keys then.
                found.kind = match builtin(&of) {
                    T::Dictionary => T::Dictionary,
                    _ => T::String,
                } as i64;
            }
            "@export" => {
                export(&of, &mut found)?;
                if let Some(value) = element {
                    let key = prefixed(&found);
                    let mut of_value = Property::new(T::Nil, &found.name);
                    if value.is_variant() {
                        of_value.kind = builtin(&value) as i64;
                    } else {
                        export(&value, &mut of_value)?;
                    }
                    let both = format!("{key};{}", prefixed(&of_value));
                    found = type_string(T::Dictionary, both, &found)?;
                }
            }
            "@export_enum" => {
                found.kind = match builtin(&of) {
                    t @ (T::String | T::StringName) if of.kind == TypeKind::Builtin => t,
                    _ => T::Int,
                } as i64;
            }
            _ => {}
        }
        if is_array {
            found = type_string(whole, prefixed(&found), &found)?;
        }
        Ok(Some(found))
    }

    /// `GDScript::MemberInfo::property_info`.
    fn variable_info(self: &Rc<Self>, node: NodeId, name: &str) -> Result<Property> {
        let ty = &self.tree()[node].datatype;
        let Kind::Variable { a, .. } = &self.tree()[node].kind else {
            bail!("expected a variable")
        };
        ensure!(
            !ty.unknown || (a.datatype_specifier.is_none() && !a.infer_datatype),
            "the type of the variable {name} is unknown"
        );
        let mut found = property_of(ty, name)?;
        if let Some(exported) = self.export_info(node, name)? {
            if !ty.is_hard_type() || ty.is_variant() {
                found.kind = exported.kind;
                found.class_name = exported.class_name;
            }
            found.hint = exported.hint;
            found.hint_string = exported.hint_string;
            found.usage = exported.usage;
        } else if ty.kind == TypeKind::Enum && !ty.is_meta_type {
            found.hint = hint("ENUM")?;
            found.hint_string = enum_hint(ty);
        }
        found.usage |= SCRIPT_VARIABLE;
        Ok(found)
    }

    /// The variables and groups of this very class, or its static variables.
    fn variables(self: &Rc<Self>, of_class: bool) -> Result<Vec<Property>> {
        let mut found = vec![];
        for m in &self.data().members {
            match &self.tree()[m.node].kind {
                Kind::Variable { is_static, .. } if *is_static == of_class => {
                    found.push(self.variable_info(m.node, &m.name)?);
                }
                Kind::Annotation { name, arguments }
                    if m.kind == MemberKind::Group && !of_class =>
                {
                    let arguments = self.arguments(name, arguments)?;
                    let first = arguments.first().context("a group has no name")?;
                    let mut group = Property::new(T::Nil, &first.to_text()?);
                    group.usage = match name.as_str() {
                        "@export_category" => CATEGORY,
                        "@export_group" => GROUP,
                        "@export_subgroup" => SUBGROUP,
                        _ => bail!("the annotation {name} is unsupported"),
                    };
                    if let Some(prefix) = arguments.get(1) {
                        group.hint_string = prefix.to_text()?;
                    }
                    found.push(group);
                }
                _ => {}
            }
        }
        Ok(found)
    }

    /// `Script::get_class_category`.
    fn category(&self) -> Property {
        let path = self.resource_path();
        let name = match path.rsplit('/').next() {
            Some(file) if !file.is_empty() => file,
            _ => "Built-in script",
        };
        Property {
            hint_string: path.into(),
            usage: CATEGORY,
            ..Property::new(T::Nil, name)
        }
    }

    /// Whether Godot folds an expression into a constant, here the default
    /// value of a parameter, that can use the parameters before it.
    fn is_constant(self: &Rc<Self>, id: NodeId, parameters: &[&str]) -> Result<bool> {
        let tree = self.tree();
        let constant = |id: Option<NodeId>| match id {
            Some(id) => self.is_constant(id, parameters),
            None => Ok(false),
        };
        let all = |ids: &[Option<NodeId>]| -> Result<bool> {
            for id in ids {
                if !constant(*id)? {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        // A member of a class, or something that isn't one.
        let member = |m: &Member| {
            matches!(
                m.kind,
                MemberKind::Constant | MemberKind::Enum | MemberKind::EnumValue | MemberKind::Class
            )
        };
        if tree[id].is_constant {
            return Ok(true);
        }
        Ok(match &tree[id].kind {
            Kind::Literal { .. } | Kind::Preload { .. } => true,
            Kind::Identifier { name, .. } => {
                if parameters.contains(&name.as_str()) {
                    return Ok(false);
                }
                let scopes = self.scopes();
                match scopes.iter().find_map(|c| c.data().get_member(name)) {
                    Some(m) => member(m),
                    // The class of a script, when it isn't a constant gdanalyzer knows.
                    None => matches!(self.evaluate(id)?, Value::Class(_)),
                }
            }
            Kind::UnaryOp { operand, .. }
            | Kind::Cast { operand, .. }
            | Kind::TypeTest { operand, .. } => constant(*operand)?,
            Kind::BinaryOp { left, right, .. } => {
                all(&[*left, *right])?
                    && [left, right]
                        .iter()
                        .all(|id| id.is_some_and(|id| !is_shared(builtin(&tree[id].datatype))))
            }
            Kind::TernaryOp {
                condition,
                true_expr,
                false_expr,
            } => all(&[*condition, *true_expr, *false_expr])?,
            Kind::Subscript {
                base,
                index,
                is_attribute: false,
            } => all(&[*base, *index])?,
            Kind::Subscript {
                base: Some(base),
                index: Some(index),
                ..
            } => {
                let name = tree.name_of(*index);
                let of = &tree[*base].datatype;
                match of.kind {
                    TypeKind::Builtin if of.is_meta_type => {
                        let methods = engine().builtins.get(of.builtin_type.name());
                        !methods.is_some_and(|b| b.methods.contains_key(&name))
                    }
                    _ => match self.is_constant(*base, parameters)? {
                        true => match self.evaluate(*base)? {
                            Value::Class(class) => class
                                .chain()
                                .iter()
                                .find_map(|c| c.data().get_member(&name))
                                .is_some_and(member),
                            _ => true,
                        },
                        false => false,
                    },
                }
            }
            Kind::Call {
                callee: Some(callee),
                arguments,
                function_name,
                is_super: false,
                ..
            } if matches!(tree[*callee].kind, Kind::Identifier { .. }) => {
                let folded = match T::from_name(function_name) {
                    Some(t) => !is_shared(t),
                    None => {
                        matches!(
                            function_name.as_str(),
                            "convert"
                                | "type_exists"
                                | "char"
                                | "ord"
                                | "Color8"
                                | "len"
                                | "is_instance_of"
                        ) || engine().utility_functions.contains_key(function_name)
                            && !NOT_MATH.contains(&function_name.as_str())
                    }
                };
                let arguments: Vec<_> = arguments.iter().copied().map(Some).collect();
                folded && all(&arguments)?
            }
            _ => false,
        })
    }

    fn method(self: &Rc<Self>, node: NodeId, name: &str) -> Result<Method> {
        let tree = self.tree();
        let f = tree.function(node);
        let returns = &tree[node].datatype;
        ensure!(
            !returns.unknown || f.return_type.is_none() || name == "_init",
            "the type {name}() returns is unknown"
        );
        let returns = match name {
            "_init" | "_static_init" => Property {
                usage: 0,
                ..Property::new(T::Nil, "")
            },
            _ => property_of(returns, "")?,
        };
        let (mut args, mut defaults) = (vec![], vec![]);
        for id in &f.parameters {
            let Kind::Parameter(a) = &tree[*id].kind else {
                bail!("expected a parameter")
            };
            args.push(property_of(
                &tree[*id].datatype,
                &tree.name_of(a.identifier),
            )?);
            if let Some(init) = a.initializer {
                let earlier: Vec<_> = args.iter().map(|a| &*a.name).collect();
                defaults.push(match self.is_constant(init, &earlier)? {
                    true => self.evaluate(init)?.convert(&tree[*id].datatype)?,
                    false => Value::Nil,
                });
            }
        }
        let mut flags = NORMAL;
        for (is_set, flag) in [
            (f.is_abstract, VIRTUAL_REQUIRED),
            (f.is_static, STATIC),
            (f.rest_parameter.is_some(), VARARG),
        ] {
            if is_set {
                flags |= flag;
            }
        }
        Method::new(name, args, defaults, flags, returns)
    }

    fn methods(self: &Rc<Self>) -> Result<Vec<Method>> {
        let mut found = vec![];
        for class in self.chain() {
            for m in &class.data().members {
                match &class.tree()[m.node].kind {
                    Kind::Function(_) => found.push(class.method(m.node, &m.name)?),
                    Kind::Variable {
                        property: PropertyStyle::Inline,
                        setter,
                        getter,
                        ..
                    } => {
                        for (node, role) in [(setter, "setter"), (getter, "getter")] {
                            if let Some(node) = node {
                                found.push(class.method(*node, &format!("@{}_{role}", m.name))?);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(found)
    }

    fn signals(self: &Rc<Self>) -> Result<Vec<Method>> {
        let mut found = vec![];
        for class in self.chain() {
            let tree = class.tree();
            for m in &class.data().members {
                let Kind::Signal { parameters, .. } = &tree[m.node].kind else {
                    continue;
                };
                let args = parameters
                    .iter()
                    .map(|id| match &tree[*id].kind {
                        Kind::Parameter(a) => {
                            property_of(&tree[*id].datatype, &tree.name_of(a.identifier))
                        }
                        _ => bail!("expected a parameter"),
                    })
                    .collect::<Result<_>>()?;
                let nothing = Property::new(T::Nil, "");
                found.push(Method::new(&m.name, args, vec![], NORMAL, nothing)?);
            }
        }
        Ok(found)
    }

    /// The methods of a script that list what it has.
    pub fn listed(self: &Rc<Self>, name: &str) -> Result<Option<Value>> {
        Ok(Some(match name {
            "get_script_property_list" => {
                let mut found = vec![];
                for class in self.chain() {
                    found.push(class.category());
                    found.extend(class.variables(false)?);
                }
                properties(&found)?
            }
            "get_script_method_list" => methods(&self.methods()?)?,
            "get_script_signal_list" => methods(&self.signals()?)?,
            "get_script_constant_map" => self.constant_map()?,
            // The script is an object too.
            "get_property_list" => {
                let own = |class: &str, found: &mut Vec<Property>| {
                    if class == "GDScript" {
                        found.push(Property {
                            usage: STORAGE | INTERNAL,
                            ..Property::new(T::String, "script/source")
                        });
                        for class in self.chain().iter().rev() {
                            found.extend(class.variables(true)?);
                        }
                    }
                    Ok(())
                };
                properties(&native_properties("GDScript", own, |_| Ok(()))?)?
            }
            "get_method_list" => methods(&native_methods("GDScript")?)?,
            "get_signal_list" => methods(&native_signals("GDScript")?)?,
            _ => return Ok(None),
        }))
    }
}

// ---- Objects ----

impl Obj {
    /// `GDScriptInstance::validate_property`.
    fn validate_in_script(&self, property: &mut Property) -> Result<()> {
        for class in self.class.iter().flat_map(Class::chain) {
            let Some(f) = class.own_function("_validate_property") else {
                continue;
            };
            let value = property.value()?;
            match vm::call_function(&class, f, Some(self.clone()), vec![value.clone()], &[]) {
                Err(e) if matches!(e.downcast_ref(), Some(Fault::Call(_))) => {}
                result => {
                    result?;
                    let Value::Dict(dict) = value else {
                        bail!("expected a dictionary")
                    };
                    *property = Property::new(T::Nil, "");
                    return property.update(&dict);
                }
            }
        }
        Ok(())
    }

    /// What `_get_property_list` of a class gives. `None` when Godot then
    /// leaves out the rest of the script's properties.
    fn dynamic_properties(&self, class: &Rc<Class>) -> Result<Option<Vec<Property>>> {
        let mut found = vec![];
        let Some(f) = class.own_function("_get_property_list") else {
            return Ok(Some(found));
        };
        let given = match vm::call_function(class, f, Some(self.clone()), vec![], &[]) {
            Err(e) if matches!(e.downcast_ref(), Some(Fault::Call(_))) => return Ok(Some(found)),
            given => given?,
        };
        let Value::Array(given) = given else {
            failed(
                "ret.get_type() != Variant::ARRAY",
                "Wrong type for \"_get_property_list()\", must be an array of dictionaries.",
            )?;
            return Ok(None);
        };
        if given.ty.as_ref().map(|ty| builtin(ty)) != Some(T::Dictionary) {
            thread_local! {
                static TOLD: Cell<bool> = const { Cell::new(false) };
            }
            if !TOLD.replace(true) {
                let of = given.ty.as_ref();
                let of =
                    of.map_or_else(String::new, |ty| format!("[{}]", typing::element_name(ty)));
                report(
                    &format!(
                        "\"_get_property_list()\" should return \"Array[Dictionary]\", not \
                         \"Array{of}\". The old behavior is supported for compatibility and may \
                         be removed in the future. This message is printed once and will not be \
                         repeated for similar errors."
                    ),
                    "",
                );
            }
        }
        let skip = |condition: &str| {
            report(
                &format!("Condition \"{condition}\" is true. Continuing."),
                "",
            );
        };
        for item in given.items.borrow().iter() {
            let nothing = Rc::new(Dict::default());
            let dict = match item {
                Value::Dict(dict) => dict,
                _ => &nothing,
            };
            if let Some(key) = ["name", "type"]
                .iter()
                .find(|key| dict.get(&text(key)).is_none())
            {
                skip(&format!("!d.has(\"{key}\")"));
                continue;
            }
            let mut property = Property::new(T::Nil, "");
            property.update(dict)?;
            if property.name.is_empty() && property.usage & STORAGE != 0 {
                skip("pinfo.name.is_empty() && (pinfo.usage & PROPERTY_USAGE_STORAGE)");
            } else if !(0..=T::PackedVector4Array as i64).contains(&property.kind) {
                skip("pinfo.type < 0 || pinfo.type >= Variant::VARIANT_MAX");
            } else {
                found.push(property);
            }
        }
        Ok(Some(found))
    }

    /// `GDScriptInstance::get_property_list`.
    fn script_properties(&self, found: &mut Vec<Property>) -> Result<()> {
        for class in self.class.iter().flat_map(Class::chain) {
            let Some(dynamic) = self.dynamic_properties(&class)? else {
                break;
            };
            found.push(class.category());
            for mut property in class.variables(false)?.into_iter().chain(dynamic) {
                self.validate_in_script(&mut property)?;
                found.push(property);
            }
        }
        Ok(())
    }

    fn property_list(&self) -> Result<Value> {
        let class = self.class_name();
        let check = |property: &mut Property| self.validate_in_script(property);
        let mut found = native_properties(class, |_, _| Ok(()), check)?;
        self.script_properties(&mut found)?;
        for (name, value) in self.metadata() {
            let mut property = Property::new(value.kind(), &format!("metadata/{name}"));
            if value.kind() == T::Object {
                property.hint = hint("RESOURCE_TYPE")?;
                property.hint_string = "Resource".into();
                if matches!(value, Value::Class(_)) {
                    property.hint_string = "Script".into();
                    property.usage |= NEVER_DUPLICATE;
                }
            }
            found.push(property);
        }
        properties(&found)
    }

    /// The methods of an object that list what it has.
    pub fn listed(&self, name: &str) -> Result<Option<Value>> {
        let class = self.class_name();
        Ok(Some(match name {
            // One a script made: what it compiled isn't known here.
            _ if self.is_native("Script") => return Ok(None),
            "get_property_list" => self.property_list()?,
            "get_method_list" => {
                let mut found = native_methods(class)?;
                if let Some(class) = &self.class {
                    found.extend(class.methods()?);
                }
                methods(&found)?
            }
            "get_signal_list" => {
                let mut found = match &self.class {
                    Some(class) => class.signals()?,
                    None => vec![],
                };
                found.extend(native_signals(class)?);
                methods(&found)?
            }
            _ => return Ok(None),
        }))
    }
}
