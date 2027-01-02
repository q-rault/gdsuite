//! Classes, calls, statements and expressions.
use super::{
    builtins,
    cache::{self, Mode},
    compiled,
    extension::{self, engine},
    faults::{self, CallFaultKind, Fault, demand, fault, report},
    object::{Native, Obj, WeakObj},
    ops, resource, saver, system, typing,
    value::{Callable, Dict, Value, array, text, typed},
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use corosensei::{
    Coroutine, CoroutineResult, Yielder,
    stack::{DefaultStack, Stack},
};
use gdanalyzer::{
    ast::{
        AssignOp, Assignable, BinaryOp, Kind, Member, MemberKind, NodeId, PatternKind,
        PropertyStyle, UnaryOp,
    },
    engine::{Method, NativeClass},
    project::{Project, resolve_path},
    script::ParsedScript,
    types::{DataType, TypeKind, VariantType as T},
    variant::Variant,
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    path::Path,
    rc::Rc,
};

/// A loaded script lives until the process ends, so that functions and
/// closures can refer to its tree.
type Script = &'static ParsedScript;
/// The names in a lambda, and whether it needs the object around it.
type Names = Rc<(Vec<&'static str>, bool)>;

const MAIN_STACK: usize = 256 << 20;
const TASK_STACK: usize = 8 << 20;
/// How many functions of scripts can call each other.
const MAX_DEPTH: usize = 2048;
/// What a call may still need below the point where it is checked.
const STACK_RESERVE: usize = 512 << 10;

/// How the paths of the scripts that have no file start.
const UNSAVED: &str = "gdscript://";

#[derive(Default)]
struct Runtime {
    project: Cell<Option<&'static Project>>,
    scripts: RefCell<HashMap<String, Script>>,
    classes: RefCell<HashMap<(usize, u32), Rc<Class>>>,
    captures: RefCell<HashMap<(usize, u32), Names>>,
    ids: Cell<u64>,
    deferred: RefCell<VecDeque<(Value, Vec<Value>)>>,
    /// An error raised where no caller could receive it.
    error: RefCell<Option<anyhow::Error>>,
    yielders: RefCell<Vec<*const Yielder<Value, Value>>>,
    stack_limit: Cell<usize>,
    /// The functions of scripts that are running.
    levels: RefCell<Vec<Level>>,
    /// The line that runs in the last one.
    line: Cell<i32>,
    tree: RefCell<Option<Obj>>,
    autoloads: RefCell<HashMap<String, Obj>>,
    /// Those of the engine a script asked for, and those scripts registered.
    singletons: RefCell<HashMap<Rc<str>, Obj>>,
    registered: RefCell<HashMap<Rc<str>, Obj>>,
    /// The files being loaded, each inside the one before.
    loading: RefCell<Vec<String>>,
    /// What scripts preload stays loaded with them.
    preloaded: RefCell<HashMap<String, Obj>>,
    /// The number of names given to nodes that had none.
    names: Cell<u64>,
}

thread_local! {
    static RT: Runtime = Runtime::default();
}

pub fn next_id() -> u64 {
    RT.with(|rt| {
        rt.ids.set(rt.ids.get() + 1);
        rt.ids.get()
    })
}
/// The number of a generated node name. Godot's first is 2.
pub fn next_name() -> u64 {
    RT.with(|rt| {
        rt.names.set(rt.names.get() + 1);
        rt.names.get() + 1
    })
}
pub fn set_tree(tree: Obj) {
    RT.with(|rt| rt.tree.replace(Some(tree)));
}
pub fn tree() -> Result<Obj> {
    RT.with(|rt| rt.tree.borrow().clone())
        .context("there is no scene tree")
}
pub fn set_autoload(name: &str, node: &Obj) {
    RT.with(|rt| rt.autoloads.borrow_mut().insert(name.into(), node.clone()));
}
/// A singleton of the engine.
pub fn singleton(name: &str) -> Obj {
    RT.with(|rt| {
        let mut made = rt.singletons.borrow_mut();
        let new = || Obj::with(name, None, super::object::Native::Singleton);
        made.entry(name.into()).or_insert_with(new).clone()
    })
}
pub fn find_singleton(name: &str) -> Option<Value> {
    if engine().singletons.contains(name) {
        return Some(Value::Object(singleton(name)));
    }
    RT.with(|rt| rt.registered.borrow().get(name).cloned().map(Value::Object))
}
pub fn register_singleton(name: &str, object: &Obj) {
    RT.with(|rt| (rt.registered.borrow_mut()).insert(name.into(), object.clone()));
}
/// Tells whether a script had registered it.
pub fn unregister_singleton(name: &str) -> bool {
    let found = RT.with(|rt| rt.registered.borrow_mut().remove(name));
    found.is_some()
}
pub fn record_error(e: anyhow::Error) {
    RT.with(|rt| {
        rt.error.borrow_mut().get_or_insert(e);
    });
}
pub fn defer(callable: Value, args: Vec<Value>) {
    RT.with(|rt| rt.deferred.borrow_mut().push_back((callable, args)));
}

/// Runs the deferred calls, and those they defer.
pub fn flush() -> Result<()> {
    while let Some((callable, args)) = RT.with(|rt| rt.deferred.borrow_mut().pop_front()) {
        if callable.is_alive() {
            faults::or_call_fault(call_value(&callable, args), |fault| {
                let why = fault.of_callable(&callable);
                report(&format!("Error calling deferred method: {why}."), "");
                Value::Nil
            })?;
        }
        take_error()?;
    }
    take_error()
}
pub fn take_error() -> Result<()> {
    RT.with(|rt| rt.error.borrow_mut().take())
        .map_or(Ok(()), Err)
}

// ---- Classes ----

enum Base {
    Native(Rc<str>),
    Script(Rc<Class>),
}

pub struct Class {
    pub id: u64,
    script: Script,
    node: NodeId,
    base: Base,
    outer: Option<Rc<Class>>,
    constants: RefCell<HashMap<&'static str, Value>>,
    statics: RefCell<HashMap<&'static str, Value>>,
    evaluating: RefCell<Vec<&'static str>>,
}

impl Class {
    pub fn data(&self) -> &'static gdanalyzer::ast::ClassData {
        self.script.tree.class(self.node)
    }

    pub fn tree(&self) -> &'static gdanalyzer::ast::Tree {
        &self.script.tree
    }

    /// The class and the script classes it extends, nearest first.
    pub fn chain(self: &Rc<Self>) -> Vec<Rc<Class>> {
        let mut chain = vec![self.clone()];
        while let Some(Base::Script(base)) = chain.last().map(|c| &c.base) {
            let base = base.clone();
            chain.push(base);
        }
        chain
    }

    /// The classes a bare name is looked up in: the chain, then the classes
    /// around each of its members, the deepest base first.
    pub fn scopes(self: &Rc<Self>) -> Vec<Rc<Class>> {
        fn add(class: &Rc<Class>, found: &mut Vec<Rc<Class>>) {
            if found.iter().any(|c| Rc::ptr_eq(c, class)) {
                return;
            }
            found.push(class.clone());
            if let Base::Script(base) = &class.base {
                add(base, found);
            }
            if let Some(outer) = &class.outer {
                add(outer, found);
            }
        }
        let mut found = vec![];
        add(self, &mut found);
        found
    }

    fn native(self: &Rc<Self>) -> Rc<str> {
        match self.chain().last().map(|c| &c.base) {
            Some(Base::Native(name)) => name.clone(),
            _ => "RefCounted".into(),
        }
    }

    fn find(self: &Rc<Self>, name: &str) -> Option<(Rc<Class>, &'static Member)> {
        self.chain()
            .into_iter()
            .find_map(|c| c.data().get_member(name).map(|m| (c.clone(), m)))
    }

    pub fn own_function(&self, name: &str) -> Option<NodeId> {
        self.data()
            .get_member(name)
            .filter(|m| m.kind == MemberKind::Function)
            .map(|m| m.node)
    }
    pub fn has_function(self: &Rc<Self>, name: &str) -> bool {
        self.find(name)
            .is_some_and(|(_, m)| m.kind == MemberKind::Function)
    }
    pub fn has_signal(self: &Rc<Self>, name: &str) -> bool {
        self.find(name)
            .is_some_and(|(_, m)| m.kind == MemberKind::Signal)
    }
    /// The type of a variable, or nothing when there is none of this name.
    pub fn variable_type(self: &Rc<Self>, name: &str) -> Option<&'static DataType> {
        let (class, m) = self.find(name)?;
        (m.kind == MemberKind::Variable).then(|| &class.script.tree[m.node].datatype)
    }
    /// `Script::get_property_default_value`: what an exported variable has
    /// when nothing sets it. Godot knows none in the classes inside a script.
    pub fn default_value(self: &Rc<Self>, name: &str) -> Result<Option<Value>> {
        let Some((class, m)) = self.find(name) else {
            return Ok(None);
        };
        let node = &class.script.tree[m.node];
        let Kind::Variable {
            a,
            exported: true,
            constant_default,
            ..
        } = &node.kind
        else {
            return Ok(None);
        };
        if self.is_inner() || class.is_inner() {
            return Ok(None);
        }
        let Some(initializer) = a.initializer else {
            return Ok(Some(initial(&node.datatype)));
        };
        let is_constant = constant_default
            .with_context(|| format!("whether the default of {name} is constant is unknown"))?;
        if !is_constant {
            return Ok(Some(Value::Nil));
        }
        let written = class.evaluate(initializer)?;
        let is_packed = super::value::packed_element(typing::builtin(&node.datatype)).0 != T::Nil;
        Ok(Some(match &written {
            // Godot doesn't convert this one.
            Value::Array(_) if is_packed => written,
            _ => {
                let mut frame = class.frame(None);
                let _depth = frame.enter();
                frame.initializer(initializer, &node.datatype)?
            }
        }))
    }
    pub fn arity(self: &Rc<Self>, name: &str) -> i64 {
        self.find(name).map_or(0, |(c, m)| {
            c.script.tree.function(m.node).parameters.len() as i64
        })
    }
    /// The type of this class's instances.
    pub fn instance_type(&self) -> DataType {
        DataType {
            is_meta_type: false,
            is_constant: false,
            ..self.script.tree[self.node].datatype.clone()
        }
    }
    pub fn path(&self) -> &str {
        &self.script.script_path
    }
    /// The path Godot gives the script, which one without a file doesn't have.
    pub fn resource_path(&self) -> &str {
        if self.is_inner() || self.path().starts_with(UNSAVED) {
            ""
        } else {
            self.path()
        }
    }
    pub fn name(&self) -> String {
        self.data()
            .identifier
            .map_or_else(String::new, |i| self.script.tree.name_of(i))
    }
    /// The name `class_name` gives it, if any.
    pub fn global_name(&self) -> Option<String> {
        Some(self.name()).filter(|name| self.outer.is_none() && !name.is_empty())
    }
    pub fn is_inner(&self) -> bool {
        self.outer.is_some()
    }
    /// The function a script can call on the class itself.
    pub fn static_function(self: &Rc<Self>, name: &str) -> Option<(Rc<Class>, NodeId, bool)> {
        let (class, m) = self.find(name)?;
        let is_static = match &class.script.tree[m.node].kind {
            Kind::Function(f) => f.is_static,
            _ => return None,
        };
        Some((class, m.node, is_static))
    }

    fn frame(self: &Rc<Self>, this: Option<Obj>) -> Frame {
        Frame {
            script: self.script,
            class: self.clone(),
            this,
            locals: vec![],
            function: "",
            raw: None,
            returns: None,
            line: self.script.tree[self.node].start_line,
        }
    }

    /// The value of a constant expression.
    pub fn evaluate(self: &Rc<Self>, id: NodeId) -> Result<Value> {
        self.frame(None).eval(id)
    }

    /// The constants of this very class. Godot adds the inner classes last.
    pub fn constant_map(self: &Rc<Self>) -> Result<Value> {
        let dict = Dict::default();
        for inner in [false, true] {
            for m in &self.data().members {
                if (m.kind == MemberKind::Class) == inner
                    && let Some(value) = self.constant(m)?
                {
                    dict.set(Value::Name(m.name.as_str().into()), value)?;
                }
            }
        }
        Ok(Value::Dict(dict.into()))
    }

    /// A constant, enum, enum value or inner class of this very class.
    fn constant(self: &Rc<Self>, member: &'static Member) -> Result<Option<Value>> {
        let name = member.name.as_str();
        if let Some(v) = self.constants.borrow().get(name) {
            return Ok(Some(v.clone()));
        }
        let tree = &self.script.tree;
        let value = match member.kind {
            MemberKind::Constant => {
                let Kind::Constant(a) = &tree[member.node].kind else {
                    bail!("expected a constant")
                };
                ensure!(
                    !self.evaluating.borrow().contains(&name),
                    "constant {name} depends on itself"
                );
                self.evaluating.borrow_mut().push(name);
                let value = self.frame(None).constant(member.node, a);
                self.evaluating.borrow_mut().pop();
                value?
            }
            MemberKind::Enum => {
                let Kind::Enum { values, .. } = &tree[member.node].kind else {
                    bail!("expected an enum")
                };
                let dict = Dict::default();
                for (i, v) in values.iter().enumerate() {
                    let value = self.enum_value(member.node, i)?;
                    dict.set(text(tree.name_of(v.identifier)), Value::Int(value))?;
                }
                dict.readonly.set(true);
                Value::Dict(dict.into())
            }
            MemberKind::EnumValue => {
                let member = member.enum_value.as_ref().context("missing value")?;
                let parent = member.parent_enum.context("missing enum")?;
                ensure!(
                    !self.evaluating.borrow().contains(&name),
                    "enum value {name} depends on itself"
                );
                self.evaluating.borrow_mut().push(name);
                let value = self.enum_value(parent, member.index as usize);
                self.evaluating.borrow_mut().pop();
                Value::Int(value?)
            }
            MemberKind::Class => Value::Class(class_at(self.script, member.node)?),
            _ => return Ok(None),
        };
        self.constants.borrow_mut().insert(name, value.clone());
        Ok(Some(value))
    }

    /// A value of an enum. The analyzer leaves one unresolved when two enums
    /// use values of each other.
    fn enum_value(self: &Rc<Self>, parent: NodeId, index: usize) -> Result<i64> {
        let Kind::Enum { values, .. } = &self.script.tree[parent].kind else {
            bail!("expected an enum")
        };
        let value = &values[index];
        match value.custom_value {
            _ if value.resolved => Ok(value.value),
            Some(custom) => self.frame(None).eval(custom)?.to_int(),
            None if index == 0 => Ok(0),
            None => Ok(self.enum_value(parent, index - 1)?.wrapping_add(1)),
        }
    }

    /// Static variables get their defaults, then their initializers in order.
    fn initialize(self: &Rc<Self>) -> Result<()> {
        let tree = &self.script.tree;
        let mut frame = self.frame(None);
        let variables: Vec<_> = self
            .data()
            .members
            .iter()
            .filter_map(|m| match &tree[m.node].kind {
                Kind::Variable {
                    a, is_static: true, ..
                } => Some((m, a)),
                _ => None,
            })
            .collect();
        for (m, _) in &variables {
            let value = initial(&tree[m.node].datatype);
            self.statics.borrow_mut().insert(&m.name, value);
        }
        frame.function = "@static_initializer";
        let depth = frame.enter();
        let result = variables.iter().try_for_each(|(m, a)| {
            if let Some(init) = a.initializer {
                let value = frame.initializer(init, &tree[m.node].datatype)?;
                self.statics.borrow_mut().insert(&m.name, value);
            }
            Ok(())
        });
        frame.ended(result)?;
        drop(depth);
        if let Some(f) = self.own_function("_static_init") {
            call_function(self, f, None, vec![], &[])?;
        }
        for m in &self.data().members {
            if m.kind == MemberKind::Class {
                class_at(self.script, m.node)?;
            }
        }
        Ok(())
    }
}

fn returns_nothing(ty: &DataType) -> bool {
    ty.is_hard_type() && ty.kind == TypeKind::Builtin && ty.builtin_type == T::Nil
}

/// What a variable holds before it is assigned.
fn initial(ty: &DataType) -> Value {
    if ty.is_meta_type {
        Value::Nil
    } else {
        typing::empty(ty)
    }
}

fn class_at(script: Script, node: NodeId) -> Result<Rc<Class>> {
    let key = (std::ptr::from_ref(script) as usize, node.0);
    if let Some(class) = RT.with(|rt| rt.classes.borrow().get(&key).cloned()) {
        return Ok(class);
    }
    let data = script.tree.class(node);
    let base = match data.base_type.kind {
        TypeKind::Native => Base::Native(data.base_type.native_type.as_str().into()),
        TypeKind::Class | TypeKind::Script => Base::Script(class_of(&data.base_type)?),
        _ => bail!("the base class of {} is unresolved", script.script_path),
    };
    let outer = data.outer.map(|o| class_at(script, o)).transpose()?;
    // Loading the outer class loads its inner classes too.
    if let Some(class) = RT.with(|rt| rt.classes.borrow().get(&key).cloned()) {
        return Ok(class);
    }
    let class = Rc::new(Class {
        id: next_id(),
        script,
        node,
        base,
        outer,
        constants: Default::default(),
        statics: Default::default(),
        evaluating: Default::default(),
    });
    RT.with(|rt| rt.classes.borrow_mut().insert(key, class.clone()));
    class.initialize()?;
    Ok(class)
}

pub fn class_of(ty: &DataType) -> Result<Rc<Class>> {
    let (script, node) = declaration(ty)?;
    class_at(script, node)
}

/// Where the class of this type is declared. This doesn't initialize the class.
pub fn declaration(ty: &DataType) -> Result<(Script, NodeId)> {
    let script = load_script(&ty.script_path)?;
    let same = |id: NodeId| match &script.tree[id].kind {
        Kind::Class(c) => ty.class_fqcn.is_empty() || c.fqcn == ty.class_fqcn,
        _ => false,
    };
    let node = match ty.class_type {
        Some(id) if script.tree.nodes.len() > id.0 as usize && same(id) => id,
        Some(_) => (0..script.tree.nodes.len() as u32)
            .map(NodeId)
            .find(|id| same(*id))
            .with_context(|| format!("unknown class {}", ty.class_fqcn))?,
        None => script.head(),
    };
    Ok((script, node))
}

/// The engine class a script class extends.
pub fn native_of(ty: &DataType) -> Result<Rc<str>> {
    Ok(class_of(ty)?.native())
}

fn project() -> Result<&'static Project> {
    RT.with(|rt| rt.project.get()).context("no project")
}

fn load_script(path: &str) -> Result<Script> {
    if let Some(script) = RT.with(|rt| rt.scripts.borrow().get(path).copied()) {
        return Ok(script);
    }
    let Some(script) = project()?.analyzed_whole(path) else {
        let file = system::remapped(path)?;
        if file.ends_with(".gdc") {
            compiled::source(&system::read_bytes(&file)?).with_context(|| file)?;
        }
        bail!("can't load {path}");
    };
    if let Some(e) = script.errors.first() {
        bail!("{path}:{}: {}", e.start_line, e.message);
    }
    // One per file of the project, kept for the life of the process.
    let script: Script = unsafe { &*Rc::into_raw(script) };
    RT.with(|rt| rt.scripts.borrow_mut().insert(path.into(), script));
    for node in &script.tree.nodes {
        if let Kind::Preload { resolved_path, .. } = &node.kind
            && !resolved_path.is_empty()
            && !resolved_path.ends_with(".gd")
        {
            preload(resolved_path)?;
        }
    }
    Ok(script)
}

/// Compiles the source of a `GDScript.new()`, under a path of its own.
pub fn compile(source: &str) -> Result<Rc<Class>> {
    let path = format!("{UNSAVED}{}.gd", next_id());
    let (script, _) = project()?.analyze_source(source, &path);
    if let Some(e) = script.errors.first() {
        bail!("{path}:{}: {}", e.start_line, e.message);
    }
    let script: Script = Box::leak(Box::new(script));
    RT.with(|rt| rt.scripts.borrow_mut().insert(path, script));
    class_at(script, script.head())
}

/// `Object.set`, which ignores a value of the wrong type.
pub fn try_set_member(obj: &Obj, name: &str, value: Value) -> Result<()> {
    if let Some((class, m)) = obj.class.as_ref().and_then(|c| c.find(name)) {
        return write_variable(&class, m, Some(obj), false, value).map(|_| ());
    }
    obj.set_native_property(name, value).map(|_| ())
}

pub fn load(path: &str) -> Result<Value> {
    load_as(path, Mode::Reuse)
}

fn load_as(path: &str, mode: Mode) -> Result<Value> {
    let located = system::locate(path)?;
    let path = &*located.with_context(|| format!("no file has the UID {path}"))?;
    if path.ends_with(".gd") {
        ensure!(
            mode == Mode::Reuse,
            "loading the script {path} again is unsupported"
        );
        let script = load_script(path)?;
        return Ok(Value::Class(class_at(script, script.head())?));
    }
    if let Some(loaded) = cache::get(path)
        && mode == Mode::Reuse
    {
        return Ok(Value::Object(loaded));
    }
    // A script can preload the scene that uses it, which loads it once more.
    let again = RT.with(|rt| {
        let mut loading = rt.loading.borrow_mut();
        loading.push(path.into());
        loading.iter().filter(|other| *other == path).count() > 2
    });
    let resource = match again {
        true => Err(anyhow::anyhow!("it needs itself")),
        false => resource::load(path, mode),
    };
    RT.with(|rt| rt.loading.borrow_mut().pop());
    let resource = resource.with_context(|| format!("can't load {path}"))?;
    Ok(Value::Object(match cache::get(path) {
        _ if mode == Mode::Ignore => {
            resource.set_path_cache(path);
            resource
        }
        // The one that was there stays.
        Some(known) => {
            if mode == Mode::Replace && !known.is(&resource) {
                saver::copy(&resource, &known)?;
            }
            known
        }
        None => {
            resource.set_path(path, false);
            resource
        }
    }))
}

/// `ResourceLoader.exists`.
pub fn resource_exists(path: &str, hint: &str) -> Result<bool> {
    let Some(path) = local(path)? else {
        return Ok(false);
    };
    if cache::get(&path).is_some() || system::file_exists(&format!("{path}.import"))? {
        return Ok(true);
    }
    let file = system::remapped(&path)?;
    Ok(resource::is_recognized(&file)
        && resource::is_expected(&file, hint)?
        && system::file_exists(&file)?)
}

/// A path as `load` takes it: relative to the project, or a UID.
fn local(path: &str) -> Result<Option<String>> {
    let absolute = path.contains(':') || path.starts_with('/');
    let Some(path) = system::locate(path)? else {
        system::unknown_uid(path);
        return Ok(None);
    };
    Ok(Some(match absolute && !path.starts_with("res://") {
        true => path,
        false => gdanalyzer::project::resolve_path("res://", &path),
    }))
}

/// `ResourceLoader.load`, which says more than `load`.
pub fn load_resource(path: &str, hint: &str, mode: Mode) -> Result<Value> {
    let found = load_expected(path, hint, mode)?;
    if !found.truthy() {
        let why = format!("Error loading resource: '{path}'.");
        report("Condition \"err != OK\" is true. Returning: ret", &why);
    }
    Ok(found)
}
/// `load`, which gives null for a file that isn't there.
pub fn load_or_null(path: &str) -> Result<Value> {
    load_expected(path, "", Mode::Reuse)
}

fn load_expected(path: &str, hint: &str, mode: Mode) -> Result<Value> {
    let Some(path) = &local(path)? else {
        report(
            "Condition \"local_path.is_empty()\" is true. Returning: Ref<ResourceLoader::LoadToken>()",
            "",
        );
        return Ok(Value::Empty(T::Object));
    };
    if mode == Mode::Reuse && cache::get(path).is_some() {
        return load(path);
    }
    let file = system::remapped(path)?;
    let ours = path.starts_with("res://") || path.starts_with("user://");
    let missing = ours && !system::file_exists(&file)?;
    let recognized = resource::is_recognized(&file) || file.ends_with(".wav");
    let recognized = recognized && resource::is_expected(&file, hint)?;
    let expected = if hint.is_empty() { "unknown" } else { hint };
    // Godot only looks in the project for a file without a loader.
    let missing = missing || !recognized && path.starts_with("user://");
    if !missing && !recognized {
        let why = format!("No loader found for resource: {file} (expected type: {expected})");
        report("Method/function failed. Returning: Ref<Resource>()", &why);
        return Ok(Value::Empty(T::Object));
    }
    if file.ends_with(".json") && (missing || super::json::load(&file)?.is_none()) {
        let why = format!("Failed loading resource: {file}.");
        report("Method/function failed. Returning: Ref<Resource>()", &why);
        return Ok(Value::Empty(T::Object));
    }
    if !missing || RT.with(|rt| rt.scripts.borrow().contains_key(path)) {
        return load_as(path, mode);
    }
    let condition = "Condition \"err != OK\" is true. Returning: Ref<Resource>()";
    if recognized && (resource::is_text(&file) || resource::is_binary(&file)) {
        report(condition, &format!("Cannot open file '{file}'."));
    } else if path.ends_with(".gd") {
        let why = "resulted in error 'File not found'.";
        report(condition, &format!("Attempt to open script '{path}' {why}"));
    } else {
        report(
            "Condition \"!file_check\" is true. Returning: Ref<Resource>()",
            &format!("Resource file not found: {file} (expected type: {expected})"),
        );
        return Ok(Value::Empty(T::Object));
    }
    report(
        "Method/function failed. Returning: Ref<Resource>()",
        &format!("Failed loading resource: {file}."),
    );
    Ok(Value::Empty(T::Object))
}

fn preload(path: &str) -> Result<Value> {
    if let Some(known) = RT.with(|rt| rt.preloaded.borrow().get(path).cloned()) {
        return Ok(Value::Object(known));
    }
    let value = load(path)?;
    if let Value::Object(resource) = &value {
        let resource = resource.clone();
        RT.with(|rt| rt.preloaded.borrow_mut().insert(path.into(), resource));
    }
    Ok(value)
}

// ---- Engine classes ----

pub fn native_member<R>(class: &str, mut f: impl FnMut(&NativeClass) -> Option<R>) -> Option<R> {
    let mut name = class;
    while let Some(c) = engine().classes.get(name) {
        if let Some(found) = f(c) {
            return Some(found);
        }
        name = &c.inherits;
    }
    None
}
pub fn inherits(class: &str, base: &str) -> bool {
    class == base || engine().is_parent_class(class, base)
}

// ---- Objects ----

pub fn instantiate(class: &Rc<Class>, args: Vec<Value>) -> Result<Value> {
    instantiate_as(&class.native(), class, args).map(Value::Object)
}

/// An object of an engine class, or of one that an extension registered.
pub fn create(native: &str) -> Result<Obj> {
    match extension::class(native) {
        Some(class) => extension::instantiate(&class),
        None => Ok(Obj::new(native, None)),
    }
}

/// Lets go of what the engine holds, before the extensions stop.
pub fn forget_objects() {
    RT.with(|rt| {
        super::input::forget_objects();
        drop(typing::take_forced());
        drop(rt.tree.take());
        drop(rt.autoloads.take());
        drop(rt.singletons.take());
        drop(rt.registered.take());
        drop(rt.deferred.take());
        drop(rt.preloaded.take());
        let classes: Vec<_> = rt.classes.borrow().values().cloned().collect();
        for class in classes {
            drop(class.statics.take());
            drop(class.constants.take());
        }
    });
}

/// An object of an engine class that has a script made for it or a base of it.
pub fn instantiate_as(native: &str, class: &Rc<Class>, args: Vec<Value>) -> Result<Obj> {
    ensure!(
        inherits(native, &class.native()),
        "Script inherits from native type '{}', so it can't be assigned to an object of type: '{native}'",
        class.native()
    );
    if class.data().is_abstract {
        let why = "Can't instantiate an abstract class.";
        return Err(faults::explained(CallFaultKind::NoMethod, args.len(), why));
    }
    let obj = match extension::class(native) {
        Some(extended) => {
            let obj = extension::instantiate(&extended)?;
            obj.class.attach(class)?;
            obj
        }
        None => Obj::new(native, Some(class.clone())),
    };
    begin(class, &obj, args)?;
    Ok(obj)
}

/// `Object::set_script`, of an object that has none.
pub fn give_script(obj: &Obj, class: &Rc<Class>) -> Result<()> {
    ensure!(
        inherits(&obj.native, &class.native()) && !class.data().is_abstract,
        "giving {} to an object of type {} is unsupported",
        class.file(),
        obj.native
    );
    obj.class.attach(class)?;
    begin(class, obj, vec![])
}

/// Gives an object the variables of its script, and runs `_init`.
fn begin(class: &Rc<Class>, obj: &Obj, args: Vec<Value>) -> Result<()> {
    let mut chain = class.chain();
    chain.reverse();
    for class in &chain {
        for (m, _) in class.fields() {
            let value = initial(&class.script.tree[m.node].datatype);
            obj.fields.borrow_mut().insert(&m.name, value);
        }
    }
    for class in &chain {
        class.initialize_fields(obj, false)?;
    }
    construct(class, obj, args)
}

/// Runs `_init`, after that of the base unless it calls it itself.
fn construct(class: &Rc<Class>, obj: &Obj, args: Vec<Value>) -> Result<()> {
    let base = match &class.base {
        Base::Script(base) => Some(base),
        Base::Native(_) => None,
    };
    let Some(f) = class.own_function("_init") else {
        return match base {
            Some(base) => construct(base, obj, args),
            // Godot doesn't look at the arguments then.
            None => Ok(()),
        };
    };
    if let Some(base) = base
        && !class.calls_super(f)
    {
        construct(base, obj, vec![])?;
    }
    call_function(class, f, Some(obj.clone()), args, &[])?;
    Ok(())
}

impl Class {
    fn fields(&self) -> impl Iterator<Item = (&'static Member, &'static Assignable)> {
        let tree = &self.script.tree;
        self.data()
            .members
            .iter()
            .filter_map(|m| match &tree[m.node].kind {
                Kind::Variable {
                    a,
                    is_static: false,
                    ..
                } => Some((m, a)),
                _ => None,
            })
    }

    fn initialize_fields(self: &Rc<Self>, obj: &Obj, on_ready: bool) -> Result<()> {
        let tree = &self.script.tree;
        let mut frame = self.frame(Some(obj.clone()));
        frame.function = if on_ready {
            "@implicit_ready"
        } else {
            "@implicit_new"
        };
        let _depth = frame.enter();
        let result = self.fields().try_for_each(|(m, a)| {
            let late = matches!(tree[m.node].kind, Kind::Variable { onready: true, .. });
            if let Some(init) = a.initializer
                && late == on_ready
            {
                let value = frame.initializer(init, &tree[m.node].datatype)?;
                obj.fields.borrow_mut().insert(&m.name, value);
            }
            Ok(())
        });
        // The variables after one that failed keep their defaults.
        frame.ended(result)
    }

    fn calls_super(&self, f: NodeId) -> bool {
        let tree = &self.script.tree;
        let span = tree[f].span;
        tree.nodes.iter().any(|n| {
            span.contains_range(n.span)
                && matches!(&n.kind, Kind::Call { is_super: true, function_name, .. }
                    if function_name == "_init")
        })
    }
}

/// `@onready` variables are set by the first call to `_ready`.
pub fn make_ready(obj: &Obj) -> Result<()> {
    if let Some(class) = obj.class.as_ref()
        && !obj.ready.replace(true)
    {
        for class in class.chain().iter().rev() {
            class.initialize_fields(obj, true)?;
        }
    }
    Ok(())
}

// ---- Calls ----

pub struct Lambda {
    class: Rc<Class>,
    this: Option<Obj>,
    function: NodeId,
    captures: Vec<(&'static str, Value)>,
}

impl Lambda {
    pub fn is_alive(&self) -> bool {
        self.this.as_ref().is_none_or(|this| !this.freed.get())
    }
    /// What errors say the lambda is called on.
    pub fn owner(&self) -> Value {
        match &self.this {
            Some(this) => Value::Object(this.clone()),
            None => Value::Class(self.class.clone()),
        }
    }
    /// Its text.
    pub fn show(&self) -> String {
        let of_self = if self.this.is_some() { "self " } else { "" };
        format!("{}({of_self}lambda)", self.method())
    }
    pub fn method(&self) -> String {
        let tree = &self.class.script.tree;
        match tree.function(self.function).identifier {
            Some(id) => tree.name_of(id),
            None => "<anonymous lambda>".into(),
        }
    }
    pub fn arity(&self) -> usize {
        self.class
            .script
            .tree
            .function(self.function)
            .parameters
            .len()
    }
}

/// A suspended call, and the object scripts await it through.
pub struct Task {
    routine: RefCell<Option<Routine>>,
    state: Obj,
    /// The stack limit of the code that runs in the routine.
    limit: usize,
    /// The object whose function this is.
    this: Option<WeakObj>,
    path: &'static str,
    function: &'static str,
}

impl Task {
    pub fn state(&self) -> &Obj {
        &self.state
    }
    pub fn is_waiting(&self) -> bool {
        self.routine.borrow().is_some()
    }
    /// Frees the suspended call: it will never go on.
    pub fn cancel(&self) {
        // Freeing a suspended call frees its locals on its own stack, and
        // that can run scripts.
        if let Some(routine) = self.routine.take() {
            with_stack_limit(self.limit, || drop(routine));
        }
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Runs code that switches to a stack with another limit.
fn with_stack_limit<R>(limit: usize, run: impl FnOnce() -> R) -> R {
    let outer = RT.with(|rt| rt.stack_limit.replace(limit));
    let result = run();
    RT.with(|rt| rt.stack_limit.set(outer));
    result
}
type Routine = Coroutine<Value, Value, Result<Value>, DefaultStack>;

fn stack_position() -> usize {
    let here = 0u8;
    std::ptr::from_ref(std::hint::black_box(&here)) as usize
}

fn enter_stack(size: usize) {
    RT.with(|rt| {
        rt.stack_limit
            .set(stack_position().saturating_sub(size - STACK_RESERVE));
    });
}

#[derive(Clone, Copy)]
struct Level {
    path: &'static str,
    function: &'static str,
    /// The line of the function that called it.
    caller: i32,
}

/// A function of a script that runs, until this is dropped.
struct Depth;
impl Depth {
    fn enter(path: &'static str, function: &'static str, line: i32) -> Self {
        RT.with(|rt| {
            let caller = rt.line.replace(line);
            rt.levels.borrow_mut().push(Level {
                path,
                function,
                caller,
            });
        });
        Self
    }
}
impl Drop for Depth {
    fn drop(&mut self) {
        RT.with(|rt| {
            if let Some(level) = rt.levels.borrow_mut().pop() {
                rt.line.set(level.caller);
            }
        });
    }
}

/// The path, the name and the line of each function that runs, the last one first.
pub fn stack() -> Vec<(&'static str, &'static str, i32)> {
    RT.with(|rt| {
        let mut line = rt.line.get();
        let levels = rt.levels.borrow();
        let told = levels.iter().rev().map(|level| {
            let at = std::mem::replace(&mut line, level.caller);
            (level.path, level.function, at)
        });
        told.collect()
    })
}

pub fn call_function(
    class: &Rc<Class>,
    function: NodeId,
    this: Option<Obj>,
    mut args: Vec<Value>,
    captures: &[(&'static str, Value)],
) -> Result<Value> {
    let tree = &class.script.tree;
    let f = tree.function(function);
    let most = f.parameters.len();
    if args.len() > most && f.rest_parameter.is_none() {
        return Err(faults::call(CallFaultKind::TooMany(most), args.len()));
    }
    let least = f
        .parameters
        .iter()
        .filter(|p| !matches!(&tree[**p].kind, Kind::Parameter(a) if a.initializer.is_some()))
        .count();
    if args.len() < least {
        return Err(faults::call(CallFaultKind::TooFew(least), args.len()));
    }
    let types = f.parameters.iter().map(|p| &tree[*p].datatype);
    typing::parameters(types, &mut args)?;
    let mut frame = class.frame(this);
    frame.locals = captures.to_vec();
    frame.line = tree[function].start_line;
    frame.function = f.identifier.map_or("<anonymous lambda>", |id| {
        tree[id].identifier_name().unwrap_or_default()
    });
    if RT.with(|rt| rt.levels.borrow().len()) >= MAX_DEPTH {
        frame.tell("Stack overflow. Check for infinite recursion in your script.");
        return Ok(typing::empty(&tree[function].datatype));
    }
    // A coroutine has less room than the calls Godot allows.
    ensure!(
        stack_position() > RT.with(|rt| rt.stack_limit.get()),
        "{} calls too many functions: the stack of a coroutine is full",
        frame.function
    );
    let _depth = frame.enter();
    if !f.is_coroutine {
        return frame.run(function, args);
    }
    let name = frame.function;
    let this = frame.this.as_ref().map(Obj::downgrade);
    let stack = DefaultStack::new(TASK_STACK).context("no memory for a coroutine")?;
    let limit = stack.limit().get() + STACK_RESERVE;
    let routine = Coroutine::with_stack(stack, move |yielder: &Yielder<Value, Value>, _: Value| {
        RT.with(|rt| rt.yielders.borrow_mut().push(yielder));
        let result = frame.run(function, args);
        RT.with(|rt| rt.yielders.borrow_mut().pop());
        result
    });
    let task = Rc::new(Task {
        routine: RefCell::new(None),
        state: Obj::new("GDScriptFunctionState", None),
        limit,
        this,
        path: &class.script.script_path,
        function: name,
    });
    match resume(&task, routine, Value::Nil)? {
        Some(value) => Ok(value),
        None => {
            *task.state.task.borrow_mut() = Rc::downgrade(&task);
            Ok(Value::Object(task.state.clone()))
        }
    }
}

/// Runs a coroutine until it returns (`Some`) or awaits again.
fn resume(task: &Rc<Task>, mut routine: Routine, input: Value) -> Result<Option<Value>> {
    let _depth = Depth::enter(task.path, task.function, 0);
    let result = with_stack_limit(task.limit, || routine.resume(input));
    match result {
        CoroutineResult::Return(value) => value.map(Some),
        CoroutineResult::Yield(awaited) => {
            let Value::Signal(obj, signal) = awaited else {
                bail!("expected a signal")
            };
            *task.routine.borrow_mut() = Some(routine);
            if let Some(this) = &task.this {
                match this.upgrade().filter(|this| !this.freed.get()) {
                    Some(this) => this.wait(task),
                    None => {
                        task.cancel();
                        return Ok(None);
                    }
                }
            }
            let wake = Value::Callable(Callable::Resume(task.clone()).into());
            obj.connect(&signal, wake, 4)?;
            Ok(None)
        }
    }
}

fn wait(signal: Value) -> Result<Value> {
    let yielder = RT
        .with(|rt| rt.yielders.borrow_mut().pop())
        .context("await outside of a coroutine")?;
    // The yielder lives on the stack of the coroutine running this code.
    let input = unsafe { &*yielder }.suspend(signal);
    RT.with(|rt| rt.yielders.borrow_mut().push(yielder));
    Ok(input)
}

pub fn call_value(callable: &Value, mut args: Vec<Value>) -> Result<Value> {
    let Value::Callable(c) = callable else {
        return Err(faults::call(CallFaultKind::NoInstance, args.len()));
    };
    match &**c {
        Callable::Method(Value::Nil, _) => Err(faults::call(CallFaultKind::NoInstance, args.len())),
        Callable::Method(receiver, name) => call_locked(receiver, name, args),
        Callable::Lambda(l) => {
            if !l.is_alive() {
                return Err(faults::call(CallFaultKind::NoInstance, args.len()));
            }
            let mut captures = l.captures.clone();
            for (i, (_, value)) in captures.iter_mut().enumerate() {
                if matches!(value, Value::Object(o) if o.freed.get()) {
                    faults::report(
                        &format!("Lambda capture at index {i} was freed. Passed \"null\" instead."),
                        "",
                    );
                    *value = Value::Nil;
                }
            }
            call_function(&l.class, l.function, l.this.clone(), args, &captures)
        }
        Callable::Utility(name) => builtins::utility(name, args),
        Callable::Bind(inner, bound) => {
            args.extend(bound.iter().cloned());
            call_value(inner, args)
        }
        Callable::Unbind(inner, n) => {
            if args.len() < *n {
                return Err(faults::call(CallFaultKind::Unbound(*n), args.len()));
            }
            args.truncate(args.len() - n);
            call_value(inner, args)
        }
        Callable::Custom(custom) => custom.call(&args),
        Callable::Redraw(item) => item.redraw().map(|()| Value::Nil),
        Callable::SettingsChanged => super::settings::emit_changed().map(|()| Value::Nil),
        Callable::Resume(task) => {
            let input = match args.len() {
                0 => Value::Nil,
                1 => args.remove(0),
                _ => array(args),
            };
            let Some(routine) = task.routine.borrow_mut().take() else {
                return Ok(Value::Nil);
            };
            if let Some(value) = resume(task, routine, input)? {
                *task.state.task.borrow_mut() = Default::default();
                task.state.emit("completed", vec![value])?;
            }
            Ok(Value::Nil)
        }
    }
}

/// What a call that could not start gives: the function of a script still
/// returns the default value of its type.
pub fn fallback(callable: &Value) -> Value {
    let Value::Callable(c) = callable else {
        return Value::Nil;
    };
    let (class, function) = match &**c {
        Callable::Method(Value::Object(o), name) => {
            let class = o.class.as_ref().filter(|_| !o.freed.get());
            match class.and_then(|c| c.find(name)) {
                Some((class, m)) if m.kind == MemberKind::Function => (class, m.node),
                _ => return Value::Nil,
            }
        }
        Callable::Lambda(l) => (l.class.clone(), l.function),
        Callable::Bind(inner, _) | Callable::Unbind(inner, _) => return fallback(inner),
        _ => return Value::Nil,
    };
    typing::empty(&class.script.tree[function].datatype)
}

/// A call from a script, during which the object can't be freed.
pub fn call_locked(receiver: &Value, name: &str, args: Vec<Value>) -> Result<Value> {
    let _lock = match receiver {
        Value::Object(obj) => Some(obj.lock()),
        _ => None,
    };
    call_method(receiver, name, args)
}

/// A call from the engine. One that can't start is a `Fault::Call`.
pub fn call_method(receiver: &Value, name: &str, args: Vec<Value>) -> Result<Value> {
    let missing = || faults::call(CallFaultKind::NoMethod, args.len());
    match receiver {
        Value::Object(obj) => {
            if obj.freed.get() {
                return Err(faults::call(CallFaultKind::NoInstance, args.len()));
            }
            if let Some((class, m)) = obj.class.as_ref().and_then(|c| c.find(name))
                && m.kind == MemberKind::Function
            {
                if name == "_ready" {
                    make_ready(obj)?;
                }
                return call_function(&class, m.node, Some(obj.clone()), args, &[]);
            }
            obj.call_native(name, &args)?.ok_or_else(missing)
        }
        Value::Class(class) => match (name, args.as_slice()) {
            ("new", _) => instantiate(class, args),
            _ if let Some((class, f, is_static)) = class.static_function(name) => {
                if !is_static {
                    let why = format!("Can't call non-static function '{name}' in script.");
                    return Err(faults::explained(CallFaultKind::NoMethod, args.len(), &why));
                }
                call_function(&class, f, None, args, &[])
            }
            ("get_class", []) => Ok(text("GDScript")),
            ("get_path", []) => Ok(text(class.path())),
            ("get_global_name", []) => Ok(Value::Name(class.name().into())),
            ("get_base_script", []) => Ok(match &class.base {
                Base::Script(base) => Value::Class(base.clone()),
                Base::Native(_) => Value::Nil,
            }),
            ("can_instantiate", []) => Ok(Value::Bool(!class.data().is_abstract)),
            ("get_instance_base_type", []) => Ok(Value::Name(class.native())),
            ("call", [name, rest @ ..]) => call_method(receiver, &name.to_text()?, rest.to_vec()),
            ("is_class", [name]) => Ok(Value::Bool(inherits("GDScript", &name.to_text()?))),
            _ if let Some(method) = native_method("GDScript", name) => {
                typing::check_arguments(method, &args)?;
                if let Some(listed) = class.listed(name)? {
                    return Ok(listed);
                }
                bail!("GDScript.{name}() is unsupported")
            }
            _ => match native_method(&class.native(), name) {
                Some(method) if method.is_static => {
                    static_call(&class.native(), method, name, args)
                }
                _ => Err(missing()),
            },
        },
        Value::Native(class) => {
            if name == "new" {
                let native = engine()
                    .classes
                    .get(&**class)
                    .with_context(|| format!("unknown class {class}"))?;
                ensure!(native.instantiable, "can't create a {class}");
                if !args.is_empty() {
                    return Err(faults::call(CallFaultKind::TooMany(0), args.len()));
                }
                return create(class).map(Value::Object);
            }
            let builtin = engine().builtins.get(&**class);
            let method = match builtin {
                Some(builtin) => builtin.methods.get(name),
                None => native_method(class, name),
            };
            match method {
                Some(method) if method.is_static => static_call(class, method, name, args),
                _ => Err(missing()),
            }
        }
        _ => builtins::method(receiver, name, args),
    }
}

pub fn native_method(class: &str, name: &str) -> Option<&'static Method> {
    let mut found = class;
    while let Some(c) = engine().classes.get(found) {
        if c.has_method(name) {
            return c.method_info(name);
        }
        found = &c.inherits;
    }
    None
}
pub fn static_call(class: &str, method: &Method, name: &str, args: Vec<Value>) -> Result<Value> {
    if let Some((_, bound)) = extension::method(class, name) {
        return extension::call(&bound, std::ptr::null_mut(), &args);
    }
    typing::check_arguments(method, &args)?;
    let result = builtins::static_method(class, name, args)?;
    typing::engine_result(method, result)
}

/// Gives a call that can't start the words of a script's error.
fn sited<V>(result: Result<V>, place: impl FnOnce() -> String) -> Result<V> {
    result.map_err(|e| match e.downcast_ref::<Fault>() {
        Some(Fault::Call(fault)) => faults::script(fault.in_script(&place())),
        _ => e,
    })
}
fn on(base: &Value, name: &str) -> String {
    format!("function '{name}' in base '{}'", base.described())
}

// ---- Members ----

/// A variable of a script, through its getter unless `raw`.
fn read_variable(
    class: &Rc<Class>,
    m: &'static Member,
    this: Option<&Obj>,
    raw: bool,
) -> Result<Value> {
    let Kind::Variable {
        property,
        getter,
        is_static,
        ..
    } = &class.script.tree[m.node].kind
    else {
        bail!("expected a variable")
    };
    if !raw && let Some(getter) = getter {
        return accessor(class, *property, *getter, this, vec![]);
    }
    if *is_static {
        return class
            .statics
            .borrow()
            .get(m.name.as_str())
            .cloned()
            .context("static variable used before the class is loaded");
    }
    let obj = this.with_context(|| format!("no instance for variable {}", m.name))?;
    let value = obj.fields.borrow().get(m.name.as_str()).cloned();
    value.with_context(|| format!("freed variable {}", m.name))
}

/// Writes a variable from outside, or tells it doesn't take the value.
fn write_variable(
    class: &Rc<Class>,
    m: &'static Member,
    this: Option<&Obj>,
    raw: bool,
    value: Value,
) -> Result<bool> {
    let node = &class.script.tree[m.node];
    let Kind::Variable {
        property,
        setter,
        is_static,
        ..
    } = &node.kind
    else {
        return Ok(false);
    };
    let Some(value) = value.member(&node.datatype)? else {
        return Ok(false);
    };
    if !raw && let Some(setter) = setter {
        let set = accessor(class, *property, *setter, this, vec![value]).map(|_| true);
        return faults::or_call_fault(set, |_| false);
    }
    // The old value may run a script when it goes: release the field first.
    let old = if *is_static {
        class.statics.borrow_mut().insert(&m.name, value)
    } else {
        let obj = this.with_context(|| format!("no instance for variable {}", m.name))?;
        obj.fields.borrow_mut().insert(&m.name, value)
    };
    drop(old);
    Ok(true)
}

fn accessor(
    class: &Rc<Class>,
    style: PropertyStyle,
    node: NodeId,
    this: Option<&Obj>,
    args: Vec<Value>,
) -> Result<Value> {
    if style == PropertyStyle::Inline {
        return call_function(class, node, this.cloned(), args, &[]);
    }
    let name = class.script.tree.name_of(node);
    match this {
        Some(obj) => call_method(&Value::Object(obj.clone()), &name, args),
        None => call_method(&Value::Class(class.clone()), &name, args),
    }
}

fn read_member(
    class: &Rc<Class>,
    m: &'static Member,
    this: Option<&Obj>,
    raw: bool,
) -> Result<Value> {
    Ok(match m.kind {
        MemberKind::Variable => read_variable(class, m, this, raw)?,
        MemberKind::Function => {
            let receiver = match this {
                Some(obj) => Value::Object(obj.clone()),
                None => Value::Class(class.clone()),
            };
            Value::Callable(Callable::Method(receiver, m.name.as_str().into()).into())
        }
        MemberKind::Signal => Value::Signal(
            this.context("no instance for a signal")?.clone(),
            m.name.as_str().into(),
        ),
        _ => class
            .constant(m)?
            .with_context(|| format!("unsupported member {}", m.name))?,
    })
}

pub fn get_member(base: &Value, name: &str) -> Result<Value> {
    let missing = || {
        faults::script(format!(
            "Invalid access to property or key '{name}' on a base object of type '{}'.",
            base.described()
        ))
    };
    match base {
        Value::Math(t, c) if let Some(v) = ops::get_part(*t, c, name) => return Ok(v),
        Value::Dict(d) => {
            if let Some(v) = d.get(&text(name)) {
                return Ok(v);
            }
        }
        Value::Object(obj) => {
            if obj.freed.get() {
                return Err(missing());
            }
            if let Some((class, m)) = obj.class.as_ref().and_then(|c| c.find(name)) {
                return read_member(&class, m, Some(obj), false);
            }
            if let Some(v) = obj.native_property(name)? {
                return Ok(v);
            }
            if obj.has_signal(name) {
                return Ok(Value::Signal(obj.clone(), name.into()));
            }
            if let Some(v) = native_constant(&obj.native, name) {
                return Ok(v);
            }
            if name != "free"
                && native_member(&obj.native, |c| c.has_method(name).then_some(())).is_none()
            {
                return Err(missing());
            }
            return Ok(Value::Callable(
                Callable::Method(base.clone(), name.into()).into(),
            ));
        }
        Value::Class(class) => {
            if let Some((class, m)) = class.find(name) {
                return read_member(&class, m, None, false);
            }
            if let Some(v) = native_constant(&class.native(), name) {
                return Ok(v);
            }
            if name == "resource_path" {
                return Ok(text(class.resource_path()));
            }
            if name != "new" && native_method("GDScript", name).is_none() {
                return Err(missing());
            }
            return Ok(Value::Callable(
                Callable::Method(base.clone(), name.into()).into(),
            ));
        }
        Value::Native(class) => {
            if let Some(v) = T::from_name(class).and_then(|t| ops::constant(t, name)) {
                return Ok(v);
            }
            if let Some(v) = native_constant(class, name) {
                return Ok(v);
            }
            if let Some(values) = engine().global_enum_members.get(&format!("{class}.{name}")) {
                return Ok(enumeration(values));
            }
            let is_method = engine()
                .builtins
                .get(&**class)
                .is_some_and(|b| b.methods.contains_key(name))
                || native_member(class, |c| c.has_method(name).then_some(())).is_some();
            if name != "new" && !is_method {
                return Err(missing());
            }
            return Ok(Value::Callable(
                Callable::Method(base.clone(), name.into()).into(),
            ));
        }
        _ => {}
    }
    let builtin = engine().builtins.get(base.kind().name());
    ensure!(
        builtin.is_none_or(|b| !b.members.contains_key(name)),
        "reading {}.{name} is unsupported",
        base.kind().name()
    );
    if builtin.is_none_or(|b| !b.methods.contains_key(name)) {
        return Err(missing());
    }
    Ok(Value::Callable(
        Callable::Method(base.clone(), name.into()).into(),
    ))
}

fn native_constant(class: &str, name: &str) -> Option<Value> {
    let find = |members: &HashMap<String, Vec<(String, i64)>>| {
        if let Some(values) = members.get(name) {
            return Some(enumeration(values));
        }
        members
            .values()
            .flatten()
            .find(|(n, _)| n == name)
            .map(|(_, v)| Value::Int(*v))
    };
    native_member(class, |c| {
        c.constants
            .get(name)
            .map(|v| Value::Int(*v))
            .or_else(|| find(&c.enum_members))
    })
    .or_else(|| find(&engine().builtins.get(class)?.enum_members))
}

fn enumeration(values: &[(String, i64)]) -> Value {
    let dict = Dict::default();
    for (name, value) in values {
        // A new dictionary accepts writes.
        let _ = dict.set(text(name), Value::Int(*value));
    }
    dict.readonly.set(true);
    Value::Dict(dict.into())
}

/// Writes a member. Gives back the new base when it is not shared.
pub fn set_member(base: &Value, name: &str, value: Value) -> Result<Option<Value>> {
    let given = value.described();
    let written = match base {
        Value::Math(t, c) => match ops::set_part(*t, c, name, value)? {
            Some(new) => return Ok(Some(new)),
            None => false,
        },
        Value::Dict(d) => d.put_from_script(Value::Name(name.into()), value)?,
        Value::Object(obj) if !obj.freed.get() => {
            match obj.class.as_ref().and_then(|c| c.find(name)) {
                Some((class, m)) => write_variable(&class, m, Some(obj), false, value)?,
                None => {
                    demand!(
                        !obj.is_readonly(name),
                        "Cannot set value into property \"{name}\" (on base \"{}\") because it is \
                         read-only.",
                        base.described()
                    );
                    obj.set_native_property(name, value)?
                }
            }
        }
        Value::Class(class) => match class.find(name) {
            Some((class, m))
                if matches!(
                    class.script.tree[m.node].kind,
                    Kind::Variable {
                        is_static: true,
                        ..
                    }
                ) =>
            {
                write_variable(&class, m, None, false, value)?
            }
            _ => false,
        },
        _ => false,
    };
    demand!(
        written,
        "Invalid assignment of property or key '{name}' with value of type '{given}' on a base \
         object of type '{}'.",
        base.described()
    );
    Ok(None)
}

// ---- Execution ----

enum Flow {
    Next,
    Break,
    Continue,
    Return(Value),
}

struct Frame {
    script: Script,
    class: Rc<Class>,
    this: Option<Obj>,
    locals: Vec<(&'static str, Value)>,
    /// The running function's name, for `super()`.
    function: &'static str,
    /// The variable whose accessor is running: it reads and writes it directly.
    raw: Option<&'static str>,
    /// What the running function returns.
    returns: Option<&'static DataType>,
    /// The line errors name.
    line: i32,
}

/// What becomes of the result of a call.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Value,
    Nothing,
    Await,
}

/// Where an assignment writes.
enum Place {
    Local(usize),
    Variable(Rc<Class>, &'static Member),
    Native(&'static str),
    Member(Value, String, Option<Box<Place>>),
    /// Whether reading and writing it know that the base has indexes.
    Index(Value, Value, [bool; 2], Option<Box<Place>>),
}

impl Frame {
    fn kind(&self, id: NodeId) -> &'static Kind {
        &self.script.tree[id].kind
    }
    fn datatype(&self, id: NodeId) -> &'static DataType {
        &self.script.tree[id].datatype
    }
    fn name(&self, id: NodeId) -> Result<&'static str> {
        self.script.tree[id]
            .identifier_name()
            .context("expected a name")
    }

    fn enter(&self) -> Depth {
        Depth::enter(&self.script.script_path, self.function, self.line)
    }
    fn at(&mut self, line: i32) {
        self.line = line;
        RT.with(|rt| rt.line.set(line));
    }

    /// Reports an error at the line that runs.
    fn tell(&self, text: &str) {
        let (class, path) = (self.class.name(), &self.script.script_path);
        let dot = if class.is_empty() { "" } else { "." };
        let function = format!("{class}{dot}{}", self.function);
        faults::report_script(text, path, self.line, &function);
    }
    /// The end of a function: an error of the script is told, and no more.
    fn ended<V: Default>(&self, result: Result<V>) -> Result<V> {
        match result {
            Err(e) => match e.downcast_ref::<Fault>() {
                Some(Fault::Script(text)) => {
                    self.tell(text);
                    Ok(V::default())
                }
                _ => Err(self.located(e, self.line)),
            },
            ok => ok,
        }
    }
    /// Says where the engine stopped.
    fn located(&self, e: anyhow::Error, line: i32) -> anyhow::Error {
        if e.is::<Located>() || matches!(e.downcast_ref(), Some(Fault::Script(_))) {
            return e;
        }
        let message = format!("{}:{line}: {e:#}", self.script.script_path);
        // Without its cause, which a caller could take for its own.
        Located(message).into()
    }
    /// The value a variable of a class starts with.
    fn initializer(&mut self, init: NodeId, ty: &DataType) -> Result<Value> {
        self.at(self.script.tree[init].start_line);
        let checked = !self.proven(init);
        self.eval(init)?.assigned(ty, checked)
    }
    /// Whether the analyzer knows the type of an expression.
    fn proven(&self, id: NodeId) -> bool {
        let ty = self.datatype(id);
        ty.is_hard_type() && !ty.is_variant()
    }

    /// Whether the static type of an expression is a list.
    fn has_indexes(&self, id: NodeId) -> bool {
        let ty = self.datatype(id);
        self.proven(id)
            && ty.kind == TypeKind::Builtin
            && !matches!(ty.builtin_type, T::Dictionary | T::Nil)
    }
    fn is_int(&self, id: NodeId) -> bool {
        let ty = self.datatype(id);
        self.proven(id) && ty.kind == TypeKind::Builtin && ty.builtin_type == T::Int
    }

    fn run(mut self, function: NodeId, args: Vec<Value>) -> Result<Value> {
        let result = self.body(function, args).map(Some);
        Ok(match self.ended(result)? {
            Some(value) => value,
            None => typing::empty(self.datatype(function)),
        })
    }

    fn body(&mut self, function: NodeId, args: Vec<Value>) -> Result<Value> {
        let f = self.script.tree.function(function);
        self.returns = Some(self.datatype(function));
        if self.function.starts_with('@') {
            self.raw = self
                .function
                .strip_prefix('@')
                .and_then(|n| n.rsplit_once('_'))
                .map(|(variable, _)| variable);
        } else {
            self.raw = self.class.accessed_by(self.function);
        }
        let mut args = args.into_iter();
        for p in &f.parameters {
            let Kind::Parameter(a) = self.kind(*p) else {
                // The parameter of an inline setter is a bare name.
                let value = args.next().context("missing setter value")?;
                self.locals.push((self.name(*p)?, value));
                continue;
            };
            let value = match (args.next(), a.initializer) {
                (Some(v), _) => v,
                (None, Some(default)) => {
                    let checked = !self.proven(default);
                    self.eval(default)?.assigned(self.datatype(*p), checked)?
                }
                (None, None) => bail!("missing argument"),
            };
            self.locals.push((self.name(a.identifier)?, value));
        }
        if let Some(p) = f.rest_parameter {
            let Kind::Parameter(a) = self.kind(p) else {
                bail!("expected a rest parameter")
            };
            let rest = array(args.collect());
            self.locals.push((self.name(a.identifier)?, rest));
        }
        let body = f
            .body
            .with_context(|| format!("abstract function {}", self.function))?;
        Ok(match self.suite(body)? {
            Flow::Return(value) => value,
            // Every path of a function with a type returns.
            _ => Value::Nil,
        })
    }

    fn suite(&mut self, id: NodeId) -> Result<Flow> {
        let Kind::Suite(suite) = self.kind(id) else {
            bail!("expected a block")
        };
        let scope = self.locals.len();
        let mut flow = Flow::Next;
        for stmt in &suite.statements {
            let line = self.script.tree[*stmt].start_line;
            self.at(line);
            flow = self.statement(*stmt).map_err(|e| self.located(e, line))?;
            if let Some(e) = RT.with(|rt| rt.error.borrow_mut().take()) {
                return Err(e);
            }
            if !matches!(flow, Flow::Next) {
                break;
            }
        }
        // Names leave their scope in the order Godot clears them.
        let gone = self.locals.split_off(scope);
        drop(gone);
        Ok(flow)
    }

    fn constant(&mut self, node: NodeId, a: &Assignable) -> Result<Value> {
        let value = self
            .eval(a.initializer.context("constant without a value")?)?
            .convert(self.datatype(node))?;
        freeze(&value);
        Ok(value)
    }

    fn statement(&mut self, id: NodeId) -> Result<Flow> {
        match self.kind(id) {
            Kind::Variable { a, .. } => {
                let ty = self.datatype(id);
                let value = match a.initializer {
                    Some(init) => {
                        let checked = !self.proven(init);
                        self.eval(init)?.assigned(ty, checked)?
                    }
                    None => initial(ty),
                };
                self.locals.push((self.name(a.identifier)?, value));
            }
            Kind::Constant(a) => {
                let value = self.constant(id, a)?;
                self.locals.push((self.name(a.identifier)?, value));
            }
            Kind::Suite(_) => return self.suite(id),
            Kind::If {
                condition,
                true_block,
                false_block,
            } => {
                let block = if self.eval(condition.context("missing condition")?)?.truthy() {
                    true_block
                } else {
                    false_block
                };
                if let Some(block) = block {
                    return self.suite(*block);
                }
            }
            Kind::While {
                condition,
                loop_body,
            } => {
                let condition = condition.context("missing condition")?;
                let body = loop_body.context("missing loop body")?;
                while self.eval(condition)?.truthy() {
                    match self.suite(body)? {
                        Flow::Break => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                        _ => {}
                    }
                }
            }
            Kind::For {
                variable,
                datatype_specifier,
                list,
                loop_body,
            } => {
                let variable = variable.context("missing loop variable")?;
                let name = self.name(variable)?;
                let ty = datatype_specifier.map(|_| self.datatype(variable));
                let list = list.context("missing list")?;
                let proven = self.proven(list);
                let list = self.eval(list)?;
                let body = loop_body.context("missing loop body")?;
                return self.iterate(name, ty, (&list, proven), body);
            }
            Kind::Match { test, branches } => {
                let value = self.eval(test.context("missing value")?)?;
                let scope = self.locals.len();
                for branch in branches {
                    let Kind::MatchBranch {
                        patterns,
                        block,
                        guard_body,
                        ..
                    } = self.kind(*branch)
                    else {
                        bail!("expected a match branch")
                    };
                    self.at(self.script.tree[*branch].start_line);
                    let mut matched = false;
                    for pattern in patterns {
                        self.locals.truncate(scope);
                        if self.matches(*pattern, &value)? {
                            matched = true;
                            break;
                        }
                    }
                    if matched && let Some(guard) = guard_body {
                        let Kind::Suite(suite) = self.kind(*guard) else {
                            bail!("expected a guard")
                        };
                        let [condition] = suite.statements.as_slice() else {
                            bail!("expected one condition")
                        };
                        matched = self.eval(*condition)?.truthy();
                    }
                    if matched {
                        let flow = self.suite(block.context("missing match block")?)?;
                        self.locals.truncate(scope);
                        return Ok(flow);
                    }
                    self.locals.truncate(scope);
                }
            }
            Kind::Return { value, void_return } => {
                let value = match value {
                    Some(v) if *void_return || self.returns.is_some_and(returns_nothing) => {
                        // `return f()` in a void function only calls it.
                        self.discard(*v)?;
                        Value::Nil
                    }
                    Some(v) => {
                        let value = self.eval(*v)?;
                        match self.returns {
                            Some(ty) => value.returned(ty, !self.proven(*v))?,
                            None => value,
                        }
                    }
                    None => Value::Nil,
                };
                return Ok(Flow::Return(value));
            }
            Kind::Break => return Ok(Flow::Break),
            Kind::Continue => return Ok(Flow::Continue),
            Kind::Pass | Kind::Breakpoint | Kind::Annotation { .. } => {}
            Kind::Assert { condition, message } => {
                if !self.eval(condition.context("missing condition")?)?.truthy() {
                    let message = match message {
                        Some(m) => self.eval(*m)?.show()?,
                        None => String::new(),
                    };
                    demand!(!message.is_empty(), "Assertion failed.");
                    fault!("Assertion failed: {message}");
                }
            }
            _ => self.discard(id)?,
        }
        Ok(Flow::Next)
    }

    /// An expression nothing reads the value of.
    fn discard(&mut self, id: NodeId) -> Result<()> {
        match self.kind(id) {
            Kind::Call { .. } => self.call(id, Use::Nothing)?,
            _ => self.eval(id)?,
        };
        Ok(())
    }

    fn iterate(
        &mut self,
        name: &'static str,
        ty: Option<&DataType>,
        (list, proven): (&Value, bool),
        body: NodeId,
    ) -> Result<Flow> {
        let scope = self.locals.len();
        let step = |frame: &mut Self, value: Value| -> Result<Option<Flow>> {
            let value = match ty {
                Some(ty) => value.assigned(ty, true)?,
                None => value,
            };
            frame.locals.push((name, value));
            let flow = frame.suite(body)?;
            frame.locals.truncate(scope);
            Ok(match flow {
                Flow::Break => Some(Flow::Next),
                Flow::Return(v) => Some(Flow::Return(v)),
                _ => None,
            })
        };
        match list {
            Value::Int(n) => {
                for i in 0..*n {
                    if let Some(flow) = step(self, Value::Int(i))? {
                        return Ok(flow);
                    }
                }
            }
            Value::Float(n) => {
                let mut i = 0.;
                while i < *n {
                    if let Some(flow) = step(self, Value::Float(i))? {
                        return Ok(flow);
                    }
                    i += 1.;
                }
            }
            Value::Math(T::Vector2 | T::Vector2i | T::Vector3 | T::Vector3i, c) => {
                let integers = matches!(list.kind(), T::Vector2i | T::Vector3i);
                let (mut at, end, by) = match **c {
                    [from, to] => (from, to, 1.),
                    [from, to, by] => (from, to, by),
                    _ => bail!("expected a range"),
                };
                ensure!(by != 0., "a range needs a step");
                while if by > 0. { at < end } else { at > end } {
                    let value = if integers {
                        Value::Int(at as i64)
                    } else {
                        Value::Float(at)
                    };
                    if let Some(flow) = step(self, value)? {
                        return Ok(flow);
                    }
                    at += by;
                }
            }
            Value::Str(s) => {
                for c in s.chars() {
                    if let Some(flow) = step(self, text(c.to_string()))? {
                        return Ok(flow);
                    }
                }
            }
            // The body can change what it iterates.
            Value::Array(a) | Value::Packed(_, a) => {
                let mut i = 0;
                loop {
                    let Some(value) = a.items.borrow().get(i).cloned() else {
                        break;
                    };
                    if let Some(flow) = step(self, value)? {
                        return Ok(flow);
                    }
                    i += 1;
                }
            }
            Value::Dict(d) => {
                let mut i = 0;
                loop {
                    let Some(key) = d.map.borrow().get_index(i).map(|(_, (k, _))| k.clone()) else {
                        break;
                    };
                    if let Some(flow) = step(self, key)? {
                        return Ok(flow);
                    }
                    i += 1;
                }
            }
            Value::Object(o) => {
                demand!(
                    !o.freed.get(),
                    "{}",
                    if proven {
                        "Trying to iterate on a previously freed object."
                    } else {
                        "Unable to iterate on object of type 'Object'."
                    }
                );
                if matches!(o.native_data, Native::Packed(_)) {
                    let packed = o.packed()?;
                    let mut i = 0;
                    while let Some(packed) = &packed
                        && let Some(value) = packed.at(i)?
                    {
                        if let Some(flow) = step(self, value)? {
                            return Ok(flow);
                        }
                        i += 1;
                    }
                    return Ok(Flow::Next);
                }
                let state = Rc::new(super::value::Arr {
                    items: vec![Value::Nil].into(),
                    ..Default::default()
                });
                // Godot names the object in these errors.
                let call = |name: &str, arg: Value, told: &str| -> Result<Value> {
                    let result = call_locked(list, name, vec![arg]);
                    let result = faults::or_call_fault(result.map(Some), |_| None)?;
                    match result {
                        Some(v) if name == "_iter_get" || state.items.borrow().len() == 1 => Ok(v),
                        _ => fault!(
                            "There was an error calling \"{told}\" on iterator object of type \
                             \"{}\".",
                            list.show()?
                        ),
                    }
                };
                let all = || Value::Array(state.clone());
                let mut more = call("_iter_init", all(), "_iter_next")?;
                while more.truthy() {
                    let current = state.items.borrow()[0].clone();
                    let value = call("_iter_get", current, "_iter_get")?;
                    if let Some(flow) = step(self, value)? {
                        return Ok(flow);
                    }
                    more = call("_iter_next", all(), "_iter_next")?;
                }
            }
            Value::Empty(T::Object) => fault!("Trying to iterate on a null value."),
            _ => fault!(
                "Unable to iterate on object of type '{}'.",
                list.kind().name()
            ),
        }
        Ok(Flow::Next)
    }

    fn matches(&mut self, pattern: NodeId, value: &Value) -> Result<bool> {
        let Kind::Pattern {
            kind,
            node,
            array,
            dictionary,
            ..
        } = self.kind(pattern)
        else {
            bail!("expected a pattern")
        };
        Ok(match kind {
            PatternKind::Wildcard | PatternKind::Rest => true,
            PatternKind::Bind => {
                let name = self.name(node.context("missing name")?)?;
                self.locals.push((name, value.clone()));
                true
            }
            PatternKind::Literal | PatternKind::Expression => {
                let wanted = self.eval(node.context("missing pattern")?)?;
                let text = |v: &Value| matches!(v, Value::Str(_) | Value::Name(_));
                (wanted.kind() == value.kind() || (text(&wanted) && text(value)))
                    && wanted.same(value)
            }
            PatternKind::Array => {
                let Some(items) = (match value {
                    Value::Array(_) => value.items(),
                    _ => None,
                }) else {
                    return Ok(false);
                };
                let open = self.is_rest(array.last().copied());
                let fixed = array.len() - usize::from(open);
                if items.len() < fixed || (!open && items.len() != fixed) {
                    return Ok(false);
                }
                for (pattern, item) in array.iter().zip(&items) {
                    if !self.matches(*pattern, item)? {
                        return Ok(false);
                    }
                }
                true
            }
            PatternKind::Dictionary => {
                let Value::Dict(d) = value else {
                    return Ok(false);
                };
                let open = self.is_rest(dictionary.last().and_then(|(_, v)| *v));
                let fixed = dictionary.len() - usize::from(open);
                let len = d.map.borrow().len();
                if len < fixed || (!open && len != fixed) {
                    return Ok(false);
                }
                for (key, pattern) in &dictionary[..fixed] {
                    let key = self.eval(key.context("missing key")?)?;
                    let Some(item) = d.get(&key) else {
                        return Ok(false);
                    };
                    if let Some(pattern) = pattern
                        && !self.matches(*pattern, &item)?
                    {
                        return Ok(false);
                    }
                }
                true
            }
        })
    }

    fn is_rest(&self, pattern: Option<NodeId>) -> bool {
        pattern.is_some_and(|p| {
            matches!(
                self.kind(p),
                Kind::Pattern {
                    kind: PatternKind::Rest,
                    ..
                }
            )
        })
    }

    // ---- Expressions ----

    fn eval(&mut self, id: NodeId) -> Result<Value> {
        Ok(match self.kind(id) {
            Kind::Literal { value } => literal(value),
            Kind::Identifier { name, .. } => self.lookup(name)?,
            Kind::SelfNode { .. } => {
                Value::Object(self.this.clone().context("self in a static function")?)
            }
            Kind::Array { .. } | Kind::Dictionary { .. } => {
                self.container(id, self.literal_type(id))?
            }
            Kind::UnaryOp { operation, operand } => {
                let v = self.eval(operand.context("missing operand")?)?;
                match operation {
                    UnaryOp::Positive => v,
                    UnaryOp::Negative => ops::negate(&v)?,
                    UnaryOp::Complement => match v {
                        Value::Int(i) => Value::Int(!i),
                        _ => return Err(ops::invalid_unary("~", &v)),
                    },
                    UnaryOp::LogicNot => Value::Bool(!v.truthy()),
                }
            }
            Kind::BinaryOp {
                operation,
                left,
                right,
            } => {
                let a = self.eval(left.context("missing operand")?)?;
                match (operation, a.truthy()) {
                    (BinaryOp::LogicAnd, false) => return Ok(Value::Bool(false)),
                    (BinaryOp::LogicOr, true) => return Ok(Value::Bool(true)),
                    _ => {}
                }
                let b = self.eval(right.context("missing operand")?)?;
                self.operate(*operation, (*left, *right), &a, &b)?
            }
            Kind::TernaryOp {
                condition,
                true_expr,
                false_expr,
            } => {
                let chosen = if self.eval(condition.context("missing condition")?)?.truthy() {
                    true_expr
                } else {
                    false_expr
                };
                self.eval(chosen.context("missing value")?)?
            }
            Kind::Subscript {
                base,
                index,
                is_attribute,
            } => {
                let base_id = base.context("missing base")?;
                let index = index.context("missing index")?;
                if *is_attribute {
                    // Constants are read from the type: the object can be null,
                    // and Godot doesn't evaluate it.
                    let ty = self.datatype(base_id);
                    if ty.kind == TypeKind::Class
                        && ty.is_hard_type()
                        && let Some((class, m)) = class_of(ty)?.find(self.name(index)?)
                        && let Some(value) = class.constant(m)?
                    {
                        return Ok(value);
                    }
                    get_member(&self.eval(base_id)?, self.name(index)?)?
                } else {
                    let base = self.eval(base_id)?;
                    let direct = self.has_indexes(base_id) && self.is_int(index);
                    let folded = self.script.tree[index].folded;
                    let index = self.eval(index)?;
                    // Godot takes a constant StringName for the name of a member. Only
                    // here does it make a difference.
                    if let Value::Object(o) = &base
                        && matches!(o.native_data, Native::Packed(_))
                        && let Value::Name(name) = &index
                        && folded.context("whether this index is constant is unknown")?
                    {
                        return get_member(&base, name);
                    }
                    ops::index(&base, &index, direct)?
                }
            }
            Kind::Call { .. } => self.call(id, Use::Value)?,
            Kind::Assignment {
                operation,
                assignee,
                assigned_value,
                ..
            } => {
                let assignee = assignee.context("missing target")?;
                let value = assigned_value.context("missing value")?;
                let ty = self.datatype(assignee);
                let checked = *operation != AssignOp::None || !self.proven(value);
                let mut place;
                let value = if *operation == AssignOp::None {
                    let value = self.eval(value)?;
                    place = self.place(assignee)?;
                    value
                } else {
                    place = self.place(assignee)?;
                    let old = self.read(&place)?;
                    let value = self.eval(value)?;
                    // The right side can move locals: find the target again.
                    if matches!(place, Place::Local(_)) {
                        place = self.place(assignee)?;
                    }
                    let operands = (Some(assignee), *assigned_value);
                    self.operate(compound(*operation), operands, &old, &value)?
                };
                // The value of a member is the base's business.
                let value = match self.kind(assignee) {
                    Kind::Identifier { .. } => value.assigned(ty, checked)?,
                    _ => value,
                };
                self.write(place, value)?;
                Value::Nil
            }
            Kind::Cast { operand, .. } => {
                let v = self.eval(operand.context("missing operand")?)?;
                let ty = self.datatype(id);
                ensure!(!ty.unknown && ty.is_set(), "cast to an unresolved type");
                v.cast_as(ty)?
            }
            Kind::TypeTest { operand, test_type } => {
                let v = self.eval(operand.context("missing operand")?)?;
                let ty = self.datatype(test_type.context("missing type")?);
                demand!(
                    !matches!(&v, Value::Object(o) if o.freed.get())
                        || !matches!(
                            ty.kind,
                            TypeKind::Native | TypeKind::Script | TypeKind::Class
                        ),
                    "Left operand of 'is' is a previously freed instance."
                );
                Value::Bool(v.is(ty)?)
            }
            Kind::Lambda { function, .. } => {
                let names = self.captures(*function);
                let captures = names
                    .0
                    .iter()
                    .filter_map(|n| Some((*n, self.locals.iter().rfind(|l| l.0 == *n)?.1.clone())))
                    .collect();
                Value::Callable(Rc::new(Callable::Lambda(Lambda {
                    class: self.class.clone(),
                    this: self.this.clone().filter(|_| names.1),
                    function: *function,
                    captures,
                })))
            }
            Kind::Preload {
                resolved_path,
                path,
            } => {
                if resolved_path.is_empty() {
                    let path = self.eval(path.context("missing path")?)?.to_text()?;
                    preload(&resolve_path(&self.script.script_path, &path))?
                } else {
                    preload(resolved_path)?
                }
            }
            Kind::GetNode { full_path, .. } => {
                let this = self.this.as_ref().context("no node here")?;
                this.call_native("get_node", &[Value::Path(full_path.as_str().into())])?
                    .context("no node here")?
            }
            Kind::Await { to_await } => {
                let operand = to_await.context("missing operand")?;
                let v = match self.kind(operand) {
                    Kind::Call { .. } => self.call(operand, Use::Await)?,
                    _ => self.eval(operand)?,
                };
                let signal = match &v {
                    Value::Object(o) if o.freed.get() => {
                        fault!("Trying to await on a freed object.")
                    }
                    Value::Signal(..) => v,
                    Value::Object(o) if o.task.borrow().strong_count() > 0 => {
                        Value::Signal(o.clone(), "completed".into())
                    }
                    _ => return Ok(v),
                };
                // A suspended call does not keep its object alive.
                let this = self.this.take().map(|this| this.downgrade());
                let value = wait(signal)?;
                self.at(self.line);
                if let Some(this) = this {
                    self.this = Some(
                        this.upgrade()
                            .context("Resumed function after await, but class instance is gone.")?,
                    );
                }
                value
            }
            other => bail!("unsupported expression {}", node_name(other)),
        })
    }

    /// An array or dictionary literal, and the type of its elements.
    fn container(&mut self, id: NodeId, ty: Option<&DataType>) -> Result<Value> {
        Ok(match self.kind(id) {
            Kind::Array { elements } => {
                let items = elements
                    .iter()
                    .map(|e| self.eval(*e))
                    .collect::<Result<_>>()?;
                match ty {
                    Some(ty) => typing::typed_array(ty, items)?,
                    None => array(items),
                }
            }
            Kind::Dictionary {
                elements,
                lua_style,
            } => {
                let dict = Dict {
                    ty: ty.map(|ty| {
                        [0, 1]
                            .map(|i| ty.get_container_element_type_or_variant(i))
                            .into()
                    }),
                    ..Default::default()
                };
                for (key, value) in elements {
                    let key = key.context("missing key")?;
                    let key = match self.kind(key) {
                        Kind::Identifier { name, .. } if *lua_style => {
                            Value::Name(name.as_str().into())
                        }
                        Kind::Literal { value } if *lua_style => match literal(value) {
                            Value::Str(name) => Value::Name(name),
                            key => key,
                        },
                        _ => self.eval(key)?,
                    };
                    let value = self.eval(value.context("missing value")?)?;
                    dict.put(key, value)?;
                }
                Value::Dict(dict.into())
            }
            _ => self.eval(id)?,
        })
    }

    /// The type the analyzer gave an array or dictionary literal.
    fn literal_type(&self, id: NodeId) -> Option<&'static DataType> {
        Some(self.datatype(id)).filter(|ty| ty.container_element_types.iter().any(typed))
    }

    /// The names a lambda may take from the scopes around it.
    fn captures(&self, function: NodeId) -> Names {
        let key = (std::ptr::from_ref(self.script) as usize, function.0);
        if let Some(names) = RT.with(|rt| rt.captures.borrow().get(&key).cloned()) {
            return names;
        }
        let tree = &self.script.tree;
        let span = tree[function].span;
        let inside = || tree.nodes.iter().filter(|n| span.contains_range(n.span));
        let mut names: Vec<_> = inside().filter_map(|n| n.identifier_name()).collect();
        names.sort_unstable();
        names.dedup();
        // What isn't a name of its own: declarations and attributes.
        let mut declared = vec![];
        let mut attributes = vec![];
        for node in inside() {
            match &node.kind {
                Kind::Variable { a, .. } | Kind::Parameter(a) | Kind::Constant(a) => {
                    declared.push(tree.name_of(a.identifier).to_string());
                }
                Kind::For { variable, .. } => {
                    declared.extend(variable.map(|id| tree.name_of(id).to_string()));
                }
                Kind::Pattern { binds, .. } => {
                    declared.extend(binds.iter().map(|(name, _)| name.clone()));
                }
                Kind::Subscript {
                    index: Some(index),
                    is_attribute: true,
                    ..
                } => attributes.push(index.0 as usize),
                _ => {}
            }
        }
        let uses_self = tree.nodes.iter().enumerate().any(|(i, node)| {
            span.contains_range(node.span)
                && match &node.kind {
                    Kind::SelfNode { .. }
                    | Kind::GetNode { .. }
                    | Kind::Call { is_super: true, .. } => true,
                    Kind::Identifier { name, .. } => {
                        !attributes.contains(&i)
                            && !declared.contains(name)
                            && !self.locals.iter().any(|l| l.0 == name)
                            && self.belongs_to_object(name)
                    }
                    _ => false,
                }
        });
        let names: Names = (names, uses_self).into();
        RT.with(|rt| rt.captures.borrow_mut().insert(key, names.clone()));
        names
    }

    /// Whether a member of this name needs an instance.
    fn belongs_to_object(&self, name: &str) -> bool {
        if let Some((class, m)) = self.class.find(name) {
            return match &class.script.tree[m.node].kind {
                Kind::Variable { is_static, .. } => !is_static,
                Kind::Function(f) => !f.is_static,
                Kind::Signal { .. } => true,
                _ => false,
            };
        }
        native_member(&self.class.native(), |c| {
            (c.property(name).is_some() || c.has_signal(name) || c.method_info(name).is_some())
                .then_some(())
        })
        .is_some()
    }

    fn lookup(&mut self, name: &'static str) -> Result<Value> {
        if let Some((_, v)) = self.locals.iter().rfind(|l| l.0 == name) {
            return Ok(v.clone());
        }
        if let Some((class, m)) = self.class.find(name) {
            return read_member(&class, m, self.this.as_ref(), self.raw == Some(name));
        }
        if let Some(this) = &self.this {
            if let Some(v) = this.native_property(name)? {
                return Ok(v);
            }
            if this.has_signal(name) {
                return Ok(Value::Signal(this.clone(), name.into()));
            }
        }
        let native = self.class.native();
        if let Some(v) = native_constant(&native, name) {
            return Ok(v);
        }
        let utility =
            builtins::is_gdscript_utility(name) || engine().utility_functions.contains_key(name);
        if !utility
            && let Some(this) = &self.this
            && (name == "free"
                || native_member(&native, |c| c.has_method(name).then_some(())).is_some())
        {
            return Ok(Value::Callable(
                Callable::Method(Value::Object(this.clone()), name.into()).into(),
            ));
        }
        for class in self.class.scopes() {
            if let Some(m) = class.data().get_member(name) {
                return read_member(&class, m, None, false);
            }
            if let Base::Native(native) = &class.base
                && let Some(v) = native_constant(native, name)
            {
                return Ok(v);
            }
        }
        let file = class_at(self.script, self.script.head())?;
        if file.name() == name {
            return Ok(Value::Class(file));
        }
        if let Some(path) = project()?.class_path(name) {
            return load(path);
        }
        if let Some(node) = RT.with(|rt| rt.autoloads.borrow().get(name).cloned()) {
            return Ok(Value::Object(node));
        }
        if let Some(t) = T::from_name(name) {
            return Ok(Value::Native(t.name().into()));
        }
        if name == "Variant" {
            return Ok(Value::Native("Variant".into()));
        }
        if engine().singletons.contains(name) {
            return Ok(Value::Object(singleton(name)));
        }
        if engine().classes.contains_key(name) {
            return Ok(Value::Native(name.into()));
        }
        if let Some((_, v)) = engine().global_enum_values.get(name) {
            return Ok(Value::Int(*v));
        }
        if let Some(values) = engine().global_enum_members.get(name) {
            return Ok(enumeration(values));
        }
        if utility {
            return Ok(Value::Callable(Callable::Utility(name.into()).into()));
        }
        Ok(Value::Float(match name {
            "PI" => std::f64::consts::PI,
            "TAU" => std::f64::consts::TAU,
            "INF" => f64::INFINITY,
            "NAN" => f64::NAN,
            _ => bail!("Identifier \"{name}\" not declared in the current scope."),
        }))
    }

    fn call(&mut self, id: NodeId, used: Use) -> Result<Value> {
        let Kind::Call {
            callee,
            arguments,
            function_name,
            is_super,
            ..
        } = self.kind(id)
        else {
            bail!("expected a call")
        };
        let wanted = self.literal_types(*callee, arguments, function_name, *is_super)?;
        let args = arguments
            .iter()
            .enumerate()
            .map(|(i, a)| match wanted.get(i) {
                Some(Some(ty)) => self.container(*a, Some(ty)),
                _ => self.eval(*a),
            })
            .collect::<Result<Vec<_>>>()?;
        // `a.b()` reads `a` after the arguments.
        let receiver = match callee.map(|c| self.kind(c)) {
            Some(Kind::Subscript {
                base: Some(base),
                is_attribute: true,
                ..
            }) => Some(self.eval(*base)?),
            Some(Kind::Identifier { .. }) | None => None,
            Some(other) => bail!("calling {} is unsupported", node_name(other)),
        };
        let name = function_name.as_str();
        if *is_super {
            return sited(self.call_super(name, args), || format!("function '{name}'"));
        }
        if let Some(receiver) = receiver {
            let bound = match callee.map(|c| self.kind(c)) {
                Some(Kind::Subscript {
                    base: Some(base), ..
                }) if used != Use::Await => self.is_bound(*base, name)?,
                _ => false,
            };
            return self.call_on(&receiver, name, args, used, bound);
        }
        if let Some((class, m)) = self.class.find(name)
            && m.kind == MemberKind::Function
        {
            let receiver = match &self.this {
                Some(this) => Value::Object(this.clone()),
                None => Value::Class(class),
            };
            return self.call_on(&receiver, name, args, used, false);
        }
        if let Some(t) = T::from_name(name) {
            let made = ops::constructible(t, &args).and_then(|()| ops::construct(t, args));
            return sited(made, || format!("'{}' constructor", t.name()));
        }
        let is_gdscript = builtins::is_gdscript_utility(name);
        if is_gdscript || engine().utility_functions.contains_key(name) {
            let result = builtins::utility_from(&self.script.script_path, name, args);
            return result.map_err(|e| match e.downcast_ref::<Fault>() {
                Some(Fault::Call(fault)) => {
                    let kind = if is_gdscript { "GDScript " } else { "" };
                    faults::script(fault.in_utility(kind, name))
                }
                _ => e,
            });
        }
        if let Some(this) = &self.this
            && (name == "free" || native_method(&this.native, name).is_some())
        {
            let receiver = Value::Object(this.clone());
            return self.call_on(&receiver, name, args, used, name != "free");
        }
        if name == "new" || native_method(&self.class.native(), name).is_some() {
            return self.call_on(&Value::Class(self.class.clone()), name, args, used, false);
        }
        for class in self.class.scopes() {
            if class.own_function(name).is_some() {
                return self.call_on(&Value::Class(class), name, args, used, false);
            }
        }
        bail!("Function \"{name}()\" not found in base self.")
    }

    /// The types of the parameters of a call with literals among its
    /// arguments: these take the type of the elements the function wants.
    fn literal_types(
        &self,
        callee: Option<NodeId>,
        arguments: &[NodeId],
        name: &str,
        is_super: bool,
    ) -> Result<Vec<Option<&'static DataType>>> {
        let is_literal =
            |id: &NodeId| matches!(self.kind(*id), Kind::Array { .. } | Kind::Dictionary { .. });
        if !arguments.iter().any(is_literal) {
            return Ok(vec![]);
        }
        let class = match callee.map(|c| self.kind(c)) {
            Some(Kind::Subscript {
                base: Some(base), ..
            }) => {
                let ty = self.datatype(*base);
                match ty.kind {
                    TypeKind::Class | TypeKind::Script if ty.is_hard_type() => Some(class_of(ty)?),
                    _ => None,
                }
            }
            _ => match &self.class.base {
                Base::Script(base) if is_super => Some(base.clone()),
                _ => Some(self.class.clone()),
            },
        };
        let name = if name == "new" { "_init" } else { name };
        let found = class.and_then(|c| c.scopes().into_iter().find_map(|c| c.find(name)));
        let Some((class, m)) = found.filter(|(_, m)| m.kind == MemberKind::Function) else {
            return Ok(vec![]);
        };
        let tree = &class.script.tree;
        let parameters = tree.function(m.node).parameters.iter().zip(arguments);
        Ok(parameters
            .map(|(p, a)| {
                let ty = &tree[*p].datatype;
                let typed = ty.container_element_types.iter().any(typed);
                (typed && is_literal(a)).then_some(ty)
            })
            .collect())
    }

    /// Whether the call is compiled to a method of the engine, which the
    /// static type of the base has.
    fn is_bound(&self, base: NodeId, name: &str) -> Result<bool> {
        let ty = self.datatype(base);
        if !ty.is_hard_type() || ty.is_meta_type {
            return Ok(false);
        }
        let class: Rc<str> = match ty.kind {
            TypeKind::Native => ty.native_type.as_str().into(),
            TypeKind::Script | TypeKind::Class => native_of(ty)?,
            _ => return Ok(false),
        };
        Ok(native_method(&class, name).is_some())
    }

    fn call_on(
        &self,
        base: &Value,
        name: &str,
        args: Vec<Value>,
        used: Use,
        bound: bool,
    ) -> Result<Value> {
        if bound {
            match base {
                Value::Nil | Value::Empty(T::Object) => {
                    fault!("Cannot call method '{name}' on a null value.")
                }
                Value::Object(o) if o.freed.get() => {
                    fault!("Cannot call method '{name}' on a previously freed instance.")
                }
                _ => {}
            }
        }
        let first = args.first().filter(|_| name == "call").cloned();
        // Godot looks at this before it looks whether the call failed.
        let void = || {
            let method = match base {
                Value::Object(_) if name == "free" => return used == Use::Value && !bound,
                Value::Object(o) if o.freed.get() => None,
                Value::Object(o) => native_method(&o.native, name),
                _ => engine()
                    .builtins
                    .get(base.kind().name())
                    .and_then(|b| b.methods.get(name)),
            };
            used == Use::Value && !bound && method.is_some_and(|m| m.ret == "void")
        };
        const VOID: &str = "Trying to get a return value of a method that returns \"void\"";
        let value = match call_locked(base, name, args).map_err(|e| e.downcast::<Fault>()) {
            Ok(value) => value,
            Err(Ok(Fault::Call(_))) if name != "free" && void() => fault!("{VOID}"),
            Err(Ok(Fault::Call(mut fault))) => {
                let place = match (base, &first) {
                    _ if name == "call" && base.kind() == T::Callable => {
                        format!("function '{} (Callable)'", base.show()?)
                    }
                    (_, Some(first)) => {
                        if let CallFaultKind::Argument { at, .. } = &mut fault.kind {
                            *at += 1;
                        }
                        on(base, &format!("{} (via call)", first.show()?))
                    }
                    (Value::Object(o), _)
                        if name == "free" && matches!(fault.kind, CallFaultKind::NoMethod) =>
                    {
                        demand!(
                            !o.is_native("RefCounted"),
                            "Attempted to free a RefCounted object."
                        );
                        fault!("Attempted to free a locked object (calling or emitting).")
                    }
                    (Value::Native(class), _) if T::from_name(class).is_some() => {
                        format!("static function '{name}' in type '{class}'")
                    }
                    _ => on(base, name),
                };
                fault!("{}", fault.in_script(&place))
            }
            Err(Ok(fault)) => return Err(fault.into()),
            Err(Err(e)) => return Err(e),
        };
        if used == Use::Value && !bound {
            demand!(!matches!(value, Value::Nil) || !void(), "{VOID}");
            demand!(
                !matches!(&value, Value::Object(o) if &*o.native == "GDScriptFunctionState"),
                "Trying to call an async function without \"await\"."
            );
        }
        Ok(value)
    }

    /// An operator between two expressions. Godot doesn't leave the function
    /// for a wrong format when it compiled `%` for the types of both sides.
    fn operate(
        &self,
        op: BinaryOp,
        (left, right): (Option<NodeId>, Option<NodeId>),
        a: &Value,
        b: &Value,
    ) -> Result<Value> {
        let result = ops::binary(op, a, b);
        let proven = |id: Option<NodeId>| {
            id.is_some_and(|id| self.proven(id) && self.datatype(id).kind == TypeKind::Builtin)
        };
        match (result, a) {
            (Err(e), Value::Str(_) | Value::Name(_))
                if op == BinaryOp::Modulo && proven(left) && proven(right) =>
            {
                let Some(Fault::Script(why)) = e.downcast_ref() else {
                    return Err(e);
                };
                let why = why.strip_suffix(" in operator '%'.").unwrap_or(why);
                let why = format!("String formatting error: {why}.");
                faults::refused(text(a.to_text()?), "Method/function failed.", &why)
            }
            (result, _) => result,
        }
    }

    fn call_super(&mut self, name: &str, args: Vec<Value>) -> Result<Value> {
        let this = self.this.clone();
        if let Base::Script(base) = &self.class.base {
            if name == "_init" {
                construct(base, &this.context("no instance")?, args)?;
                return Ok(Value::Nil);
            }
            if let Some((class, m)) = base.find(name)
                && m.kind == MemberKind::Function
            {
                return call_function(&class, m.node, this, args, &[]);
            }
        }
        if name == "_init" {
            return Ok(Value::Nil);
        }
        let count = args.len();
        this.context("no instance")?
            .call_native(name, &args)?
            .ok_or_else(|| faults::call(CallFaultKind::NoMethod, count))
    }

    // ---- Assignment ----

    fn place(&mut self, id: NodeId) -> Result<Place> {
        Ok(match self.kind(id) {
            Kind::Identifier { name, .. } => {
                if let Some(at) = self.locals.iter().rposition(|l| l.0 == name) {
                    return Ok(Place::Local(at));
                }
                for class in self.class.scopes() {
                    if let Some(m) = class.data().get_member(name) {
                        return Ok(Place::Variable(class, m));
                    }
                }
                Place::Native(name)
            }
            Kind::Subscript {
                base,
                index,
                is_attribute,
            } => {
                let base_id = base.context("missing base")?;
                let index = index.context("missing index")?;
                // A vector or a packed array inside something else has to be
                // written back to where it came from.
                let (base, back) = match self.kind(base_id) {
                    Kind::Identifier { .. } | Kind::Subscript { .. } => {
                        let place = self.base_place(base_id)?;
                        match place {
                            Some(place) => {
                                let value = self.read(&place)?;
                                (value, Some(Box::new(place)))
                            }
                            None => (self.eval(base_id)?, None),
                        }
                    }
                    _ => (self.eval(base_id)?, None),
                };
                if *is_attribute {
                    Place::Member(base, self.name(index)?.into(), back)
                } else {
                    let direct = self.has_indexes(base_id) && self.is_int(index);
                    // Elements of any type are checked again when written.
                    let packed = direct && matches!(base, Value::Packed(..));
                    Place::Index(base, self.eval(index)?, [direct, packed], back)
                }
            }
            other => bail!("can't assign to {}", node_name(other)),
        })
    }

    /// The place of a base, unless it names a class or a constant.
    fn base_place(&mut self, id: NodeId) -> Result<Option<Place>> {
        if let Kind::Identifier { name, .. } = self.kind(id)
            && !self.locals.iter().any(|l| l.0 == name)
        {
            return Ok(match self.class.find(name) {
                Some((owner, m)) if m.kind == MemberKind::Variable => {
                    Some(Place::Variable(owner, m))
                }
                Some(_) => None,
                None => {
                    let property = match &self.this {
                        Some(this) => this.native_property(name)?.is_some(),
                        None => false,
                    };
                    property.then_some(Place::Native(name))
                }
            });
        }
        self.place(id).map(Some)
    }

    fn read(&mut self, place: &Place) -> Result<Value> {
        match place {
            Place::Local(at) => Ok(self.locals[*at].1.clone()),
            Place::Variable(class, m) => read_variable(
                class,
                m,
                self.this.as_ref(),
                self.raw == Some(m.name.as_str()),
            ),
            Place::Native(name) => self.lookup(name),
            Place::Member(base, name, _) => get_member(base, name),
            Place::Index(base, index, direct, _) => ops::index(base, index, direct[0]),
        }
    }

    fn write(&mut self, place: Place, value: Value) -> Result<()> {
        let (changed, back) = match place {
            Place::Local(at) => {
                let old = std::mem::replace(&mut self.locals[at].1, value);
                drop(old);
                return Ok(());
            }
            Place::Variable(class, m) => {
                let raw = self.raw == Some(m.name.as_str());
                let given = value.described();
                let written = write_variable(&class, m, self.this.as_ref(), raw, value)?;
                demand!(
                    written,
                    "Error setting property '{}' with value of type {given}.",
                    m.name
                );
                return Ok(());
            }
            Place::Native(name) => {
                let this = self.this.as_ref().context("no instance")?;
                let given = value.described();
                demand!(
                    this.set_native_property(name, value)?,
                    "Error setting property '{name}' with value of type {given}."
                );
                return Ok(());
            }
            Place::Member(base, name, back) => (set_member(&base, &name, value)?, back),
            Place::Index(base, index, direct, back) => {
                (ops::set_index(&base, &index, value, direct[1])?, back)
            }
        };
        match (changed, back) {
            (Some(new), Some(back)) => self.write(*back, new),
            (Some(_), None) => Ok(()),
            _ => Ok(()),
        }
    }
}

impl Class {
    /// The variable a named accessor (`set = f`) belongs to.
    fn accessed_by(&self, function: &str) -> Option<&'static str> {
        let tree = &self.script.tree;
        self.data()
            .members
            .iter()
            .find(|m| match &tree[m.node].kind {
                Kind::Variable {
                    property: PropertyStyle::SetGet,
                    setter,
                    getter,
                    ..
                } => [setter, getter]
                    .into_iter()
                    .flatten()
                    .any(|id| tree[*id].identifier_name() == Some(function)),
                _ => false,
            })
            .map(|m| m.name.as_str())
    }
}

/// An error that already says where it happened.
#[derive(Debug)]
struct Located(String);
impl std::fmt::Display for Located {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Located {}

fn node_name(kind: &Kind) -> String {
    let name = format!("{kind:?}");
    name.split([' ', '(', '{']).next().unwrap_or("?").into()
}

fn freeze(value: &Value) {
    match value {
        Value::Array(a) => {
            a.readonly.set(true);
            a.items.borrow().iter().for_each(freeze);
        }
        Value::Dict(d) => {
            d.readonly.set(true);
            d.map.borrow().values().for_each(|(_, v)| freeze(v));
        }
        _ => {}
    }
}

fn literal(value: &Variant) -> Value {
    match value {
        Variant::Nil | Variant::NullObject => Value::Nil,
        Variant::Bool(b) => Value::Bool(*b),
        Variant::Int(i) => Value::Int(*i),
        Variant::Float(f) => Value::Float(*f),
        Variant::String(s) => text(s),
        Variant::StringName(s) => Value::Name(s.as_str().into()),
        Variant::NodePath(s) => super::strings::path(s),
        Variant::Array(items) => array(items.iter().map(literal).collect()),
    }
}

fn compound(op: AssignOp) -> BinaryOp {
    match op {
        AssignOp::Subtraction => BinaryOp::Subtraction,
        AssignOp::Multiplication => BinaryOp::Multiplication,
        AssignOp::Division => BinaryOp::Division,
        AssignOp::Modulo => BinaryOp::Modulo,
        AssignOp::Power => BinaryOp::Power,
        AssignOp::BitShiftLeft => BinaryOp::BitLeftShift,
        AssignOp::BitShiftRight => BinaryOp::BitRightShift,
        AssignOp::BitAnd => BinaryOp::BitAnd,
        AssignOp::BitOr => BinaryOp::BitOr,
        AssignOp::BitXor => BinaryOp::BitXor,
        AssignOp::None | AssignOp::Addition => BinaryOp::Addition,
    }
}

// ---- Running ----

/// Runs `main` with room for deep recursion, then ends the process.
pub fn start(main: impl FnOnce() -> Result<i32> + Send + 'static) -> Result<()> {
    std::thread::Builder::new()
        .stack_size(MAIN_STACK)
        .spawn(move || {
            enter_stack(MAIN_STACK);
            let code = main().unwrap_or_else(|e| {
                // Nothing a script printed may be lost.
                print!("{}", faults::transcript().0);
                // A located error already says everything.
                if e.is::<Located>() {
                    eprintln!("{e}");
                } else {
                    eprintln!("Error: {e:#}");
                }
                1
            });
            // Leaves without running the destructors of what scripts still hold.
            std::process::exit(code);
        })?
        .join()
        .map_err(|_| anyhow!("the interpreter stopped"))
}

pub fn set_project(project: Project) -> &'static Project {
    let project: &'static Project = Box::leak(Box::new(project));
    RT.with(|rt| rt.project.set(Some(project)));
    project
}

/// Runs `test()` of a script as Godot's GDScript test runner does: what the
/// analyzer reports, then what the script prints and the errors it makes.
pub fn test(root: &Path, path: &str) -> Result<()> {
    let (root, path) = (root.to_owned(), path.to_owned());
    start(move || {
        system::open(&root, vec![])?;
        let report = set_project(Project::open(&root))
            .check_like_godot_tests(&path)
            .with_context(|| format!("can't read {path}"))?;
        let Some(warnings) = report.strip_prefix("GDTEST_OK") else {
            print!("{report}");
            bail!("the analysis failed")
        };
        faults::transcribe();
        let Value::Class(class) = load(&path)? else {
            bail!("expected a script")
        };
        let object = instantiate(&class, vec![])?;
        call_method(&object, "test", vec![])?;
        flush()?;
        let (printed, failed) = faults::transcript();
        let status = if failed { "RUNTIME_ERROR" } else { "OK" };
        print!("GDTEST_{status}{warnings}{printed}");
        Ok(0)
    })
}
