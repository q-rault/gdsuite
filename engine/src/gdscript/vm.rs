//! Classes, calls, statements and expressions.
use super::{
    builtins,
    object::{Obj, WeakObj},
    ops, resource, system,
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
    engine::{NativeClass, engine},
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
/// What a call may still need below the point where it is checked.
const STACK_RESERVE: usize = 512 << 10;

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
    tree: RefCell<Option<Obj>>,
    autoloads: RefCell<HashMap<String, Obj>>,
    /// Loaded files, while something uses them.
    resources: RefCell<HashMap<String, WeakObj>>,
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
            call_value(&callable, args)?;
        }
        take_error()?;
    }
    take_error()
}
fn take_error() -> Result<()> {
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
    fn data(&self) -> &'static gdanalyzer::ast::ClassData {
        self.script.tree.class(self.node)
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
    fn scopes(self: &Rc<Self>) -> Vec<Rc<Class>> {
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
    pub fn has_variable(self: &Rc<Self>, name: &str) -> bool {
        self.find(name)
            .is_some_and(|(_, m)| m.kind == MemberKind::Variable)
    }
    pub fn is_exported(self: &Rc<Self>, name: &str) -> bool {
        self.find(name).is_some_and(|(c, m)| {
            matches!(
                c.script.tree[m.node].kind,
                Kind::Variable { exported: true, .. }
            )
        })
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
    pub fn name(&self) -> String {
        self.data()
            .identifier
            .map_or_else(String::new, |i| self.script.tree.name_of(i))
    }

    fn frame(self: &Rc<Self>, this: Option<Obj>) -> Frame {
        Frame {
            script: self.script,
            class: self.clone(),
            this,
            locals: vec![],
            function: "",
            raw: None,
        }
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
        for (m, a) in &variables {
            if let Some(init) = a.initializer {
                let value = frame.eval(init)?.convert(&tree[m.node].datatype)?;
                self.statics.borrow_mut().insert(&m.name, value);
            }
        }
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

/// What a variable holds before it is assigned.
fn initial(ty: &DataType) -> Value {
    match ty.kind {
        _ if !ty.is_hard_type() || ty.is_meta_type => Value::Nil,
        TypeKind::Builtin => {
            let value = ops::default(ty.builtin_type);
            value.clone().convert(ty).unwrap_or(value)
        }
        TypeKind::Enum => Value::Int(0),
        _ => Value::Nil,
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
    class_at(script, node)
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
    let script = project()?
        .analyzed_whole(path)
        .with_context(|| format!("can't load {path}"))?;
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
    let path = format!("gdscript://{}.gd", next_id());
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
        let ty = &class.script.tree[m.node].datatype;
        if m.kind != MemberKind::Variable
            || (ty.is_hard_type() && value.clone().convert(ty).is_err())
        {
            return Ok(());
        }
        return write_variable(&class, m, Some(obj), false, value);
    }
    obj.set_native_property(name, value).map(|_| ())
}

pub fn load(path: &str) -> Result<Value> {
    if path.ends_with(".gd") {
        let script = load_script(path)?;
        return Ok(Value::Class(class_at(script, script.head())?));
    }
    let loaded = RT.with(|rt| rt.resources.borrow().get(path)?.upgrade());
    if let Some(loaded) = loaded {
        return Ok(Value::Object(loaded));
    }
    let resource = resource::load(path).with_context(|| format!("can't load {path}"))?;
    let known = resource.downgrade();
    RT.with(|rt| rt.resources.borrow_mut().insert(path.into(), known));
    Ok(Value::Object(resource))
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

/// An object of an engine class that has a script made for it or a base of it.
pub fn instantiate_as(native: &str, class: &Rc<Class>, args: Vec<Value>) -> Result<Obj> {
    ensure!(
        inherits(native, &class.native()),
        "Script inherits from native type '{}', so it can't be assigned to an object of type: '{native}'",
        class.native()
    );
    ensure!(
        !class.data().is_abstract,
        "Cannot construct abstract class \"{}\".",
        class.name()
    );
    let obj = Obj::new(native, Some(class.clone()));
    let mut chain = class.chain();
    chain.reverse();
    for class in &chain {
        for (m, _) in class.fields() {
            let value = initial(&class.script.tree[m.node].datatype);
            obj.fields.borrow_mut().insert(&m.name, value);
        }
    }
    for class in &chain {
        class.initialize_fields(&obj, false)?;
    }
    construct(class, &obj, args)?;
    Ok(obj)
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
            None => {
                ensure!(args.is_empty(), "too many arguments for the constructor");
                Ok(())
            }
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
        for (m, a) in self.fields() {
            let late = matches!(tree[m.node].kind, Kind::Variable { onready: true, .. });
            if let Some(init) = a.initializer
                && late == on_ready
            {
                let value = frame.eval(init)?.convert(&tree[m.node].datatype)?;
                obj.fields.borrow_mut().insert(&m.name, value);
            }
        }
        Ok(())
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
    if let Some(class) = &obj.class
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
    pub fn name(&self) -> String {
        let tree = &self.class.script.tree;
        match tree.function(self.function).identifier {
            Some(id) => format!("{}(lambda)", tree.name_of(id)),
            None => "<anonymous lambda>(lambda)".into(),
        }
    }
    pub fn method(&self) -> String {
        let name = self.name();
        name.trim_end_matches("(lambda)").into()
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
}

impl Task {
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

pub fn call_function(
    class: &Rc<Class>,
    function: NodeId,
    this: Option<Obj>,
    args: Vec<Value>,
    captures: &[(&'static str, Value)],
) -> Result<Value> {
    ensure!(
        stack_position() > RT.with(|rt| rt.stack_limit.get()),
        "Stack overflow. Check for infinite recursion in your script."
    );
    let f = class.script.tree.function(function);
    let mut frame = class.frame(this);
    frame.locals = captures.to_vec();
    frame.function = f.identifier.map_or("", |id| {
        class.script.tree[id].identifier_name().unwrap_or_default()
    });
    if !f.is_coroutine {
        return frame.run(function, args);
    }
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
        bail!("Attempt to call a null or invalid Callable.")
    };
    match &**c {
        Callable::Method(receiver, name) => call_method(receiver, name, args),
        Callable::Lambda(l) => {
            call_function(&l.class, l.function, l.this.clone(), args, &l.captures)
        }
        Callable::Utility(name) => builtins::utility(name, args),
        Callable::Bind(inner, bound) => {
            args.extend(bound.iter().cloned());
            call_value(inner, args)
        }
        Callable::Unbind(inner, n) => {
            ensure!(args.len() >= *n, "too few arguments to unbind");
            args.truncate(args.len() - n);
            call_value(inner, args)
        }
        Callable::Redraw(item) => item.redraw().map(|()| Value::Nil),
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

pub fn call_method(receiver: &Value, name: &str, args: Vec<Value>) -> Result<Value> {
    match receiver {
        Value::Object(obj) => {
            ensure!(
                !obj.freed.get(),
                "Attempt to call function '{name}' on a previously freed instance."
            );
            if let Some((class, m)) = obj.class.as_ref().and_then(|c| c.find(name))
                && m.kind == MemberKind::Function
            {
                if name == "_ready" {
                    make_ready(obj)?;
                }
                return call_function(&class, m.node, Some(obj.clone()), args, &[]);
            }
            obj.call_native(name, &args)?
                .with_context(|| format!("Nonexistent function '{name}' in base '{}'.", obj.native))
        }
        Value::Class(class) => match (name, args.as_slice()) {
            ("new", _) => instantiate(class, args),
            _ if class.has_function(name) => {
                let (class, m) = class.find(name).context("missing function")?;
                ensure!(
                    class.script.tree.function(m.node).is_static,
                    "Cannot call non-static function \"{name}()\" on a class."
                );
                call_function(&class, m.node, None, args, &[])
            }
            ("get_class", []) => Ok(text("GDScript")),
            ("get_path", []) => Ok(text(class.path())),
            ("get_global_name", []) => Ok(Value::Name(class.name().into())),
            ("get_base_script", []) => Ok(match &class.base {
                Base::Script(base) => Value::Class(base.clone()),
                Base::Native(_) => Value::Nil,
            }),
            ("get_instance_base_type", []) => Ok(Value::Name(class.native())),
            ("call", [name, rest @ ..]) => call_method(receiver, &name.to_text()?, rest.to_vec()),
            ("is_class", [name]) => Ok(Value::Bool(inherits("GDScript", &name.to_text()?))),
            _ => builtins::static_method(&class.native(), name, args),
        },
        Value::Native(class) => {
            if name == "new" {
                let native = engine()
                    .classes
                    .get(&**class)
                    .with_context(|| format!("unknown class {class}"))?;
                ensure!(
                    native.instantiable && args.is_empty(),
                    "can't create a {class}"
                );
                return Ok(Value::Object(Obj::new(class, None)));
            }
            builtins::static_method(class, name, args)
        }
        _ => builtins::method(receiver, name, args),
    }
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

fn write_variable(
    class: &Rc<Class>,
    m: &'static Member,
    this: Option<&Obj>,
    raw: bool,
    value: Value,
) -> Result<()> {
    let node = &class.script.tree[m.node];
    let Kind::Variable {
        property,
        setter,
        is_static,
        ..
    } = &node.kind
    else {
        bail!("Cannot assign a new value to \"{}\".", m.name)
    };
    let value = if node.datatype.is_hard_type() {
        value.convert(&node.datatype)?
    } else {
        value
    };
    if !raw && let Some(setter) = setter {
        accessor(class, *property, *setter, this, vec![value])?;
        return Ok(());
    }
    // The old value may run a script when it goes: release the field first.
    let old = if *is_static {
        class.statics.borrow_mut().insert(&m.name, value)
    } else {
        let obj = this.with_context(|| format!("no instance for variable {}", m.name))?;
        obj.fields.borrow_mut().insert(&m.name, value)
    };
    drop(old);
    Ok(())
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
        anyhow!(
            "Invalid access to property or key '{name}' on a base object of type '{}'.",
            base.kind().name()
        )
    };
    match base {
        Value::Math(t, c) if let Some(v) = ops::get_part(*t, c, name) => return Ok(v),
        Value::Dict(d) => {
            if let Some(v) = d.get(&text(name)) {
                return Ok(v);
            }
        }
        Value::Object(obj) => {
            ensure!(
                !obj.freed.get(),
                "Invalid access to property or key '{name}' on a previously freed instance."
            );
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
            ensure!(name == "new", missing());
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
            ensure!(name == "new" || is_method, missing());
            return Ok(Value::Callable(
                Callable::Method(base.clone(), name.into()).into(),
            ));
        }
        _ => {}
    }
    ensure!(
        engine()
            .builtins
            .get(base.kind().name())
            .is_some_and(|b| b.methods.contains_key(name)),
        missing()
    );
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
    match base {
        Value::Math(t, c) => return ops::set_part(*t, c, name, value).map(Some),
        Value::Dict(d) => d.set(text(name), value)?,
        Value::Object(obj) => {
            ensure!(!obj.freed.get(), "the object was freed");
            match obj.class.as_ref().and_then(|c| c.find(name)) {
                Some((class, m)) => write_variable(&class, m, Some(obj), false, value)?,
                None => ensure!(
                    obj.set_native_property(name, value)?,
                    "Invalid assignment of property or key '{name}' on a base object of type '{}'.",
                    obj.native
                ),
            }
        }
        Value::Class(class) => {
            let (class, m) = class
                .find(name)
                .with_context(|| format!("no static variable {name}"))?;
            write_variable(&class, m, None, false, value)?;
        }
        _ => bail!(
            "can't write {name} on a base of type '{}'",
            base.kind().name()
        ),
    }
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
}

/// Where an assignment writes.
enum Place {
    Local(usize),
    Variable(Rc<Class>, &'static Member),
    Native(&'static str),
    Member(Value, String, Option<Box<Place>>),
    Index(Value, Value, Option<Box<Place>>),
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

    fn run(mut self, function: NodeId, args: Vec<Value>) -> Result<Value> {
        let f = self.script.tree.function(function);
        if self.function.starts_with('@') {
            self.raw = self
                .function
                .strip_prefix('@')
                .and_then(|n| n.rsplit_once('_'))
                .map(|(variable, _)| variable);
        } else {
            self.raw = self.class.accessed_by(self.function);
        }
        let given = args.len();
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
                (None, Some(default)) => self.eval(default)?,
                (None, None) => bail!(
                    "Invalid call to function '{}'. Expected {} arguments, found {given}.",
                    self.function,
                    f.parameters.len()
                ),
            };
            let value = value.convert(self.datatype(*p))?;
            self.locals.push((self.name(a.identifier)?, value));
        }
        let rest: Vec<_> = args.collect();
        if let Some(p) = f.rest_parameter {
            let Kind::Parameter(a) = self.kind(p) else {
                bail!("expected a rest parameter")
            };
            self.locals.push((self.name(a.identifier)?, array(rest)));
        } else {
            ensure!(
                rest.is_empty(),
                "Invalid call to function '{}'. Expected {} arguments, found {given}.",
                self.function,
                f.parameters.len()
            );
        }
        let body = f
            .body
            .with_context(|| format!("abstract function {}", self.function))?;
        let value = match self.suite(body)? {
            Flow::Return(value) => value,
            _ => Value::Nil,
        };
        let ty = self.datatype(function);
        if !ty.is_hard_type() {
            return Ok(value);
        }
        if ty.kind == TypeKind::Builtin && ty.builtin_type == T::Nil {
            // `return f()` in a void function only calls it.
            return Ok(Value::Nil);
        }
        value.convert(ty)
    }

    fn suite(&mut self, id: NodeId) -> Result<Flow> {
        let Kind::Suite(suite) = self.kind(id) else {
            bail!("expected a block")
        };
        let scope = self.locals.len();
        let mut flow = Flow::Next;
        for stmt in &suite.statements {
            flow = self.statement(*stmt).map_err(|e| {
                if e.is::<Located>() {
                    return e;
                }
                let line = self.script.tree[*stmt].start_line;
                let at = format!("{}:{line}", self.script.script_path);
                let message = format!("{at}: {e:#}");
                e.context(Located(message))
            })?;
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
                    Some(init) => self.eval(init)?.convert(ty)?,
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
                let list = self.eval(list.context("missing list")?)?;
                let body = loop_body.context("missing loop body")?;
                return self.iterate(name, ty, &list, body);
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
            Kind::Return { value, .. } => {
                let value = match value {
                    Some(v) => self.eval(*v)?,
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
                    bail!("Assertion failed. {message}");
                }
            }
            _ => {
                self.eval(id)?;
            }
        }
        Ok(Flow::Next)
    }

    fn iterate(
        &mut self,
        name: &'static str,
        ty: Option<&DataType>,
        list: &Value,
        body: NodeId,
    ) -> Result<Flow> {
        let scope = self.locals.len();
        let step = |frame: &mut Self, value: Value| -> Result<Option<Flow>> {
            let value = match ty {
                Some(ty) => value.convert(ty)?,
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
            Value::Object(_) => {
                let state = array(vec![Value::Nil]);
                let mut more = call_method(list, "_iter_init", vec![state.clone()])?;
                while more.truthy() {
                    let current = ops::index(&state, &Value::Int(0))?;
                    let value = call_method(list, "_iter_get", vec![current])?;
                    if let Some(flow) = step(self, value)? {
                        return Ok(flow);
                    }
                    more = call_method(list, "_iter_next", vec![state.clone()])?;
                }
            }
            _ => bail!(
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
            Kind::Array { elements } => {
                let items = elements
                    .iter()
                    .map(|e| self.eval(*e))
                    .collect::<Result<_>>()?;
                self.literal_type(id, array(items))?
            }
            Kind::Dictionary {
                elements,
                lua_style,
            } => {
                let dict = Dict::default();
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
                    dict.set(key, value)?;
                }
                self.literal_type(id, Value::Dict(dict.into()))?
            }
            Kind::UnaryOp { operation, operand } => {
                let v = self.eval(operand.context("missing operand")?)?;
                match operation {
                    UnaryOp::Positive => v,
                    UnaryOp::Negative => ops::negate(&v)?,
                    UnaryOp::Complement => match v {
                        Value::Int(i) => Value::Int(!i),
                        _ => bail!("Invalid operand for unary operator '~'."),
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
                ops::binary(*operation, &a, &b)?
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
                let base = self.eval(base_id)?;
                let index = index.context("missing index")?;
                if *is_attribute {
                    // Constants are read from the type: the object can be null.
                    let ty = self.datatype(base_id);
                    if matches!(base, Value::Nil | Value::Empty(T::Object))
                        && ty.kind == TypeKind::Class
                        && let Some((class, m)) = class_of(ty)?.find(self.name(index)?)
                        && let Some(value) = class.constant(m)?
                    {
                        return Ok(value);
                    }
                    get_member(&base, self.name(index)?)?
                } else {
                    let index = self.eval(index)?;
                    ops::index(&base, &index)?
                }
            }
            Kind::Call { .. } => self.call(id)?,
            Kind::Assignment {
                operation,
                assignee,
                assigned_value,
                ..
            } => {
                let assignee = assignee.context("missing target")?;
                let value = assigned_value.context("missing value")?;
                let ty = self.datatype(assignee);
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
                    ops::binary(compound(*operation), &old, &value)?
                };
                let value = if ty.is_hard_type() {
                    value.convert(ty)?
                } else {
                    value
                };
                self.write(place, value)?;
                Value::Nil
            }
            Kind::Cast { operand, .. } => {
                let v = self.eval(operand.context("missing operand")?)?;
                let ty = self.datatype(id);
                ensure!(!ty.unknown && ty.is_set(), "cast to an unresolved type");
                match ty.kind {
                    TypeKind::Builtin if !v.is(ty)? => match ty.builtin_type {
                        T::Array | T::Dictionary => v.convert(ty)?,
                        t => ops::construct(t, vec![v])?,
                    },
                    TypeKind::Enum => v.cast(T::Int)?,
                    TypeKind::Native | TypeKind::Script | TypeKind::Class => {
                        if v.is(ty)? {
                            v
                        } else {
                            Value::Nil
                        }
                    }
                    _ => v,
                }
            }
            Kind::TypeTest { operand, test_type } => {
                let v = self.eval(operand.context("missing operand")?)?;
                let ty = self.datatype(test_type.context("missing type")?);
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
                this.node(full_path)?
                    .map(Value::Object)
                    .with_context(|| format!("Node not found: \"{full_path}\""))?
            }
            Kind::Await { to_await } => {
                let v = self.eval(to_await.context("missing operand")?)?;
                let signal = match &v {
                    Value::Signal(..) => v,
                    Value::Object(o) if o.task.borrow().strong_count() > 0 => {
                        Value::Signal(o.clone(), "completed".into())
                    }
                    _ => return Ok(v),
                };
                // A suspended call does not keep its object alive.
                let this = self.this.take().map(|this| this.downgrade());
                let value = wait(signal)?;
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

    /// An array or dictionary literal takes the type the analyzer gave it.
    fn literal_type(&self, id: NodeId, value: Value) -> Result<Value> {
        let ty = self.datatype(id);
        if ty.container_element_types.iter().any(typed) {
            value.convert(ty)
        } else {
            Ok(value)
        }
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
        if engine().classes.contains_key(name) || engine().singletons.contains(name) {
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

    fn call(&mut self, id: NodeId) -> Result<Value> {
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
        // `a.b()` reads `a` first, then the arguments.
        let receiver = match callee.map(|c| self.kind(c)) {
            Some(Kind::Subscript {
                base: Some(base),
                is_attribute: true,
                ..
            }) => Some(self.eval(*base)?),
            Some(Kind::Identifier { .. }) | None => None,
            Some(other) => bail!("calling {} is unsupported", node_name(other)),
        };
        let args = arguments
            .iter()
            .map(|a| self.eval(*a))
            .collect::<Result<Vec<_>>>()?;
        let name = function_name.as_str();
        if *is_super {
            return self.call_super(name, args);
        }
        if let Some(receiver) = receiver {
            return call_method(&receiver, name, args);
        }
        if let Some((class, m)) = self.class.find(name)
            && m.kind == MemberKind::Function
        {
            return match &self.this {
                Some(this) => call_method(&Value::Object(this.clone()), name, args),
                None => call_function(&class, m.node, None, args, &[]),
            };
        }
        if let Some(t) = T::from_name(name) {
            return ops::construct(t, args);
        }
        if builtins::is_gdscript_utility(name) || engine().utility_functions.contains_key(name) {
            return builtins::utility_from(&self.script.script_path, name, args);
        }
        if let Some(this) = &self.this
            && let Some(v) = this.call_native(name, &args)?
        {
            return Ok(v);
        }
        if name == "new" {
            return instantiate(&self.class, args);
        }
        for class in self.class.scopes() {
            if class.own_function(name).is_some() {
                return call_method(&Value::Class(class), name, args);
            }
        }
        bail!("Function \"{name}()\" not found in base self.")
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
        this.context("no instance")?
            .call_native(name, &args)?
            .with_context(|| format!("Function \"{name}()\" not found in the base class."))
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
                    Place::Index(base, self.eval(index)?, back)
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
            Place::Index(base, index, _) => ops::index(base, index),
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
                return write_variable(&class, m, self.this.as_ref(), raw, value);
            }
            Place::Native(name) => {
                let this = self.this.as_ref().context("no instance")?;
                ensure!(
                    this.set_native_property(name, value)?,
                    "can't assign to {name}"
                );
                return Ok(());
            }
            Place::Member(base, name, back) => (set_member(&base, &name, value)?, back),
            Place::Index(base, index, back) => (ops::set_index(&base, &index, value)?, back),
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
        Variant::NodePath(s) => Value::Path(s.as_str().into()),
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
                // A script error already says everything.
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
/// analyzer reports, then what the script prints.
pub fn test(root: &Path, path: &str) -> Result<()> {
    let (root, path) = (root.to_owned(), path.to_owned());
    start(move || {
        system::open(&root, vec![])?;
        let report = set_project(Project::open(&root))
            .check_like_godot_tests(&path)
            .with_context(|| format!("can't read {path}"))?;
        print!("{report}");
        ensure!(report.starts_with("GDTEST_OK"), "the analysis failed");
        let Value::Class(class) = load(&path)? else {
            bail!("expected a script")
        };
        let object = instantiate(&class, vec![])?;
        call_method(&object, "test", vec![])?;
        flush()?;
        Ok(0)
    })
}
