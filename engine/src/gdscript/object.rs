//! Objects: script instances and the few engine members the runtime has.
use super::{
    cache::{self, Place},
    container::Packed,
    extension::{self, Extended},
    faults::{self, CallFaultKind, Fault, failed, refused, report},
    ops,
    resource::{self, Scene},
    settings, singletons,
    state::State,
    system,
    tree::{self, NodeData, PREDELETE, Timer, Tree},
    typing,
    value::{Arr, Callable, Key, Value, packed_ints, text},
    vm::{self, Class, Task},
};
use crate::{navigation::Graph, udp::Peer};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{
    engine::Method,
    types::{DataType, TypeSource, VariantType as T},
};
use indexmap::IndexMap;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    ops::Deref,
    rc::{Rc, Weak},
};

const ONE_SHOT: i64 = 4;
const DEFERRED: i64 = 1;
const REFERENCE_COUNTED: i64 = 8;

/// What the engine keeps in an object of one of its classes.
pub enum Native {
    Plain,
    Singleton,
    Node(Box<NodeData>),
    Tree(Box<Tree>),
    Timer(Timer),
    /// What a PackedScene holds.
    Scene(RefCell<Rc<Scene>>),
    Shader(i64),
    /// A WAV file.
    Sound(Vec<u8>),
    Graph(RefCell<Graph>),
    /// What a PackedDataContainer packed, or a part of it.
    Packed(RefCell<Option<Rc<Packed>>>),
    Peer(RefCell<Peer>),
    File(system::OpenFile),
    /// What an extension knows by an address, and the engine without an object.
    Proxy(Value),
    /// A key pressed for an action.
    Key(Rc<str>),
}

/// The engine class of an object, or the one an extension made of it.
pub struct ClassName(Cell<&'static str>);
impl Deref for ClassName {
    type Target = str;
    fn deref(&self) -> &str {
        self.0.get()
    }
}
impl std::fmt::Display for ClassName {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self)
    }
}
impl ClassName {
    pub fn get(&self) -> &'static str {
        self.0.get()
    }
    pub fn set(&self, name: &'static str) {
        self.0.set(name);
    }
}

/// The script of an object, which it gets once.
pub struct Script(OnceCell<Rc<Class>>);
impl Script {
    pub fn as_ref(&self) -> Option<&Rc<Class>> {
        self.0.get()
    }
    pub fn is_some(&self) -> bool {
        self.as_ref().is_some()
    }
    pub fn is_none(&self) -> bool {
        self.as_ref().is_none()
    }
    /// Gives a script to an object that has none.
    pub fn attach(&self, class: &Rc<Class>) -> Result<()> {
        let attached = self.0.set(class.clone());
        attached.map_err(|_| anyhow::anyhow!("replacing the script of an object is unsupported"))
    }
}

pub struct Object {
    pub id: u64,
    pub native: ClassName,
    pub class: Script,
    pub fields: RefCell<IndexMap<&'static str, Value>>,
    /// Engine properties written so far.
    props: RefCell<IndexMap<Rc<str>, Value>>,
    meta: RefCell<IndexMap<Rc<str>, Value>>,
    /// Where a resource is.
    pub place: RefCell<Place>,
    pub freed: Cell<bool>,
    pub dying: Cell<bool>,
    pub queued: Cell<bool>,
    pub ready: Cell<bool>,
    /// How many calls and signals of this object are running.
    locks: Cell<usize>,
    connections: RefCell<Vec<(Rc<str>, Value, i64)>>,
    pub native_data: Native,
    /// The calls of this object's functions that wait for a signal.
    waiting: RefCell<Vec<Weak<Task>>>,
    /// The coroutine a GDScriptFunctionState stands for, and its result.
    pub task: RefCell<Weak<Task>>,
    /// What a WeakRef points to.
    target: RefCell<Weak<Object>>,
    /// What a GDScript object compiled.
    compiled: RefCell<Option<Rc<Class>>>,
    /// What extensions attached to it.
    pub extended: Extended,
}

/// A reference to an object. Dropping the last one to a RefCounted object
/// sends it NOTIFICATION_PREDELETE.
pub struct Obj(Rc<Object>);

/// A reference that does not keep its object alive.
pub struct WeakObj(Weak<Object>);

/// Keeps an object from being freed by `free()`.
pub struct Lock(Weak<Object>);
impl Drop for Lock {
    fn drop(&mut self) {
        // Looks at the object without a reference, which would drop.
        if self.0.strong_count() > 0 {
            let object = unsafe { &*self.0.as_ptr() };
            object.locks.set(object.locks.get() - 1);
        }
    }
}

impl WeakObj {
    pub fn upgrade(&self) -> Option<Obj> {
        self.0.upgrade().map(Obj)
    }
}

impl Deref for Obj {
    type Target = Object;
    fn deref(&self) -> &Object {
        &self.0
    }
}

impl Clone for Obj {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl Drop for Obj {
    fn drop(&mut self) {
        if Rc::strong_count(&self.0) == 1
            && (self.class.is_some() || !self.extended.is_empty())
            && !self.dying.replace(true)
            && self.is_refcounted()
        {
            if let Err(e) = self.notify(PREDELETE, true) {
                vm::record_error(e);
            }
            self.forget_waiting();
            self.leave_extension();
        }
        if Rc::strong_count(&self.0) == 1 {
            self.unidentify();
        }
    }
}

/// `Callable::get_base_comparator`: an object connects a signal to a method
/// once, whatever arguments are bound to it.
fn slot(callable: &Value) -> Key {
    if let Value::Callable(c) = callable
        && let Callable::Bind(inner, _) | Callable::Unbind(inner, _) = &**c
    {
        return slot(inner);
    }
    callable.key()
}

/// For extensions, an object is its address.
impl Obj {
    pub fn address(&self) -> *const Object {
        Rc::as_ptr(&self.0)
    }
    /// A new reference to the object at this address.
    ///
    /// # Safety
    /// There has to be one.
    pub unsafe fn at(address: *const Object) -> Self {
        unsafe {
            Rc::increment_strong_count(address);
            Self(Rc::from_raw(address))
        }
    }
    /// The address of the object, with this reference to it.
    pub fn into_raw(self) -> *const Object {
        let address = self.address();
        std::mem::forget(self);
        address
    }
    /// The reference that `into_raw` gave.
    ///
    /// # Safety
    /// It can only be taken once.
    pub unsafe fn from_raw(address: *const Object) -> Self {
        Self(unsafe { Rc::from_raw(address) })
    }
    pub fn references(&self) -> usize {
        Rc::strong_count(&self.0)
    }
}

impl Obj {
    pub fn new(native: &str, class: Option<Rc<Class>>) -> Self {
        let data = match native {
            "AStar3D" => Native::Graph(Default::default()),
            "PackedScene" => Native::Scene(Default::default()),
            "PackedDataContainer" => Native::Packed(Default::default()),
            "PacketPeerUDP" => Native::Peer(Default::default()),
            _ if vm::inherits(native, "Node") => Native::Node(NodeData::new(native).into()),
            _ => Native::Plain,
        };
        Self::with(native, class, data)
    }

    pub fn with(native: &str, class: Option<Rc<Class>>, data: Native) -> Self {
        Self(Rc::new(Object {
            id: vm::next_id(),
            native: ClassName(Cell::new(extension::immortal(native))),
            class: Script(class.map_or_else(OnceCell::new, OnceCell::from)),
            fields: Default::default(),
            props: Default::default(),
            meta: Default::default(),
            place: Default::default(),
            freed: Cell::new(false),
            dying: Cell::new(false),
            queued: Cell::new(false),
            ready: Cell::new(false),
            locks: Default::default(),
            connections: Default::default(),
            native_data: data,
            waiting: Default::default(),
            task: Default::default(),
            target: Default::default(),
            compiled: Default::default(),
            extended: Default::default(),
        }))
    }

    pub fn downgrade(&self) -> WeakObj {
        WeakObj(Rc::downgrade(&self.0))
    }
    /// A new WeakRef to this object.
    pub fn weakref(&self) -> Self {
        let reference = Self::new("WeakRef", None);
        *reference.target.borrow_mut() = Rc::downgrade(&self.0);
        reference
    }

    pub fn lock(&self) -> Lock {
        self.locks.set(self.locks.get() + 1);
        Lock(Rc::downgrade(&self.0))
    }

    pub fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
    pub fn is_native(&self, class: &str) -> bool {
        vm::inherits(&self.native, class)
    }
    fn is_refcounted(&self) -> bool {
        self.is_native("RefCounted")
    }
    pub fn class_name(&self) -> &str {
        &self.native
    }

    /// Sends a notification to the script, from the base class down, or the
    /// other way when `reversed`.
    pub fn notify(&self, what: i64, reversed: bool) -> Result<()> {
        if !reversed {
            self.notify_extension(what, false);
        }
        self.notify_script(what, reversed)?;
        if reversed {
            self.notify_extension(what, true);
        }
        match self.extended.is_empty() {
            true => Ok(()),
            false => vm::take_error(),
        }
    }
    /// Each class of the chain that defines _notification gets the call.
    fn notify_script(&self, what: i64, reversed: bool) -> Result<()> {
        let Some(class) = self.class.as_ref() else {
            return Ok(());
        };
        let chain = class.chain();
        let order: Vec<_> = if reversed {
            chain
        } else {
            chain.into_iter().rev().collect()
        };
        for class in order {
            if let Some(f) = class.own_function("_notification") {
                vm::call_function(&class, f, Some(self.clone()), vec![Value::Int(what)], &[])?;
            }
        }
        Ok(())
    }

    pub fn show(&self) -> Result<String> {
        if self.freed.get() {
            return Ok("<Freed Object>".into());
        }
        if self.script_function("_to_string") {
            return Ok(
                vm::call_method(&Value::Object(self.clone()), "_to_string", vec![])?
                    .to_text()?
                    .to_string(),
            );
        }
        if let Some(text) = self.extension_text() {
            return Ok(text.to_string());
        }
        let id = self.show_id();
        let name = match &self.native_data {
            Native::Node(_) => self.node_name(),
            _ => "".into(),
        };
        let colon = if name.is_empty() { "" } else { ":" };
        Ok(format!("{name}{colon}<{}#{id}>", self.native))
    }

    pub fn show_id(&self) -> i64 {
        // RefCounted identifiers have their highest bit set.
        if self.is_refcounted() {
            self.id as i64 | i64::MIN
        } else {
            self.id as i64
        }
    }

    pub fn script_function(&self, name: &str) -> bool {
        self.class.as_ref().is_some_and(|c| c.has_function(name))
    }

    /// Lets go of what a freed object held.
    pub fn release(&self) {
        self.forget_waiting();
        drop(self.connections.take());
        // Fields can hold the last references to other objects.
        drop(self.fields.take());
        self.leave_extension();
    }

    pub fn wait(&self, task: &Rc<Task>) {
        let mut waiting = self.waiting.borrow_mut();
        waiting.retain(|t| t.strong_count() > 0);
        waiting.push(Rc::downgrade(task));
    }
    /// The calls that wait for a signal go with their object.
    fn forget_waiting(&self) {
        for task in self.waiting.take() {
            if let Some(task) = task.upgrade() {
                task.cancel();
            }
        }
    }

    pub fn metadata(&self) -> Vec<(Rc<str>, Value)> {
        let meta = self.meta.borrow();
        meta.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }
    /// `Object::set_meta`. Null takes the value away.
    pub fn set_meta(&self, name: &str, value: Value) -> Result<()> {
        let known = self.meta.borrow().contains_key(name);
        let changed = match value {
            Value::Nil => {
                self.meta.borrow_mut().shift_remove(name);
                known
            }
            value => {
                let mut chars = name.chars();
                let starts = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_');
                if !known && !(starts && chars.all(|c| c.is_alphanumeric() || c == '_')) {
                    let why = format!("Invalid metadata identifier: '{name}'.");
                    return failed("!p_name.string().is_valid_unicode_identifier()", &why);
                }
                let old = self.meta.borrow_mut().insert(name.into(), value);
                drop(old);
                !known
            }
        };
        match changed && !name.starts_with('_') {
            true => self.emit("property_list_changed", vec![]),
            false => Ok(()),
        }
    }

    /// An engine property written so far.
    pub fn kept_property(&self, name: &str) -> Option<Value> {
        self.props.borrow().get(name).cloned()
    }
    pub fn keep_property(&self, name: &str, value: Value) {
        self.props.borrow_mut().insert(name.into(), value);
    }

    /// An engine property. One never written has to be known here: its
    /// default can't be guessed from its type.
    pub fn native_property(&self, name: &str) -> Result<Option<Value>> {
        if let Some(name) = name.strip_prefix("metadata/") {
            return Ok(self.meta.borrow().get(name).cloned());
        }
        if name == "script" {
            return Ok(Some(match self.class.as_ref() {
                Some(class) => Value::Class(class.clone()),
                None => Value::Nil,
            }));
        }
        if &*self.native == "ProjectSettings" {
            return settings::property(name);
        }
        if let Some(value) = self.extension_get(name) {
            return Ok(Some(value));
        }
        if let Some(value) = self.exposed_property(name)? {
            return Ok(Some(value));
        }
        let Some((ty, _)) = vm::native_member(&self.native, |c| c.property(name).cloned()) else {
            return Ok(None);
        };
        match &self.native_data {
            Native::Node(_) => {
                return self
                    .node_property(name)?
                    .with_context(|| format!("{}.{name} is unsupported", self.native))
                    .map(Some);
            }
            Native::Tree(_) => {
                return self
                    .tree_property(name)
                    .with_context(|| format!("{}.{name} is unsupported", self.native))
                    .map(Some);
            }
            Native::Singleton => {
                return singletons::property(&self.native, name)?
                    .with_context(|| format!("{}.{name} is unsupported", self.native))
                    .map(Some);
            }
            Native::Timer(timer) if name == "time_left" => {
                return Ok(Some(Value::Float(timer.left.get())));
            }
            Native::Scene(scene) if name == "_bundled" => {
                return scene.borrow().state.bundle().map(Some);
            }
            _ => {}
        }
        match name {
            "resource_path" => return Ok(Some(Value::Str(self.resource_path()))),
            "resource_scene_unique_id" => return Ok(Some(Value::Str(self.unique_id()))),
            _ => {}
        }
        if let Some(v) = self.props.borrow().get(name) {
            return Ok(Some(v.clone()));
        }
        Ok(Some(match name {
            "resource_name" => match ty.as_str() {
                "StringName" => Value::Name("".into()),
                _ => text(""),
            },
            "source_code" => text(""),
            "resource_local_to_scene" => Value::Bool(false),
            _ if matches!(
                &*self.native,
                "PhysicsDirectBodyState2DExtension" | "PhysicsDirectBodyState3DExtension"
            ) =>
            {
                thread_local! {
                    static TOLD: RefCell<HashSet<String>> = RefCell::default();
                }
                // Godot says it once for each method.
                let method = format!("{}::_get_{name}", self.native);
                if TOLD.with(|told| told.borrow_mut().insert(method.clone())) {
                    let why = format!(
                        "Required virtual method {method} must be overridden before calling."
                    );
                    report(&why, "");
                }
                ops::default(typing::engine_type(&ty).0)
            }
            // What a file could set and didn't.
            _ if self.is_native("Resource")
                && match self.native_data {
                    Native::Plain => true,
                    Native::Sound(_) => self.kept_property("data").is_some(),
                    _ => false,
                }
                && let Some(default) = super::classdb::default_of(&self.native, name)? =>
            {
                default
            }
            _ => bail!("default of {}.{name} is unsupported", self.native),
        }))
    }

    pub fn is_readonly(&self, name: &str) -> bool {
        vm::native_member(&self.native, |c| c.property(name).map(|p| p.1)).unwrap_or(false)
    }

    /// Writes an engine property. Tells whether there is one that takes the
    /// value.
    pub fn set_native_property(&self, name: &str, value: Value) -> Result<bool> {
        if let Some(name) = name.strip_prefix("metadata/") {
            return self.set_meta(name, value).map(|()| true);
        }
        if &*self.native == "ProjectSettings" && name != "script" {
            return settings::set_property(name, value).map(|()| true);
        }
        if self.extension_set(name, &value) {
            return Ok(true);
        }
        let Some((ty, readonly)) = vm::native_member(&self.native, |c| c.property(name).cloned())
        else {
            return Ok(false);
        };
        if readonly {
            return Ok(false);
        }
        if !typing::fits_engine(&ty, &value) {
            let forced = typing::forced_to_engine(&ty, &value)?;
            return self.set_native_property(name, forced).map(|_| false);
        }
        if typing::engine_type(&ty).0 != T::Nil && self.set_exposed_property(name, &value)? {
            return Ok(true);
        }
        let value = value.cast(typing::engine_type(&ty).0)?;
        let handled = match &self.native_data {
            Native::Node(_) => self.set_node_property(name, &value)?,
            Native::Tree(_) => self.set_tree_property(name, &value)?,
            Native::Singleton => singletons::set_property(&self.native, name, &value)?,
            Native::Scene(scene) if name == "_bundled" => {
                let state = State::read(&value)?;
                *scene.borrow_mut() = Rc::new(Scene::new(state)?);
                true
            }
            _ => match name {
                "resource_path" => {
                    self.set_path(&value.to_text()?, false);
                    true
                }
                "resource_scene_unique_id" => {
                    self.set_unique_id(&value.to_text()?)?;
                    true
                }
                "resource_name" | "resource_local_to_scene" | "source_code" => {
                    self.keep_property(name, value);
                    true
                }
                _ => false,
            },
        };
        ensure!(handled, "{}.{name} is unsupported", self.native);
        Ok(true)
    }

    pub fn has_signal(&self, name: &str) -> bool {
        self.class.as_ref().is_some_and(|c| c.has_signal(name))
            || (&*self.native == "GDScriptFunctionState" && name == "completed")
            || vm::native_member(&self.native, |c| c.has_signal(name).then_some(())).is_some()
    }

    pub fn connect(&self, signal: &str, callable: Value, flags: i64) -> Result<Value> {
        let refuse = |condition: &str, why: &str| {
            let code =
                format!("Condition \"{condition}\" is true. Returning: ERR_INVALID_PARAMETER");
            refused(Value::Int(31), &code, why)
        };
        if !self.has_signal(signal) {
            return refuse(
                "!signal_is_valid",
                &format!(
                    "In Object of type '{}': Attempt to connect nonexistent signal '{signal}' to \
                     callable '{}'.",
                    self.described(),
                    callable.target()
                ),
            );
        }
        if matches!(callable, Value::Empty(_)) {
            return refuse(
                "p_callable.is_null()",
                &format!("Cannot connect to '{signal}': the provided callable is null."),
            );
        }
        if flags & REFERENCE_COUNTED == 0 && self.is_connected(signal, &callable) {
            return refused(
                Value::Int(31),
                &format!(
                    "Signal '{signal}' is already connected to given callable '{}' in that object.",
                    callable.target()
                ),
                "",
            );
        }
        self.connections
            .borrow_mut()
            .push((signal.into(), callable, flags));
        Ok(Value::Int(0))
    }

    pub fn disconnect(&self, signal: &str, callable: &Value) -> Result<()> {
        let key = slot(callable);
        let mut connections = self.connections.borrow_mut();
        let at = connections
            .iter()
            .position(|(name, c, _)| &**name == signal && slot(c) == key);
        let Some(at) = at else {
            drop(connections);
            return failed(
                "!s->slot_map.has(*p_callable.get_base_comparator())",
                &format!(
                    "Attempt to disconnect a nonexistent connection from '{}'. Signal: '{signal}', \
                     callable: '{}'.",
                    self.show()?,
                    callable.target()
                ),
            );
        };
        let gone = connections.remove(at);
        drop(connections);
        drop(gone);
        Ok(())
    }

    pub fn is_connected(&self, signal: &str, callable: &Value) -> bool {
        let key = slot(callable);
        self.connections
            .borrow()
            .iter()
            .any(|(name, c, _)| &**name == signal && slot(c) == key)
    }
    pub fn connections(&self) -> Vec<(Rc<str>, Value, i64)> {
        self.connections.borrow().clone()
    }
    pub fn has_connections(&self, signal: &str) -> bool {
        self.connections.borrow().iter().any(|c| &*c.0 == signal)
    }

    pub fn emit(&self, signal: &str, args: Vec<Value>) -> Result<()> {
        let _lock = self.lock();
        let snapshot: Vec<_> = self
            .connections
            .borrow()
            .iter()
            .filter(|(name, ..)| &**name == signal)
            .map(|(_, c, flags)| (c.clone(), *flags))
            .collect();
        // One-shot connections go first, so that a handler can emit again.
        self.connections
            .borrow_mut()
            .retain(|(name, _, flags)| &**name != signal || flags & ONE_SHOT == 0);
        for (callable, flags) in snapshot {
            if !callable.is_alive() {
                continue;
            }
            if flags & DEFERRED != 0 {
                vm::defer(callable, args.clone());
            } else {
                let result = vm::call_value(&callable, args.clone());
                faults::or_call_fault(result, |fault| {
                    let why = fault.of_callable(&callable);
                    report(
                        &format!("Error calling from signal '{signal}' to callable: {why}."),
                        "",
                    );
                    Value::Nil
                })?;
            }
        }
        Ok(())
    }

    /// The type of this object, as errors write it.
    pub fn described(&self) -> String {
        match self.class.as_ref() {
            _ if self.freed.get() => "previously freed".into(),
            Some(class) => format!("{} ({})", self.native, class.short_name()),
            None => self.native.to_string(),
        }
    }

    /// An engine method. `None` when the class has no such method.
    pub fn call_native(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        if self.task.borrow().strong_count() > 0 && name == "is_valid" {
            return Ok(Some(Value::Bool(true)));
        }
        if let Some((_, bound)) = extension::method(&self.native, name) {
            return self.extended_call(&bound, args).map(Some);
        }
        let known = name == "free"
            || vm::native_member(&self.native, |c| c.has_method(name).then_some(())).is_some();
        if !known {
            return Ok(None);
        }
        if name == "free" && !args.is_empty() {
            return Err(faults::call(CallFaultKind::TooMany(0), args.len()));
        }
        let method = vm::native_method(&self.native, name);
        match method {
            Some(known) => typing::bound(known, args, |args| self.run_native(name, method, args)),
            None => self.run_native(name, method, args),
        }
    }
    fn run_native(
        &self,
        name: &str,
        method: Option<&Method>,
        args: &[Value],
    ) -> Result<Option<Value>> {
        let this = || Value::Object(self.clone());
        let is_resource = self.is_native("Resource");
        let value = match (name, args) {
            ("free", []) => {
                if self.is_refcounted() {
                    report(
                        "Method/function failed. Returning: Variant()",
                        "Can't free a RefCounted object.",
                    );
                    return Err(faults::call(CallFaultKind::NoMethod, 0));
                }
                if self.locks.get() > 1 {
                    report(
                        "Method/function failed. Returning: Variant()",
                        "Object is locked and can't be freed.",
                    );
                    return Err(faults::call(CallFaultKind::NoMethod, 0));
                }
                self.free()?;
                Value::Nil
            }
            ("get_class", []) => text(&*self.native),
            ("get_rid", []) if &*self.native == "Resource" => Value::Empty(T::Rid),
            ("is_queued_for_deletion", []) => Value::Bool(self.queued.get()),
            ("get_ref", []) if self.is_native("WeakRef") => self
                .target
                .borrow()
                .upgrade()
                .map(Obj)
                .filter(|o| !o.freed.get())
                .map_or(Value::Nil, Value::Object),
            ("reload", []) if self.is_native("GDScript") => {
                let source = vm::get_member(&this(), "source_code")?.to_text()?;
                *self.compiled.borrow_mut() = Some(vm::compile(&source)?);
                Value::Int(0)
            }
            ("new", args) if self.is_native("GDScript") => {
                let class = self.compiled.borrow().clone();
                vm::instantiate(&class.context("the script isn't compiled")?, args.to_vec())?
            }
            ("is_class", [class]) => Value::Bool(self.is_native(&class.to_text()?)),
            ("get_instance_id", []) => Value::Int(self.identify()),
            ("get_script", []) => self
                .class
                .as_ref()
                .map_or(Value::Nil, |c| Value::Class(c.clone())),
            ("get", [name]) => match vm::get_member(&this(), &name.to_text()?) {
                Err(e) if e.is::<Fault>() => Value::Nil,
                value => value?,
            },
            ("set", [name, value]) => {
                vm::try_set_member(self, &name.to_text()?, value.clone())?;
                Value::Nil
            }
            ("call", [name, rest @ ..]) => {
                vm::call_method(&this(), &name.to_text()?, rest.to_vec())?
            }
            ("callv", [name, list]) => {
                let name = name.to_text()?;
                let items = list.items().context("expected an Array")?;
                faults::or_call_fault(vm::call_method(&this(), &name, items), |fault| {
                    let callable = Value::Callable(Callable::Method(this(), name.clone()).into());
                    let why = fault.of_callable(&callable);
                    report(
                        "Method/function failed. Returning: Variant()",
                        &format!("Error calling method from 'callv': {why}."),
                    );
                    Value::Nil
                })?
            }
            ("call_deferred", [name, rest @ ..]) => {
                let method = Callable::Method(this(), name.to_text()?);
                vm::defer(Value::Callable(method.into()), rest.to_vec());
                Value::Nil
            }
            ("has_method", [name]) => {
                let name = name.to_text()?;
                Value::Bool(
                    self.script_function(&name)
                        || vm::native_member(&self.native, |c| c.has_method(&name).then_some(()))
                            .is_some(),
                )
            }
            ("has_signal", [name]) => Value::Bool(self.has_signal(&name.to_text()?)),
            ("connect", [signal, callable]) => {
                self.connect(&signal.to_text()?, callable.clone(), 0)?
            }
            ("connect", [signal, callable, flags]) => {
                self.connect(&signal.to_text()?, callable.clone(), flags.to_int()?)?
            }
            ("disconnect", [signal, callable]) => {
                self.disconnect(&signal.to_text()?, callable)?;
                Value::Nil
            }
            ("is_connected", [signal, callable]) => {
                Value::Bool(self.is_connected(&signal.to_text()?, callable))
            }
            ("emit_signal", [signal, rest @ ..]) => {
                let signal = signal.to_text()?;
                if self.has_signal(&signal) {
                    self.emit(&signal, rest.to_vec())?;
                    Value::Int(0)
                } else {
                    Value::Int(2)
                }
            }
            ("notify_property_list_changed", []) => {
                self.emit("property_list_changed", vec![])?;
                Value::Nil
            }
            ("to_string", []) => text(self.show()?),
            ("set_meta", [name, value]) => {
                self.set_meta(&name.to_text()?, value.clone())?;
                Value::Nil
            }
            ("get_meta", [name, rest @ ..]) => {
                let found = self.meta.borrow().get(&*name.to_text()?).cloned();
                match found.or_else(|| rest.first().filter(|v| v.kind() != T::Nil).cloned()) {
                    Some(v) => v,
                    None => refused(
                        Value::Nil,
                        "Method/function failed. Returning: Variant()",
                        &format!(
                            "The object does not have any 'meta' values with the key '{}'.",
                            name.to_text()?
                        ),
                    )?,
                }
            }
            ("get_meta_list", []) => {
                let names = self
                    .metadata()
                    .into_iter()
                    .map(|(name, _)| Value::Name(name));
                let element = DataType::builtin(T::StringName, TypeSource::AnnotatedExplicit);
                Value::Array(Rc::new(Arr {
                    items: names.collect::<Vec<_>>().into(),
                    ty: Some(element.into()),
                    ..Default::default()
                }))
            }
            ("has_meta", [name]) => Value::Bool(self.meta.borrow().contains_key(&*name.to_text()?)),
            ("remove_meta", [name]) => {
                self.set_meta(&name.to_text()?, Value::Nil)?;
                Value::Nil
            }
            ("notification", [what, ..]) => {
                match args.get(1).is_some_and(Value::truthy) {
                    true => self.notify(what.to_int()?, true)?,
                    false => self.user_notification(what.to_int()?)?,
                }
                Value::Nil
            }
            // The receiver's own reference is not one a script holds.
            ("get_reference_count", []) => {
                Value::Int((Rc::strong_count(&self.0) as i64 - 1).max(1))
            }
            ("duplicate", rest) if is_resource && rest.iter().all(|v| !v.truthy()) => {
                self.copy(false)?
            }
            ("duplicate_deep", []) if is_resource => self.copy(true)?,
            (_, []) if let Some(listed) = self.listed(name)? => listed,
            (_, args) => match self.call_class(name, args)? {
                Some(value) => value,
                None => bail!("{}.{name}() is unsupported", self.native),
            },
        };
        match method {
            Some(method) => typing::engine_result(method, value).map(Some),
            None => Ok(Some(value)),
        }
    }

    /// The methods of the classes that keep something of their own.
    fn call_class(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let done = Ok(Some(Value::Nil));
        Ok(Some(match (&self.native_data, name, args) {
            (Native::Node(_), ..) => return self.call_node(name, args),
            (Native::Tree(_), ..) => return self.call_tree(name, args),
            (Native::Singleton, ..) => match singletons::call(&self.native, name, args)? {
                Some(value) => value,
                None => return tree::property_method(self, name, args),
            },
            (Native::Scene(_), "instantiate", []) => {
                resource::instantiate(self)?.map_or(Value::Empty(T::Object), Value::Object)
            }
            (Native::Scene(scene), "can_instantiate", []) => {
                Value::Bool(!scene.borrow().is_empty())
            }
            (Native::Scene(scene), "pack", [root]) => {
                let (packed, error) = super::pack::pack(root)?;
                // What it held is gone, even then.
                *scene.borrow_mut() = Rc::new(packed);
                Value::Int(error)
            }
            _ if self.is_native("Resource")
                && let Some(value) = self.call_resource(name, args)? =>
            {
                value
            }
            (Native::Shader(mode), "get_mode", []) => Value::Int(*mode),
            (Native::Graph(graph), "add_point", [id, position]) => {
                let position = super::space::to_vector3(position)?;
                graph.borrow_mut().add(id.to_int()?, position)?;
                return done;
            }
            (Native::Graph(graph), "connect_points", [a, b, rest @ ..]) if rest.len() <= 1 => {
                let both = rest.first().is_none_or(Value::truthy);
                graph.borrow_mut().connect(a.to_int()?, b.to_int()?, both)?;
                return done;
            }
            (Native::Graph(graph), "get_id_path", [a, b]) => packed_ints(
                T::PackedInt64Array,
                graph.borrow().path(a.to_int()?, b.to_int()?)?,
            ),
            (Native::Packed(held), "pack", [value]) => {
                if !matches!(value, Value::Array(_) | Value::Dict(_)) {
                    return refused(
                        Some(Value::Int(30)),
                        "Condition \"p_data.get_type() != Variant::ARRAY && p_data.get_type() != \
                         Variant::DICTIONARY\" is true. Returning: ERR_INVALID_DATA",
                        "PackedDataContainer can pack only Array and Dictionary type.",
                    );
                }
                held.replace(Some(Packed::new(value, 0)?.into()));
                Value::Int(0)
            }
            (Native::Packed(_), "size", []) => {
                Value::Int(self.packed()?.map_or(0, |packed| packed.len() as i64))
            }
            (Native::Peer(peer), ..) => return peer.borrow_mut().call(name, args).map(Some),
            (Native::File(file), ..) => return file.call(name, args),
            (Native::Key(action), "is_action_pressed" | "is_action", [wanted]) => {
                let wanted = wanted.to_text()?;
                ensure!(
                    super::main_loop::ACTIONS.contains(&&*wanted),
                    "the input action {wanted} is unsupported"
                );
                Value::Bool(wanted == *action)
            }
            (Native::Key(_), "is_pressed", []) => Value::Bool(true),
            (Native::Key(_), "is_echo", []) => Value::Bool(false),
            // Its property is resource_name.
            (_, "get_name" | "set_name", _) if self.is_native("Resource") => {
                let name = name.replace("name", "resource_name");
                return tree::property_method(self, &name, args);
            }
            _ => return tree::property_method(self, name, args),
        }))
    }

    fn call_resource(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        Ok(Some(match (name, args) {
            ("get_path", []) => Value::Str(self.resource_path()),
            ("set_path" | "take_over_path", [path]) => {
                self.set_path(&path.to_text()?, name == "take_over_path");
                Value::Nil
            }
            ("set_path_cache", [path]) => {
                self.set_path_cache(&path.to_text()?);
                Value::Nil
            }
            ("is_built_in", []) => Value::Bool(self.is_built_in()),
            ("get_scene_unique_id", []) => Value::Str(self.unique_id()),
            ("set_scene_unique_id", [id]) => {
                self.set_unique_id(&id.to_text()?)?;
                Value::Nil
            }
            ("get_id_for_path", [file]) => {
                Value::Str(cache::id_in(&file.to_text()?, &self.resource_path()))
            }
            ("set_id_for_path", [file, id]) => {
                let (file, id) = (file.to_text()?, id.to_text()?);
                cache::set_id_in(&file, &self.resource_path(), &id);
                Value::Nil
            }
            ("copy_from_resource", [other]) => match other {
                Value::Object(other) => Value::Int(super::saver::copy(other, self)?),
                _ => refused(
                    Value::Int(31),
                    "Condition \"p_resource.is_null()\" is true. Returning: \
                     ERR_INVALID_PARAMETER",
                    "",
                )?,
            },
            _ => return Ok(None),
        }))
    }

    /// What a PackedDataContainer holds. Godot reports an empty one.
    pub fn packed(&self) -> Result<Option<Rc<Packed>>> {
        let Native::Packed(held) = &self.native_data else {
            return Ok(None);
        };
        let held = held.borrow().clone();
        if held.is_none() {
            report(
                "Condition \"p_ofs + 4 > (uint32_t)data.size()\" is true. Returning: 0",
                "",
            );
        }
        Ok(held)
    }

    /// `Resource.duplicate`, for the fields scripts export.
    fn copy(&self, deep: bool) -> Result<Value> {
        let copy = match self.class.as_ref() {
            Some(class) => match vm::instantiate(class, vec![])? {
                Value::Object(copy) => copy,
                _ => bail!("expected an object"),
            },
            None => {
                ensure!(
                    &*self.native == "Resource",
                    "duplicating a {} is unsupported",
                    self.native
                );
                Self::new("Resource", None)
            }
        };
        let own = |value: &Value| match value {
            Value::Array(_) | Value::Dict(_) => super::builtins::duplicate(value, deep),
            _ => Ok(value.clone()),
        };
        for (name, value) in self.fields.borrow().iter() {
            if self.class.as_ref().is_some_and(|c| c.is_exported(name)) {
                copy.fields.borrow_mut().insert(name, own(value)?);
            }
        }
        for (name, value) in self.metadata() {
            copy.set_meta(&name, own(&value)?)?;
        }
        for (name, value) in self.props.borrow().iter() {
            copy.props.borrow_mut().insert(name.clone(), value.clone());
        }
        Ok(Value::Object(copy))
    }
}
