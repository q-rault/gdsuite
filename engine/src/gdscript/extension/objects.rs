//! The objects extensions hold by address, and what they attach to them.
use super::{
    Bound, Class, abi,
    abi::{BindingCallbacks, Const, Ptr, Variant, name},
    enter, unsupported,
};
use crate::gdscript::{
    faults::report,
    object::{Native, Obj, Object, WeakObj},
    value::{Key, Value, text},
    vm,
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ptr::{null, null_mut},
    rc::Rc,
};

#[derive(Default)]
pub struct Extended {
    class: RefCell<Option<Rc<Class>>>,
    instance: Cell<Option<Ptr>>,
    bindings: RefCell<Vec<Binding>>,
    /// Whether an extension keeps it until it is freed, as Godot does any object that
    /// doesn't count its references.
    pinned: Cell<bool>,
    /// Whether the first reference, that of its creation, is still to be taken.
    unclaimed: Cell<bool>,
    /// Whether it can be asked by its identifier.
    known: Cell<bool>,
    /// How many of its references are those of scripts that wait for one of its methods.
    calls: Cell<i64>,
}
struct Binding {
    token: Ptr,
    held: Ptr,
    callbacks: Option<BindingCallbacks>,
}

thread_local! {
    /// The objects that gave their identifier.
    /// Never destroyed, as the last objects of the thread leave it.
    static KNOWN: &'static RefCell<HashMap<i64, WeakObj>> = Box::leak(Box::default());
    /// Objects that stand for a class or a singleton.
    static PROXIES: RefCell<HashMap<Key, Obj>> = RefCell::default();
}

fn is_counted(object: &Obj) -> bool {
    object.is_native("RefCounted")
}

/// The object a value is for an extension.
fn object(value: &Value) -> Option<Obj> {
    match value {
        Value::Object(o) if o.freed.get() => None,
        Value::Object(o) => Some(o.clone()),
        Value::Native(name) => Some(proxy(value, name)),
        Value::Class(_) => Some(proxy(value, "GDScript")),
        _ => None,
    }
}
fn proxy(value: &Value, class: &str) -> Obj {
    let key = value.key();
    if let Some(known) = PROXIES.with(|all| all.borrow().get(&key).cloned()) {
        return known;
    }
    let made = Obj::with(class, None, Native::Proxy(value.clone()));
    PROXIES.with(|all| all.borrow_mut().insert(key, made.clone()));
    made
}

/// Its address. The extension doesn't own a reference with it.
pub fn pointer(value: &Value) -> *const Object {
    let Some(object) = object(value) else {
        return null();
    };
    note(&object);
    object.address()
}
/// An object whose references aren't counted stays, and can be found again.
fn note(object: &Obj) {
    object.identify();
    if !is_counted(object) && !object.extended.pinned.replace(true) {
        object.clone().into_raw();
    }
}
/// A reference for a Variant, with the identifier of the object.
pub fn hold(value: &Value) -> (i64, *const Object) {
    let Some(object) = object(value) else {
        return (0, null());
    };
    note(&object);
    let id = object.show_id();
    match is_counted(&object) {
        true => (id, object.into_raw()),
        false => (id, object.address()),
    }
}
/// The identifiers of objects that count their references are negative.
pub fn release(id: i64, held: *const Object) {
    if id < 0 && !held.is_null() {
        drop(unsafe { Obj::from_raw(held) });
    }
}
/// The object of a Variant. It can have been freed if its references aren't counted.
pub fn held(id: i64, held: *const Object) -> Value {
    match id < 0 || by_id(id).is_some() {
        true => value(held),
        false => Value::Empty(T::Object),
    }
}
/// The object at an address an extension gives.
pub fn at(address: *const Object) -> Option<Obj> {
    (!address.is_null()).then(|| unsafe { Obj::at(address) })
}
pub fn value(address: *const Object) -> Value {
    at(address).map_or(Value::Empty(T::Object), |object| {
        match &object.native_data {
            Native::Proxy(value) => value.clone(),
            _ => Value::Object(object),
        }
    })
}

/// A new object for the extension: it has the reference of its creation.
pub fn given(object: Obj) -> *const Object {
    note(&object);
    if !is_counted(&object) {
        return object.address();
    }
    object.extended.unclaimed.set(true);
    object.into_raw()
}
/// The object that a function of an extension created.
pub fn taken(address: *const Object) -> Option<Obj> {
    let object = at(address)?;
    if is_counted(&object) {
        object.extended.unclaimed.set(false);
        drop(unsafe { Obj::from_raw(address) });
    }
    Some(object)
}

/// The methods of RefCounted, which scripts don't call.
pub fn count(object: &Obj, method: &str) -> Option<Value> {
    if method == "get_reference_count" {
        // The one it was found with isn't held either.
        let held = object.references() as i64 - 1 - object.extended.calls.get();
        return Some(Value::Int(held));
    }
    Some(Value::Bool(match method {
        "init_ref" => {
            if !object.extended.unclaimed.replace(false) {
                object.clone().into_raw();
            }
            true
        }
        "reference" => {
            object.clone().into_raw();
            true
        }
        "unreference" => {
            // The caller then destroys it, which gives this reference back.
            let last = object.references() == 2;
            if !last {
                drop(unsafe { Obj::from_raw(object.address()) });
            }
            last
        }
        _ => return None,
    }))
}

pub fn by_id(id: i64) -> Option<Obj> {
    let found = KNOWN.with(|known| known.borrow().get(&id).and_then(WeakObj::upgrade));
    found.filter(|o| !o.freed.get())
}

/// Frees an object as its `memdelete`.
pub fn destroy(address: *const Object) -> Result<()> {
    let Some(object) = at(address) else {
        return Ok(());
    };
    if is_counted(&object) {
        object.extended.unclaimed.set(false);
        drop(unsafe { Obj::from_raw(address) });
        return Ok(());
    }
    object.free()
}

pub fn set_instance(object: &Obj, class: Rc<Class>, instance: Ptr) {
    object.native.set(class.name);
    object.extended.instance.set(Some(instance));
    *object.extended.class.borrow_mut() = Some(class);
}

pub fn set_binding(object: &Obj, token: Ptr, held: Ptr, callbacks: Option<BindingCallbacks>) {
    object.extended.bindings.borrow_mut().push(Binding {
        token,
        held,
        callbacks,
    });
}
pub fn binding(object: &Obj, token: Ptr, callbacks: Option<BindingCallbacks>) -> Ptr {
    let find = || {
        let all = object.extended.bindings.borrow();
        all.iter().find(|b| b.token == token).map(|b| b.held)
    };
    if let Some(known) = find() {
        return known;
    }
    let Some(create) = callbacks.and_then(|c| c.create) else {
        return null_mut();
    };
    let held = unsafe { create(token, object.address().cast_mut().cast()) };
    set_binding(object, token, held, callbacks);
    held
}
pub fn free_binding(object: &Obj, token: Ptr) {
    let found = {
        let mut all = object.extended.bindings.borrow_mut();
        let at = all.iter().position(|b| b.token == token);
        at.map(|at| all.remove(at))
    };
    if let Some(binding) = found {
        binding.free(object);
    }
}
impl Binding {
    fn free(&self, object: &Obj) {
        if let Some(free) = self.callbacks.and_then(|c| c.free) {
            let address = object.address().cast_mut().cast();
            enter(|| unsafe { free(self.token, address, self.held) });
        }
    }
}

impl Extended {
    pub fn class(&self) -> Option<Rc<Class>> {
        self.class.borrow().clone()
    }
    pub fn is_empty(&self) -> bool {
        self.instance.get().is_none() && self.bindings.borrow().is_empty()
    }
}

/// What an extension does for an object of one of its classes.
impl Obj {
    /// Its identifier, by which it can now be found.
    pub fn identify(&self) -> i64 {
        let id = self.show_id();
        if !self.extended.known.replace(true) {
            KNOWN.with(|known| known.borrow_mut().insert(id, self.downgrade()));
        }
        id
    }
    fn extension(&self) -> Option<(Rc<Class>, Ptr)> {
        Some((self.extended.class()?, self.extended.instance.get()?))
    }
    pub fn instance(&self) -> Ptr {
        self.extended.instance.get().unwrap_or(null_mut())
    }

    pub fn unidentify(&self) {
        if self.extended.known.replace(false) {
            KNOWN.with(|known| known.borrow_mut().remove(&self.show_id()));
        }
    }

    /// Calls a method that its extension registered.
    pub fn extended_call(&self, bound: &Bound, args: &[Value]) -> Result<Value> {
        let calls = &self.extended.calls;
        calls.set(calls.get() + 1);
        let result = super::call(bound, self.instance(), args);
        calls.set(calls.get() - 1);
        result
    }

    pub fn notify_extension(&self, what: i64, reversed: bool) {
        if let Some((class, instance)) = self.extension()
            && let Some(notification) = class.info.notification
        {
            enter(|| unsafe { notification(instance, what as i32, reversed.into()) });
        }
    }

    pub fn extension_text(&self) -> Option<Rc<str>> {
        let (class, instance) = self.extension()?;
        let to_string = class.info.to_string?;
        let (mut valid, mut out) = (0, None);
        enter(|| unsafe { to_string(instance, &mut valid, (&raw mut out).cast()) });
        (valid != 0).then(|| abi::from_text(&out))
    }

    pub fn extension_get(&self, property: &str) -> Option<Value> {
        let (class, instance) = self.extension()?;
        let get = class.info.get?;
        let mut out = Variant::default();
        let found = with_name(property, |name| {
            enter(|| unsafe { get(instance, name, &mut out) })
        });
        let value = out.value();
        out.destroy();
        (found != 0).then_some(value)
    }
    pub fn extension_set(&self, property: &str, value: &Value) -> bool {
        let Some((class, instance)) = self.extension() else {
            return false;
        };
        let Some(set) = class.info.set else {
            return false;
        };
        let value = Variant::new(value);
        let found = with_name(property, |name| {
            enter(|| unsafe { set(instance, name, &value) })
        });
        value.destroy();
        found != 0
    }

    /// Whether the extension defines this virtual method.
    pub fn extension_has(&self, method: &str) -> bool {
        let class = self.extended.class();
        class.is_some_and(|class| class.virtual_method(method).is_some())
    }
    /// Calls a virtual method that the extension defines.
    pub fn extension_virtual(&self, method: &str, args: &[Value]) -> Result<Option<Value>> {
        let Some((class, instance)) = self.extension() else {
            return Ok(None);
        };
        let Some(found) = class.virtual_method(method) else {
            return Ok(None);
        };
        super::call_virtual(&class, found, instance, method, args).map(Some)
    }

    /// Lets the extension free what it attached. Its last act on the object.
    pub fn leave_extension(&self) {
        if let Some((class, instance)) = self.extension() {
            self.extended.instance.set(None);
            if let Some(free) = class.info.free {
                enter(|| unsafe { free(class.info.userdata, instance) });
            }
        }
        for binding in self.extended.bindings.take() {
            binding.free(self);
        }
        self.unidentify();
        if self.extended.pinned.replace(false) {
            drop(unsafe { Obj::from_raw(self.address()) });
        }
    }
}

pub fn with_name<R>(name: &str, f: impl FnOnce(Const) -> R) -> R {
    let entry = (!name.is_empty()).then(|| abi::name_entry(name));
    f((&raw const entry).cast())
}

/// `global_get_singleton`.
pub fn singleton(name: &str) -> *const Object {
    if super::engine().singletons.contains(name) {
        return pointer(&Value::Native(name.into()));
    }
    let why = format!("Failed to retrieve non-existent singleton '{name}'.");
    report("Condition \"!E\" is true. Returning: nullptr", &why);
    null()
}

/// Makes an object that an extension asks for by the name of its class.
pub fn construct(class: Const) -> *const Object {
    let class = unsafe { name(class) };
    let Some(known) = super::engine().classes.get(&*class) else {
        report(&format!("Cannot get class '{class}'."), "");
        return null();
    };
    if !known.instantiable {
        let why = format!("Class '{class}' or its base class cannot be instantiated.");
        report("Parameter \"ti->creation_func\" is null.", &why);
        return null();
    }
    match vm::create(&class) {
        Ok(object) => given(object),
        Err(e) => {
            vm::record_error(e);
            null()
        }
    }
}

pub fn show(value: &Value) -> Value {
    value.show().map_or_else(
        |e| {
            vm::record_error(e);
            text("")
        },
        text,
    )
}

pub fn require(address: *const Object, doing: &str) -> Obj {
    at(address).unwrap_or_else(|| unsupported(&format!("{doing} without an object")))
}
