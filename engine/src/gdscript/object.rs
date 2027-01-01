//! Objects: script instances and the few engine members the runtime has.
use super::{
    value::{Callable, Value, array, text},
    vm::{self, Class, Task},
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use indexmap::IndexMap;
use std::{
    cell::{Cell, RefCell},
    ops::Deref,
    rc::{Rc, Weak},
};

const PREDELETE: i64 = 1;
const ONE_SHOT: i64 = 4;
const DEFERRED: i64 = 1;
const REFERENCE_COUNTED: i64 = 8;

pub struct Object {
    pub id: u64,
    pub native: Rc<str>,
    pub class: Option<Rc<Class>>,
    pub fields: RefCell<IndexMap<&'static str, Value>>,
    /// Engine properties written so far.
    props: RefCell<IndexMap<Rc<str>, Value>>,
    meta: RefCell<IndexMap<Rc<str>, Value>>,
    pub freed: Cell<bool>,
    dying: Cell<bool>,
    pub ready: Cell<bool>,
    connections: RefCell<Vec<(Rc<str>, Value, i64)>>,
    children: RefCell<Vec<Obj>>,
    parent: RefCell<Weak<Object>>,
    owner: RefCell<Weak<Object>>,
    /// The coroutine a GDScriptFunctionState stands for, and its result.
    pub task: RefCell<Weak<Task>>,
    /// What a WeakRef points to.
    target: RefCell<Weak<Object>>,
    /// What a GDScript object compiled.
    compiled: RefCell<Option<Rc<Class>>>,
}

/// A reference to an object. Dropping the last one to a RefCounted object
/// sends it NOTIFICATION_PREDELETE.
pub struct Obj(Rc<Object>);

/// A reference that does not keep its object alive.
pub struct WeakObj(Weak<Object>);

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
            && self.class.is_some()
            && !self.dying.replace(true)
            && self.is_refcounted()
            && let Err(e) = self.notify(PREDELETE)
        {
            vm::record_error(e);
        }
    }
}

impl Obj {
    pub fn new(native: &str, class: Option<Rc<Class>>) -> Self {
        Self(Rc::new(Object {
            id: vm::next_id(),
            native: native.into(),
            class,
            fields: Default::default(),
            props: Default::default(),
            meta: Default::default(),
            freed: Cell::new(false),
            dying: Cell::new(false),
            ready: Cell::new(false),
            connections: Default::default(),
            children: Default::default(),
            parent: Default::default(),
            owner: Default::default(),
            task: Default::default(),
            target: Default::default(),
            compiled: Default::default(),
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

    fn notify(&self, what: i64) -> Result<()> {
        // Each class of the chain that defines _notification gets the call.
        let Some(class) = &self.class else {
            return Ok(());
        };
        let chain = class.chain();
        let order: Vec<_> = if what == PREDELETE {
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
        let id = self.show_id();
        let name = self.props.borrow().get("name").cloned();
        Ok(match name {
            Some(name) if self.is_native("Node") => {
                format!("{}:<{}#{id}>", name.show()?, self.native)
            }
            _ => format!("<{}#{id}>", self.native),
        })
    }

    fn show_id(&self) -> i64 {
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

    fn free(&self) -> Result<()> {
        ensure!(!self.is_refcounted(), "Can't free a RefCounted object.");
        ensure!(!self.freed.get(), "object was already freed");
        self.dying.set(true);
        self.notify(PREDELETE)?;
        for child in self.children.take() {
            child.free()?;
        }
        self.detach();
        self.freed.set(true);
        self.connections.take();
        // Fields can hold the last references to other objects.
        drop(self.fields.take());
        Ok(())
    }

    fn detach(&self) {
        if let Some(parent) = self.parent.take().upgrade() {
            parent.children.borrow_mut().retain(|c| !c.is(self));
        }
    }

    fn name(&self) -> Rc<str> {
        self.props
            .borrow()
            .get("name")
            .and_then(Value::as_text)
            .unwrap_or_default()
    }

    fn add_child(&self, child: &Obj) -> Result<()> {
        ensure!(!child.is(self), "Can't add child to itself.");
        ensure!(
            child.parent.borrow().upgrade().is_none(),
            "Can't add child, already has a parent."
        );
        if child.name().is_empty() {
            let name = format!("@{}@{}", child.native, child.id);
            child
                .props
                .borrow_mut()
                .insert("name".into(), Value::Name(name.into()));
        }
        ensure!(
            self.children
                .borrow()
                .iter()
                .all(|c| c.name() != child.name()),
            "renaming a sibling with the same name is unsupported"
        );
        *child.parent.borrow_mut() = Rc::downgrade(&self.0);
        self.children.borrow_mut().push(child.clone());
        Ok(())
    }

    pub fn node(&self, path: &str) -> Result<Option<Obj>> {
        ensure!(
            !path.starts_with('/'),
            "absolute node paths are unsupported"
        );
        let mut node = self.clone();
        for part in path.split('/') {
            let next = match part {
                "." => Some(node.clone()),
                ".." => node.parent.borrow().upgrade().map(Obj),
                part => match part.strip_prefix('%') {
                    Some(name) => node.unique(name),
                    None => node
                        .children
                        .borrow()
                        .iter()
                        .find(|c| &*c.name() == part)
                        .cloned(),
                },
            };
            match next {
                Some(next) => node = next,
                None => return Ok(None),
            }
        }
        Ok(Some(node))
    }

    /// `%Name`: among the nodes this one owns, then among its owner's.
    fn unique(&self, name: &str) -> Option<Obj> {
        let owner = self.owner.borrow().upgrade().map(Obj);
        [Some(self.clone()), owner]
            .into_iter()
            .flatten()
            .find_map(|owner| {
                let mut pending = owner.children.borrow().clone();
                while let Some(node) = pending.pop() {
                    if &*node.name() == name
                        && node
                            .props
                            .borrow()
                            .get("unique_name_in_owner")
                            .is_some_and(Value::truthy)
                        && node
                            .owner
                            .borrow()
                            .upgrade()
                            .is_some_and(|o| Rc::ptr_eq(&o, &owner.0))
                    {
                        return Some(node);
                    }
                    pending.extend(node.children.borrow().iter().cloned());
                }
                None
            })
    }

    /// An engine property. One never written has to be known here: its
    /// default can't be guessed from its type.
    pub fn native_property(&self, name: &str) -> Result<Option<Value>> {
        let Some((ty, _)) = vm::native_member(&self.native, |c| c.property(name).cloned()) else {
            return Ok(None);
        };
        if name == "owner" && self.is_native("Node") {
            return Ok(Some(
                self.owner
                    .borrow()
                    .upgrade()
                    .map_or(Value::Empty(T::Object), |o| Value::Object(Obj(o))),
            ));
        }
        if let Some(v) = self.props.borrow().get(name) {
            return Ok(Some(v.clone()));
        }
        Ok(Some(match name {
            "name" | "resource_name" | "resource_path" => match ty.as_str() {
                "StringName" => Value::Name("".into()),
                _ => text(""),
            },
            "source_code" => text(""),
            "process_mode" | "process_priority" | "process_physics_priority" => Value::Int(0),
            "unique_name_in_owner" | "resource_local_to_scene" => Value::Bool(false),
            "position" if ty == "Vector2" => super::ops::default(T::Vector2),
            "position" if ty == "Vector3" => super::ops::default(T::Vector3),
            _ => bail!("default of {}.{name} is unsupported", self.native),
        }))
    }

    pub fn set_native_property(&self, name: &str, value: Value) -> Result<bool> {
        let Some((ty, readonly)) = vm::native_member(&self.native, |c| c.property(name).cloned())
        else {
            return Ok(false);
        };
        ensure!(!readonly, "{}.{name} is read-only", self.native);
        if name == "owner" && self.is_native("Node") {
            *self.owner.borrow_mut() = match value {
                Value::Object(o) => Rc::downgrade(&o.0),
                _ => Weak::new(),
            };
            return Ok(true);
        }
        let value = match T::from_name(&ty) {
            Some(t) => value.cast(t)?,
            None if ty.starts_with("enum::") || ty.starts_with("bitfield::") => {
                value.cast(T::Int)?
            }
            None => value,
        };
        self.props.borrow_mut().insert(name.into(), value);
        Ok(true)
    }

    pub fn has_signal(&self, name: &str) -> bool {
        self.class.as_ref().is_some_and(|c| c.has_signal(name))
            || (&*self.native == "GDScriptFunctionState" && name == "completed")
            || vm::native_member(&self.native, |c| c.has_signal(name).then_some(())).is_some()
    }

    pub fn connect(&self, signal: &str, callable: Value, flags: i64) -> Result<Value> {
        ensure!(self.has_signal(signal), "nonexistent signal \"{signal}\"");
        let key = callable.key();
        ensure!(
            flags & REFERENCE_COUNTED != 0
                || !self
                    .connections
                    .borrow()
                    .iter()
                    .any(|(name, c, _)| &**name == signal && c.key() == key),
            "Signal '{signal}' is already connected to given callable"
        );
        self.connections
            .borrow_mut()
            .push((signal.into(), callable, flags));
        Ok(Value::Int(0))
    }

    pub fn disconnect(&self, signal: &str, callable: &Value) -> Result<()> {
        let key = callable.key();
        let mut connections = self.connections.borrow_mut();
        let at = connections
            .iter()
            .position(|(name, c, _)| &**name == signal && c.key() == key)
            .context("Attempt to disconnect a nonexistent connection")?;
        let gone = connections.remove(at);
        drop(connections);
        drop(gone);
        Ok(())
    }

    pub fn is_connected(&self, signal: &str, callable: &Value) -> bool {
        let key = callable.key();
        self.connections
            .borrow()
            .iter()
            .any(|(name, c, _)| &**name == signal && c.key() == key)
    }
    pub fn has_connections(&self, signal: &str) -> bool {
        self.connections.borrow().iter().any(|c| &*c.0 == signal)
    }

    pub fn emit(&self, signal: &str, args: Vec<Value>) -> Result<()> {
        ensure!(self.has_signal(signal), "nonexistent signal \"{signal}\"");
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
            if flags & DEFERRED != 0 {
                vm::defer(callable, args.clone());
            } else {
                vm::call_value(&callable, args.clone())?;
            }
        }
        Ok(())
    }

    /// An engine method. `None` when the class has no such method.
    pub fn call_native(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let this = || Value::Object(self.clone());
        let node = |v: &Value| -> Result<Obj> {
            match v {
                Value::Object(o) if o.is_native("Node") && !o.freed.get() => Ok(o.clone()),
                _ => bail!("expected a Node"),
            }
        };
        if self.task.borrow().strong_count() > 0 && name == "is_valid" {
            return Ok(Some(Value::Bool(true)));
        }
        let known = name == "free"
            || vm::native_member(&self.native, |c| c.has_method(name).then_some(())).is_some();
        if !known {
            return Ok(None);
        }
        let is_node = self.is_native("Node");
        let is_resource = self.is_native("Resource");
        Ok(Some(match (name, args) {
            ("free", []) => {
                self.free()?;
                Value::Nil
            }
            ("get_class", []) => text(&*self.native),
            ("get_rid", []) if &*self.native == "Resource" => Value::Empty(T::Rid),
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
            ("get_instance_id", []) => Value::Int(self.show_id()),
            ("get_script", []) => self
                .class
                .as_ref()
                .map_or(Value::Nil, |c| Value::Class(c.clone())),
            ("get", [name]) => vm::get_member(&this(), &name.to_text()?).unwrap_or(Value::Nil),
            ("set", [name, value]) => {
                vm::try_set_member(self, &name.to_text()?, value.clone())?;
                Value::Nil
            }
            ("call", [name, rest @ ..]) => {
                vm::call_method(&this(), &name.to_text()?, rest.to_vec())?
            }
            ("callv", [name, list]) => vm::call_method(
                &this(),
                &name.to_text()?,
                list.items().context("expected an Array")?,
            )?,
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
                self.emit(&signal.to_text()?, rest.to_vec())?;
                Value::Int(0)
            }
            ("to_string", []) => text(self.show()?),
            ("set_meta", [name, value]) => {
                self.meta
                    .borrow_mut()
                    .insert(name.to_text()?, value.clone());
                Value::Nil
            }
            ("get_meta", [name, rest @ ..]) => {
                let found = self.meta.borrow().get(&*name.to_text()?).cloned();
                found
                    .or(rest.first().cloned())
                    .context("unknown metadata")?
            }
            ("has_meta", [name]) => Value::Bool(self.meta.borrow().contains_key(&*name.to_text()?)),
            ("remove_meta", [name]) => {
                self.meta.borrow_mut().shift_remove(&*name.to_text()?);
                Value::Nil
            }
            ("notification", [what, ..]) => {
                self.notify(what.to_int()?)?;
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
            ("get_name", []) if is_node || is_resource => {
                vm::get_member(&this(), if is_node { "name" } else { "resource_name" })?
            }
            ("set_name", [v]) if is_node => {
                self.set_native_property("name", v.clone())?;
                Value::Nil
            }
            ("add_child", [child]) if is_node => {
                self.add_child(&node(child)?)?;
                Value::Nil
            }
            ("remove_child", [child]) if is_node => {
                node(child)?.detach();
                Value::Nil
            }
            ("get_parent", []) if is_node => self
                .parent
                .borrow()
                .upgrade()
                .map_or(Value::Empty(T::Object), |p| Value::Object(Obj(p))),
            ("get_child_count", []) if is_node => Value::Int(self.children.borrow().len() as i64),
            ("get_child", [index]) if is_node => {
                let children = self.children.borrow();
                let index = index.to_int()?;
                let at = if index < 0 {
                    index + children.len() as i64
                } else {
                    index
                };
                Value::Object(
                    usize::try_from(at)
                        .ok()
                        .and_then(|i| children.get(i))
                        .context("child index out of range")?
                        .clone(),
                )
            }
            ("get_children", []) if is_node => array(
                self.children
                    .borrow()
                    .iter()
                    .cloned()
                    .map(Value::Object)
                    .collect(),
            ),
            ("get_node", [path]) if is_node => {
                let path = path.to_text()?;
                Value::Object(
                    self.node(&path)?
                        .with_context(|| format!("Node not found: \"{path}\""))?,
                )
            }
            ("get_node_or_null", [path]) if is_node => self
                .node(&path.to_text()?)?
                .map_or(Value::Empty(T::Object), Value::Object),
            ("has_node", [path]) if is_node => Value::Bool(self.node(&path.to_text()?)?.is_some()),
            _ => bail!("{}.{name}() is unsupported", self.native),
        }))
    }

    /// `Resource.duplicate`, for the fields scripts export.
    fn copy(&self, deep: bool) -> Result<Value> {
        let copy = match &self.class {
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
        for (name, value) in self.fields.borrow().iter() {
            if self.class.as_ref().is_some_and(|c| c.is_exported(name)) {
                let value = match value {
                    Value::Array(_) | Value::Dict(_) => super::builtins::duplicate(value, deep)?,
                    _ => value.clone(),
                };
                copy.fields.borrow_mut().insert(name, value);
            }
        }
        for (name, value) in self.props.borrow().iter() {
            copy.props.borrow_mut().insert(name.clone(), value.clone());
        }
        Ok(Value::Object(copy))
    }
}
