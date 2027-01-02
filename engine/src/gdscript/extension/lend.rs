//! Elements of arrays and dictionaries that an extension holds pointers to. Godot gives the
//! address of the element itself. Here the extension gets a copy, which is taken back before the
//! engine looks at the container, and for the last time when the extension returns.
use super::abi::{Packed, Ptr, Variant};
use crate::gdscript::value::{Arr, Dict, Key, Value};
use gdanalyzer::types::VariantType as T;
use indexmap::IndexMap;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

enum Lent {
    Array(Rc<Arr>, HashMap<usize, Box<Variant>>),
    Packed(Rc<Arr>, Box<Packed>),
    Dict(Rc<Dict>, IndexMap<Key, Box<Variant>>),
}

thread_local! {
    static LENT: RefCell<HashMap<usize, Lent>> = RefCell::default();
    /// Copies nothing reads any more, that the extension can still point to.
    static OLD: RefCell<Vec<Lent>> = RefCell::default();
}

fn borrow<R>(address: usize, new: impl FnOnce() -> Lent, get: impl FnOnce(&mut Lent) -> R) -> R {
    LENT.with(|lent| get(lent.borrow_mut().entry(address).or_insert_with(new)))
}

pub fn array(array: &Rc<Arr>, index: i64) -> Option<*mut Variant> {
    let index = usize::try_from(index).ok()?;
    let value = array.items.content().borrow().get(index)?.clone();
    array.items.set_lent(true);
    let new = || Lent::Array(array.clone(), HashMap::new());
    borrow(array.items.address(), new, |lent| match lent {
        Lent::Array(_, slots) => {
            let slot = slots.entry(index);
            Some(&raw mut **slot.or_insert_with(|| Variant::new(&value).into()))
        }
        _ => None,
    })
}

pub fn buffer(t: T, array: Rc<Arr>) -> Ptr {
    array.items.set_lent(true);
    let address = array.items.address();
    let new = || {
        let copy = Packed::lend(t, &array);
        Lent::Packed(array, copy.into())
    };
    borrow(address, new, |lent| match lent {
        Lent::Packed(_, copy) => (&raw mut **copy).cast(),
        _ => std::ptr::null_mut(),
    })
}

/// The value of a key, which is added when the dictionary doesn't have it.
pub fn dictionary(dict: &Rc<Dict>, key: &Value) -> *mut Variant {
    let hash = key.key();
    let value = {
        let mut map = dict.map.content().borrow_mut();
        let added = map.entry(hash.clone());
        added.or_insert_with(|| (key.clone(), Value::Nil)).1.clone()
    };
    dict.map.set_lent(true);
    let new = || Lent::Dict(dict.clone(), IndexMap::new());
    borrow(dict.map.address(), new, |lent| match lent {
        Lent::Dict(_, slots) => {
            let slot = slots.entry(hash);
            &raw mut **slot.or_insert_with(|| Variant::new(&value).into())
        }
        _ => std::ptr::null_mut(),
    })
}

/// Takes back what an extension wrote in a container. It can go on writing.
pub fn settle(address: usize) {
    // A value can be the last reference to an object, whose end can run anything.
    let mut replaced = vec![];
    LENT.with(|lent| match lent.borrow_mut().get_mut(&address) {
        Some(Lent::Array(array, slots)) => {
            let mut items = array.items.content().borrow_mut();
            for (index, slot) in slots {
                if let Some(item) = items.get_mut(*index) {
                    replaced.push(std::mem::replace(item, slot.value()));
                }
            }
        }
        Some(Lent::Packed(array, copy)) => {
            let items = copy.items();
            replaced.extend(array.items.content().replace(items));
        }
        Some(Lent::Dict(dict, slots)) => {
            let mut map = dict.map.content().borrow_mut();
            for (key, slot) in slots {
                if let Some((_, value)) = map.get_mut(key) {
                    replaced.push(std::mem::replace(value, slot.value()));
                }
            }
        }
        None => {}
    });
}

/// The engine changes this container: what was lent of it no longer counts.
pub fn take_back(address: usize) {
    if let Some(old) = LENT.with(|lent| lent.borrow_mut().remove(&address)) {
        OLD.with(|kept| kept.borrow_mut().push(old));
    }
}

/// The extension returned to the engine, and has no pointers any more.
pub fn end() {
    let addresses: Vec<_> = LENT.with(|lent| lent.borrow().keys().copied().collect());
    for address in addresses {
        settle(address);
        take_back(address);
    }
    for old in OLD.take() {
        match old {
            Lent::Array(array, slots) => {
                array.items.set_lent(false);
                for slot in slots.into_values() {
                    slot.destroy();
                }
            }
            Lent::Packed(array, copy) => {
                array.items.set_lent(false);
                drop(copy);
            }
            Lent::Dict(dict, slots) => {
                dict.map.set_lent(false);
                for slot in slots.into_values() {
                    slot.destroy();
                }
            }
        }
    }
}
