//! `ClassDB`: what scripts can ask about the classes of Godot.
use super::{
    extension::{self, engine},
    faults::{self, CallFaultKind, refused, report},
    members::{Method, Property, list, methods, properties},
    resource::written,
    value::{Arr, Callable, Dict, Value, array, text},
    vm,
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::{DataType, TypeSource, VariantType as T};
use gdsyntax::resource::{AstNode, Value as Written};
use indexmap::IndexMap;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    rc::Rc,
};

/// What ClassDB has, as conformance/members.py writes it.
const CLASSES: &str = include_str!("members.tres");
/// The names some classes had in Godot 3, and those of today: `add_compatibility_class`.
const RENAMED: &str = include_str!("renamed.txt");

const API_NONE: i64 = 4;
const API_EDITOR: i64 = 1;
const API_EXTENSION: i64 = 2;
const API_EDITOR_EXTENSION: i64 = 3;

/// A class, in the order Godot registers them. Its members are only read when asked for.
struct Class {
    parent: &'static str,
    can_instantiate: bool,
    api: i64,
    is_exposed: bool,
    /// Its section of the file.
    section: &'static str,
    native: OnceCell<Rc<Native>>,
}

/// What one class adds to those it inherits.
#[derive(Default)]
pub struct Native {
    pub properties: Vec<Property>,
    /// The setter and the getter of each property. Groups have none.
    accessors: Vec<[Rc<str>; 2]>,
    pub methods: Vec<Method>,
    pub virtuals: Vec<Method>,
    pub signals: Vec<Method>,
    enums: Vec<Enum>,
    constants: Vec<Constant>,
    defaults: Vec<Default>,
    /// The only default values an abstract class has for Godot.
    set: Vec<Default>,
    /// Whether the default values of its properties are in the file.
    has_defaults: bool,
}
struct Enum {
    name: Rc<str>,
    is_bitfield: bool,
    constants: Vec<Value>,
}
struct Constant {
    name: Rc<str>,
    value: i64,
    of: Rc<str>,
}
struct Default {
    property: Rc<str>,
    /// `None` for an object.
    value: Option<Value>,
}

/// A member, as `GDType` keeps them: a name stands for only one in a class.
enum Member<'a> {
    Property(&'a [Rc<str>; 2]),
    Method(&'a Method),
    Signal(&'a Method),
    Enum(&'a Enum),
    Constant(&'a Constant),
}

/// A value of the file, with what resource files leave out: the null object, the
/// empty values of some types, and the type of the elements of an array.
pub fn typed(v: &Written) -> Result<Value> {
    let source = v.syntax().text().to_string();
    let source = source.trim_start();
    match source {
        "nil" => return Ok(Value::Empty(T::Object)),
        "RID()" => return Ok(Value::Empty(T::Rid)),
        "Callable()" => return Ok(Value::Empty(T::Callable)),
        _ => {}
    }
    // These numbers are exact: Godot has them in its code, and rounds those it reads in a file.
    if v.as_int().is_none()
        && let Ok(number) = source.parse()
    {
        return Ok(Value::Float(number));
    }
    let element = source.strip_prefix("Array[");
    if element.is_none() && !source.starts_with('[') {
        return written(v);
    }
    let items = v.items().iter().map(typed).collect::<Result<Vec<_>>>()?;
    let ty = element.and_then(|e| e.split_once(']')).map(|(name, _)| {
        let source = TypeSource::AnnotatedExplicit;
        match T::from_name(name) {
            Some(t) => DataType::builtin(t, source),
            None => DataType::native(name, source),
        }
    });
    Ok(Value::Array(Rc::new(Arr {
        items: items.into(),
        ty: ty.map(Into::into),
        ..std::default::Default::default()
    })))
}

impl Native {
    /// What an extension registered in a class.
    pub fn extension(
        methods: Vec<Method>,
        virtuals: Vec<Method>,
        signals: Vec<Method>,
        properties: &[extension::Exposed],
        constants: &[extension::Constant],
    ) -> Self {
        let mut class = Self {
            methods,
            virtuals,
            signals,
            ..Self::default()
        };
        for exposed in properties {
            class
                .accessors
                .push([exposed.setter.clone(), exposed.getter.clone()]);
            class.properties.push(exposed.property.clone());
        }
        for constant in constants {
            class.constants.push(Constant {
                name: constant.name.clone(),
                value: constant.value,
                of: constant.of.clone(),
            });
            if constant.of.is_empty() {
                continue;
            }
            let known = class.enums.iter().position(|e| e.name == constant.of);
            let known = known.unwrap_or_else(|| {
                class.enums.push(Enum {
                    name: constant.of.clone(),
                    is_bitfield: constant.is_bitfield,
                    constants: vec![],
                });
                class.enums.len() - 1
            });
            class.enums[known]
                .constants
                .push(Value::Name(constant.name.clone()));
        }
        class
    }

    fn read(section: &str) -> Result<Self> {
        let parsed = gdsyntax::resource::parse_config(format!("[class]\n{section}"));
        ensure!(!parsed.has_errors(), "invalid members.tres");
        let mut class = Self {
            has_defaults: true,
            ..Self::default()
        };
        let sections = parsed.file().sections();
        for line in sections.flat_map(|section| section.properties()) {
            let value = typed(&line.value().context("missing value")?)?;
            let parts = value.items().context("expected a list")?;
            let name = |i: usize| parts.get(i).context("a name is missing")?.to_text();
            match line.key().as_str() {
                "property" => {
                    class.accessors.push([name(0)?, name(1)?]);
                    class.properties.push(Property::read(&parts[2..])?);
                }
                "method" => class.methods.push(Method::read(&parts)?),
                "virtual" => class.virtuals.push(Method::read(&parts)?),
                "signal" => class.signals.push(Method::read(&parts)?),
                "enum" => class.enums.push(Enum {
                    name: name(0)?,
                    is_bitfield: parts[1].truthy(),
                    constants: parts[2].items().context("expected names")?,
                }),
                "constant" => class.constants.push(Constant {
                    name: name(0)?,
                    value: parts[1].to_int()?,
                    of: if parts.len() > 2 { name(2)? } else { "".into() },
                }),
                "default" if parts.is_empty() => class.has_defaults = false,
                key @ ("default" | "set") => {
                    let found = Default {
                        property: name(0)?,
                        value: parts.get(1).cloned(),
                    };
                    match key {
                        "set" => class.set.push(found),
                        _ => class.defaults.push(found),
                    }
                }
                key => bail!("unknown key {key} in members.tres"),
            }
        }
        Ok(class)
    }

    fn member(&self, name: &str) -> Option<Member<'_>> {
        let named = |methods: &'_ [Method]| methods.iter().position(|m| &*m.name == name);
        if let Some(i) = named(&self.methods) {
            return Some(Member::Method(&self.methods[i]));
        }
        if let Some(i) = named(&self.signals) {
            return Some(Member::Signal(&self.signals[i]));
        }
        let mut properties = self.properties.iter().zip(&self.accessors);
        if let Some((_, accessors)) = properties.find(|(p, _)| &*p.name == name && !p.is_group()) {
            return Some(Member::Property(accessors));
        }
        if let Some(of) = self.enums.iter().find(|e| &*e.name == name) {
            return Some(Member::Enum(of));
        }
        let constant = self.constants.iter().find(|c| &*c.name == name)?;
        Some(Member::Constant(constant))
    }
}

/// The first line of a section: `class = [&"Node", true, 0, true]`.
fn read_class(section: &'static str) -> Option<(&'static str, Class)> {
    let (name, rest) = section.split_once("]\nclass = [")?;
    let mut parts = rest.split_once("]\n")?.0.split(", ");
    let class = Class {
        parent: parts.next()?.trim_matches(['&', '"']),
        can_instantiate: parts.next()? == "true",
        api: parts.next()?.parse().ok()?,
        is_exposed: parts.next()? == "true",
        section: rest.split_once('\n')?.1,
        native: OnceCell::new(),
    };
    Some((name, class))
}

type Classes = IndexMap<&'static str, &'static Class>;
thread_local! {
    /// Godot's classes, and those with the ones of the extensions.
    static KNOWN: OnceCell<&'static Classes> = const { OnceCell::new() };
    static EXTENDED: Cell<Option<&'static Classes>> = const { Cell::new(None) };
}

/// The extensions changed what they registered.
pub fn forget_extensions() {
    EXTENDED.set(None);
}

fn classes() -> Result<&'static Classes> {
    if let Some(known) = EXTENDED.get() {
        return Ok(known);
    }
    let known = KNOWN.with(|known| {
        if let Some(known) = known.get() {
            return Ok(*known);
        }
        let sections = CLASSES.split("\n[").skip(1);
        // They last as long as the program.
        let read = |section| read_class(section).map(|(name, c)| (name, &*Box::leak(c.into())));
        let read: Option<Classes> = sections.map(read).collect();
        let read: &Classes = Box::leak(Box::new(read.context("invalid members.tres")?));
        anyhow::Ok(*known.get_or_init(|| read))
    })?;
    let added = extension::classes();
    if added.is_empty() {
        return Ok(known);
    }
    // Godot registers the classes of the editor after those of the SCENE level.
    let editor = known.values().position(|c| c.api == API_EDITOR);
    let editor = editor.unwrap_or(known.len());
    let mut extended = Classes::with_capacity(known.len() + added.len());
    extended.extend(known.iter().take(editor));
    let (last, first): (Vec<_>, Vec<_>) = added.into_iter().partition(|c| c.is_editor);
    let describe = |class: std::rc::Rc<extension::Class>| {
        let described = Class {
            parent: extension::immortal(&class.parent),
            can_instantiate: class.info.create.is_some()
                && class.info.is_virtual == 0
                && class.info.is_abstract == 0,
            api: match class.is_editor {
                true => API_EDITOR_EXTENSION,
                false => API_EXTENSION,
            },
            is_exposed: class.info.is_exposed != 0,
            section: "",
            native: OnceCell::from(Rc::new(class.members())),
        };
        (class.name, &*Box::leak(described.into()))
    };
    extended.extend(first.into_iter().map(describe));
    extended.extend(known.iter().skip(editor));
    extended.extend(last.into_iter().map(describe));
    let extended: &Classes = Box::leak(Box::new(extended));
    EXTENDED.set(Some(extended));
    Ok(extended)
}

/// The property that a method writes, or reads when `side` is 1.
pub fn property_of(class: &str, method: &str, side: usize) -> Result<Option<&'static str>> {
    let chain = natives(class)?;
    Ok(chain.iter().find_map(|(_, native)| {
        let at = (native.accessors.iter()).position(|accessors| &*accessors[side] == method)?;
        Some(extension::immortal(&native.properties[at].name))
    }))
}

/// The class that has a method with a MethodBind, its hash and its default values.
pub fn bound_method(class: &str, name: &str) -> Result<Option<(&'static str, i64, Vec<Value>)>> {
    Ok(natives(class)?.into_iter().find_map(|(owner, native)| {
        let found = native.methods.iter().find(|m| &*m.name == name)?;
        Some((owner, found.hash_id(), found.defaults().to_vec()))
    }))
}
/// The hash of a virtual method, or 0.
pub fn virtual_hash(class: &str, name: &str) -> i64 {
    let chain = natives(class).unwrap_or_default();
    let found = chain
        .iter()
        .find_map(|(_, c)| c.virtuals.iter().find(|m| &*m.name == name));
    found.map_or(0, Method::hash_id)
}

/// A class and those it inherits, nearest first. Empty when there is no such class.
pub fn natives(class: &str) -> Result<Vec<(&'static str, Rc<Native>)>> {
    let known = classes()?;
    let mut chain = vec![];
    let mut next = known.get_key_value(class);
    while let Some((name, class)) = next {
        if class.native.get().is_none() {
            let _ = class.native.set(Native::read(class.section)?.into());
        }
        chain.push((*name, class.native.get().context("no members")?.clone()));
        next = known.get_key_value(class.parent);
    }
    Ok(chain)
}

pub fn native_methods(class: &str) -> Result<Vec<Method>> {
    Ok(all_methods(&natives(class)?))
}
fn all_methods(chain: &[(&str, Rc<Native>)]) -> Vec<Method> {
    let bound = chain.iter().flat_map(|(_, c)| &c.methods);
    let virtuals = chain.iter().flat_map(|(_, c)| &c.virtuals);
    bound.chain(virtuals).cloned().collect()
}
pub fn native_signals(class: &str) -> Result<Vec<Method>> {
    let chain = natives(class)?;
    let signals = chain.iter().rev().flat_map(|(_, c)| &c.signals);
    Ok(signals.cloned().collect())
}

fn names<'a>(found: impl IntoIterator<Item = &'a str>) -> Result<Value> {
    array(found.into_iter().map(text).collect()).cast(T::PackedStringArray)
}
fn is_parent(class: &str, base: &str) -> Result<bool> {
    let known = classes()?;
    let mut next = known.get_key_value(class);
    while let Some((name, class)) = next {
        if *name == base {
            return Ok(true);
        }
        next = known.get_key_value(class.parent);
    }
    Ok(false)
}

/// Runs a method of ClassDB. Its arguments have the types it declares.
/// Whether Godot knows this class.
pub fn exists(name: &str) -> Result<bool> {
    Ok(classes()?.contains_key(name))
}
/// Whether scripts can make one. Godot reports a class that it doesn't know.
pub fn can_instantiate(name: &str) -> Result<bool> {
    Ok(call("can_instantiate", &[Value::Name(name.into())])?.truthy())
}

pub fn call(method: &str, args: &[Value]) -> Result<Value> {
    if method == "get_class_list" {
        let mut found: Vec<_> = classes()?.keys().copied().collect();
        found.sort_unstable();
        return names(found);
    }
    if let ("class_get_property" | "class_set_property", [object, rest @ ..]) = (method, args) {
        return property(object, rest);
    }
    let name = args.first().context("no class")?.to_text()?;
    let class = classes()?.get(&*name);
    let about = |i: usize| args.get(i).context("an argument is missing")?.to_text();
    // The methods that print an error, and those that don't.
    match (method, class) {
        ("class_exists", _) => return Ok(Value::Bool(class.is_some())),
        ("is_parent_class", _) => return is_parent(&name, &about(1)?).map(Value::Bool),
        ("get_inheriters_from_class", _) => {
            let mut found = vec![];
            for other in classes()?.keys() {
                if **other != *name && is_parent(other, &name)? {
                    found.push(*other);
                }
            }
            return names(found);
        }
        ("class_call_static", _) => return call_static(&name, &about(1)?, &args[2..]),
        ("class_get_property_default_value", _) => {
            return default_value(&name, class.copied(), &about(1)?);
        }
        ("class_get_signal", None) => return Ok(Value::Dict(Rc::new(Dict::default()))),
        ("class_get_enum_list", None) => return names([]),
        ("class_get_property_list", None) => return list([].into_iter()),
        ("class_has_method" | "class_has_signal" | "class_has_integer_constant", None) => {
            return Ok(Value::Bool(false));
        }
        ("class_get_property_getter" | "class_get_property_setter", None) => {
            return Ok(Value::Name("".into()));
        }
        ("class_get_method_argument_count", None) => return Ok(Value::Int(0)),
        ("class_get_integer_constant", None) => return no_constant(),
        _ => {}
    }
    let mut today = &*name;
    let class = match (method, class) {
        // They know the classes by their old names too.
        ("instantiate" | "is_class_enabled", _) if class.is_none_or(|c| !c.can_instantiate) => {
            let mut renamed = RENAMED.lines().filter_map(|line| line.split_once(' '));
            if let Some((_, found)) = renamed.find(|(old, _)| *old == &*name) {
                today = found;
            }
            classes()?.get(today)
        }
        _ => class,
    };
    let Some(class) = class else {
        return unknown(method, &name);
    };
    match method {
        "get_parent_class" => return Ok(Value::Name(class.parent.into())),
        "can_instantiate" => return Ok(Value::Bool(class.can_instantiate)),
        "is_class_enabled" => return Ok(Value::Bool(true)),
        "is_class_exposed" => return Ok(Value::Bool(class.is_exposed)),
        "class_get_api_type" => return Ok(Value::Int(class.api)),
        "instantiate" => return instantiate(&name, today, class),
        _ => {}
    }

    // Whether what the class inherits is left out.
    let alone = match method {
        "class_get_method_list"
        | "class_get_property_list"
        | "class_get_signal_list"
        | "class_get_enum_list"
        | "class_get_integer_constant_list" => args.get(1),
        _ => args.get(2),
    };
    let mut chain = natives(&name)?;
    if alone.is_some_and(Value::truthy) {
        chain.truncate(1);
    }
    let from_base = || chain.iter().rev().map(|(_, c)| c);
    match method {
        "class_get_method_list" => return methods(&all_methods(&chain)),
        "class_get_property_list" => {
            let found: Vec<_> = chain.iter().flat_map(|(_, c)| &c.properties).collect();
            return properties(found);
        }
        "class_get_signal_list" => return methods(from_base().flat_map(|c| &c.signals)),
        "class_get_enum_list" => {
            return names(from_base().flat_map(|c| &c.enums).map(|e| &*e.name));
        }
        "class_get_integer_constant_list" => {
            return names(from_base().flat_map(|c| &c.constants).map(|c| &*c.name));
        }
        _ => {}
    }

    let wanted = about(1)?;
    let found = chain.iter().find_map(|(_, c)| c.member(&wanted));
    Ok(match (method, found) {
        ("class_has_method", found) => Value::Bool(matches!(found, Some(Member::Method(_)))),
        ("class_has_signal", found) => Value::Bool(matches!(found, Some(Member::Signal(_)))),
        ("class_has_enum", found) => Value::Bool(matches!(found, Some(Member::Enum(_)))),
        ("class_has_integer_constant", found) => {
            Value::Bool(matches!(found, Some(Member::Constant(_))))
        }
        ("is_class_enum_bitfield", found) => {
            Value::Bool(matches!(found, Some(Member::Enum(of)) if of.is_bitfield))
        }
        ("class_get_signal", Some(Member::Signal(signal))) => signal.value()?,
        ("class_get_signal", _) => Value::Dict(Rc::new(Dict::default())),
        ("class_get_method_argument_count", Some(Member::Method(method))) => {
            Value::Int(method.args.len() as i64)
        }
        ("class_get_method_argument_count", _) => Value::Int(0),
        ("class_get_property_setter", Some(Member::Property([setter, _]))) => {
            Value::Name(setter.clone())
        }
        ("class_get_property_getter", Some(Member::Property([_, getter]))) => {
            Value::Name(getter.clone())
        }
        ("class_get_integer_constant_enum", Some(Member::Constant(constant))) => {
            Value::Name(constant.of.clone())
        }
        (
            "class_get_property_setter"
            | "class_get_property_getter"
            | "class_get_integer_constant_enum",
            _,
        ) => Value::Name("".into()),
        ("class_get_integer_constant", Some(Member::Constant(constant))) => {
            Value::Int(constant.value)
        }
        ("class_get_integer_constant", _) => return no_constant(),
        ("class_get_enum_constants", Some(Member::Enum(of))) => {
            array(of.constants.clone()).cast(T::PackedStringArray)?
        }
        ("class_get_enum_constants", found) => {
            let condition = match found {
                Some(_) => "Condition \"member->type != GDType::Member::Type::ENUM\" is true.",
                None => "Parameter \"member\" is null.",
            };
            return refused(names([])?, condition, "");
        }
        _ => bail!("ClassDB.{method}() is unsupported"),
    })
}

fn no_constant() -> Result<Value> {
    let condition = "Condition \"!found\" is true. Returning: 0";
    refused(Value::Int(0), condition, "")
}

/// What a method says of a class that doesn't exist.
fn unknown(method: &str, class: &str) -> Result<Value> {
    let (value, parameter, why) = match method {
        "get_parent_class" => (Value::Name("".into()), "ti", 1),
        "can_instantiate" | "is_class_enabled" | "is_class_exposed" => {
            (Value::Bool(false), "ti", 1)
        }
        "instantiate" => (Value::Nil, "ti", 1),
        "class_get_api_type" => (Value::Int(API_NONE), "ti", 1),
        "class_get_signal_list" => (list([].into_iter())?, "type", 2),
        "class_get_integer_constant_list" | "class_get_enum_constants" => (names([])?, "type", 2),
        "class_get_method_list" => (list([].into_iter())?, "type", 0),
        "class_get_integer_constant_enum" => (Value::Name("".into()), "type", 0),
        "class_has_enum" | "is_class_enum_bitfield" => (Value::Bool(false), "type", 0),
        _ => bail!("ClassDB.{method}() is unsupported"),
    };
    let why = match why {
        0 => String::new(),
        1 => format!("Cannot get class '{class}'."),
        _ => format!("Cannot get class \"{class}\"."),
    };
    refused(value, &format!("Parameter \"{parameter}\" is null."), &why)
}

/// Makes an object of the class `today`, which a script can call by an older name.
fn instantiate(name: &str, today: &str, class: &Class) -> Result<Value> {
    if !class.is_exposed {
        let why = format!("Class '{name}' isn't exposed.");
        return refused(
            Value::Nil,
            "Condition \"!ti->exposed\" is true. Returning: nullptr",
            &why,
        );
    }
    let can_create = engine().classes.get(today).is_some_and(|c| c.instantiable);
    if !class.can_instantiate && !(class.api == API_EDITOR && can_create) {
        let why = format!("Class '{name}' or its base class cannot be instantiated.");
        return refused(Value::Nil, "Parameter \"ti->creation_func\" is null.", &why);
    }
    if !class.can_instantiate {
        report(
            &format!("Class '{name}' can only be instantiated by editor."),
            "",
        );
        return Ok(Value::Nil);
    }
    // Singletons, and the classes that report an error.
    let chain = natives(today)?;
    ensure!(
        chain.first().is_some_and(|(_, c)| c.has_defaults),
        "ClassDB.instantiate(\"{name}\") is unsupported"
    );
    vm::create(today).map(Value::Object)
}

/// The value a property has in a new object of the class, if Godot knows it.
pub fn default_of(name: &str, property: &str) -> Result<Option<Value>> {
    let chain = natives(name)?;
    ensure!(
        chain.first().is_some_and(|(_, c)| c.has_defaults),
        "the default values of {name} are unsupported"
    );
    let mut defaults = chain.iter().flat_map(|(_, c)| &c.defaults);
    let Some(found) = defaults.find(|d| &*d.property == property) else {
        return Ok(None);
    };
    let value = found.value.clone();
    value
        .with_context(|| format!("the default value of {name}.{property} is unsupported"))
        .map(Some)
}

/// `class_get_property_default_value`. Godot makes an object of the class to read them.
fn default_value(name: &str, class: Option<&Class>, property: &str) -> Result<Value> {
    thread_local! {
        static TOLD: RefCell<HashSet<String>> = RefCell::default();
    }
    let Some(class) = class else {
        // Godot only looks for a class once.
        if TOLD.with(|told| told.borrow_mut().insert(name.into())) {
            unknown("can_instantiate", name)?;
        }
        return Ok(Value::Nil);
    };
    let chain = natives(name)?;
    ensure!(
        chain.first().is_some_and(|(_, c)| c.has_defaults),
        "the default values of {name} are unsupported"
    );
    let has = |d: &&Default| &*d.property == property;
    let found = match class.can_instantiate {
        true => chain.iter().flat_map(|(_, c)| &c.defaults).find(has),
        false => chain.first().and_then(|(_, c)| c.set.iter().find(has)),
    };
    let Some(found) = found else {
        return Ok(Value::Nil);
    };
    let value = found.value.clone();
    value.with_context(|| format!("the default value of {name}.{property} is unsupported"))
}

/// `class_get_property` and, with a value, `class_set_property`.
fn property(object: &Value, rest: &[Value]) -> Result<Value> {
    const UNAVAILABLE: i64 = 2;
    const INVALID_DATA: i64 = 30;
    const INVALID_PARAMETER: i64 = 31;
    let object = match object {
        Value::Object(object) => object,
        Value::Nil | Value::Empty(_) => {
            let value = match rest {
                [_] => Value::Nil,
                _ => Value::Int(INVALID_PARAMETER),
            };
            return refused(value, "Required object \"p_object\" is null.", "");
        }
        _ => bail!("the properties of a script are unsupported in ClassDB"),
    };
    let name = rest.first().context("no property")?.to_text()?;
    let chain = natives(&object.native)?;
    ensure!(
        !chain.is_empty(),
        "the members of {} are unsupported",
        object.native
    );
    let found = chain.iter().find_map(|(_, c)| c.member(&name));
    let Some(value) = rest.get(1) else {
        return Ok(match found {
            Some(Member::Property([_, getter])) if getter.is_empty() => Value::Nil,
            Some(Member::Property(_)) => object
                .native_property(&name)?
                .with_context(|| format!("{}.{name} is unsupported", object.native))?,
            Some(Member::Constant(constant)) => Value::Int(constant.value),
            Some(Member::Signal(_)) => Value::Signal(object.clone(), name),
            None if &*name != "free" => Value::Nil,
            Some(Member::Enum(_)) => Value::Nil,
            Some(Member::Method(_)) | None => {
                Value::Callable(Callable::Method(Value::Object(object.clone()), name).into())
            }
        });
    };
    Ok(Value::Int(match found {
        None => UNAVAILABLE,
        Some(Member::Property([setter, _]))
            if !setter.is_empty() && object.set_native_property(&name, value.clone())? =>
        {
            0
        }
        Some(_) => INVALID_DATA,
    }))
}

fn call_static(class: &str, name: &str, args: &[Value]) -> Result<Value> {
    let why = match vm::native_method(class, name) {
        Some(method) if method.is_static => {
            return vm::static_call(class, method, name, args.to_vec());
        }
        Some(_) => format!("Method '{name}' in base '{class}' is not static."),
        None => format!("Nonexistent method '{name}' in base '{class}'."),
    };
    report("Method/function failed. Returning: Variant()", &why);
    Err(faults::call(CallFaultKind::NoMethod, args.len() + 2))
}
