//! The methods of arrays and packed arrays.
use super::{
    builtins::element_type,
    faults::{self, refused, report},
    ops, random, saver, sorting, typing,
    value::{Arr, Value, array, packed_element},
    vm,
};
use anyhow::{Context, Result, ensure};
use gdanalyzer::types::{DataType, VariantType as T};
use std::rc::Rc;

/// An argument that Godot's function takes as an `int`.
pub fn int(args: &[Value], at: usize, default: i32) -> Result<i64> {
    args.get(at)
        .map_or(Ok(default.into()), |v| Ok(i64::from(v.to_int()? as i32)))
}
/// An argument that the method of a class takes as an `int`. A decimal number out
/// of its range gives what the processor makes of it.
pub fn narrow(args: &[Value], at: usize, default: i32) -> Result<i64> {
    match args.get(at) {
        Some(Value::Float(value)) => {
            let whole = value.trunc();
            let fits = (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&whole);
            let wraps = !fits && cfg!(target_arch = "x86_64");
            Ok(i64::from(if wraps { i32::MIN } else { whole as i32 }))
        }
        _ => int(args, at, default),
    }
}
/// One that it takes whole.
fn long(args: &[Value], at: usize, default: i64) -> Result<i64> {
    args.get(at).map_or(Ok(default), Value::to_int)
}
fn flag(args: &[Value], at: usize, default: bool) -> bool {
    args.get(at).map_or(default, Value::truthy)
}
fn found(at: Option<usize>) -> Value {
    Value::Int(at.map_or(-1, |at| at as i64))
}

/// Calls what a method of an array was given. `None` when the call failed,
/// which is then reported.
fn callback(f: &Value, method: &str, returning: &str, args: Vec<Value>) -> Result<Option<Value>> {
    faults::or_call_fault(vm::call_value(f, args).map(Some), |fault| {
        report(
            &format!("Method/function failed. Returning: {returning}"),
            &format!(
                "Error calling method from '{method}': {}.",
                fault.of_callable(f)
            ),
        );
        None
    })
}
/// `CallableComparator`.
fn comparison(f: &Value, a: &Value, b: &Value) -> Result<bool> {
    let result = vm::call_value(f, vec![a.clone(), b.clone()]).map(|v| v.truthy());
    faults::or_call_fault(result, |fault| {
        report(
            "Condition \"err.error != Callable::CallError::CALL_OK\" is true. Returning: false",
            &format!("Error calling compare method: {}", fault.of_callable(f)),
        );
        false
    })
}

/// The index of a position counted from the end when it is negative.
fn place(at: i64, len: usize) -> i64 {
    if at < 0 { at + len as i64 } else { at }
}
/// The same, or nothing outside of the array.
fn inside(at: i64, len: usize) -> Option<usize> {
    usize::try_from(place(at, len)).ok().filter(|at| *at < len)
}

fn get_or_set(a: &Arr, t: Option<T>, args: &[Value]) -> Result<Value> {
    let (at, len) = (args[0].to_int()?, a.items.borrow().len());
    let Some(index) = usize::try_from(at).ok().filter(|at| *at < len) else {
        let value = match (t, args.len()) {
            (Some(t), 1) => ops::default(packed_element(t).0),
            _ => Value::Nil,
        };
        let why = format!("Index p_index = {at} is out of bounds (p_instance->size() = {len}).");
        return refused(value, &why, "");
    };
    let Some(item) = args.get(1) else {
        return Ok(a.items.borrow()[index].clone());
    };
    if t.is_none() && a.readonly.get() {
        return locked("set");
    }
    let item = match t {
        Some(_) => Some(a.element(t, item.clone())?),
        None => a.validated(item.clone(), "set")?,
    };
    if let Some(item) = item {
        let old = std::mem::replace(&mut a.items.borrow_mut()[index], item);
        drop(old);
    }
    Ok(Value::Nil)
}

/// What a method gives when the array can't change.
fn locked(name: &str) -> Result<Value> {
    let (value, returning) = match name {
        "resize" | "insert" => (Value::Int(23), " Returning: ERR_LOCKED"),
        "pop_at" | "pop_back" | "pop_front" => (Value::Nil, " Returning: Variant()"),
        _ => (Value::Nil, ""),
    };
    refused(
        value,
        &format!("Condition \"_p->read_only\" is true.{returning}"),
        "Array is in read-only state.",
    )
}

fn resized(a: &Arr, size: i64, fill: Value) -> Result<Value> {
    if size < 0 {
        let why = "Condition \"p_size < 0\" is true. Returning: ERR_INVALID_PARAMETER";
        return refused(Value::Int(31), why, "");
    }
    ensure!(size <= 1 << 27, "an array of {size} elements is too large");
    let size = size as usize;
    let len = a.items.borrow().len();
    let gone = a.items.borrow_mut().split_off(size.min(len));
    drop(gone);
    a.items.borrow_mut().resize(size, fill);
    Ok(Value::Int(0))
}

/// `Vector`, whose elements all have one type.
pub fn packed(v: &Value, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let Value::Packed(t, a) = v else {
        return Ok(None);
    };
    let (t, len) = (*t, a.items.borrow().len());
    let with = |items: Vec<Value>| {
        Value::Packed(
            t,
            Rc::new(Arr {
                items: items.into(),
                ..Default::default()
            }),
        )
    };
    let element = |at: usize| a.element(Some(t), args[at].clone());
    let less = |a: &Value, b: &Value| match (a, b) {
        // Only here do colors have an order.
        (Value::Math(T::Color, a), Value::Math(T::Color, b)) => Ok(a.iter().lt(b.iter())),
        _ => ops::less(a, b),
    };
    Ok(Some(match name {
        "size" => Value::Int(len as i64),
        "is_empty" => Value::Bool(len == 0),
        "get" | "set" => get_or_set(a, Some(t), args)?,
        "push_back" | "append" => {
            let item = element(0)?;
            a.items.borrow_mut().push(item);
            // It tells whether there was an error.
            Value::Bool(false)
        }
        "append_array" => {
            let items = args[0].items().context("expected an array")?;
            a.items.borrow_mut().extend(items);
            Value::Nil
        }
        "insert" => {
            let at = args[0].to_int()?;
            let Some(index) = usize::try_from(at).ok().filter(|at| *at <= len) else {
                let size = len + 1;
                let why = format!("Index p_pos = {at} is out of bounds (new_size = {size}).");
                return refused(Some(Value::Int(31)), &why, "");
            };
            a.items.borrow_mut().insert(index, element(1)?);
            Value::Int(0)
        }
        "remove_at" => {
            let at = args[0].to_int()?;
            let Some(index) = usize::try_from(at).ok().filter(|at| *at < len) else {
                let why = format!("Index p_index = {at} is out of bounds (size() = {len}).");
                return refused(Some(Value::Nil), &why, "");
            };
            a.items.borrow_mut().remove(index);
            Value::Nil
        }
        "erase" => {
            let item = element(0)?;
            let at = a.items.borrow().iter().position(|v| v.same(&item));
            if let Some(at) = at {
                a.items.borrow_mut().remove(at);
            }
            Value::Bool(at.is_some())
        }
        "clear" => {
            a.items.take();
            Value::Nil
        }
        "resize" => resized(a, args[0].to_int()?, ops::default(packed_element(t).0))?,
        "fill" => {
            a.items.replace(vec![element(0)?; len]);
            Value::Nil
        }
        "has" => {
            let item = element(0)?;
            Value::Bool(a.items.borrow().iter().any(|v| v.same(&item)))
        }
        "count" => {
            let item = element(0)?;
            Value::Int(a.items.borrow().iter().filter(|v| v.same(&item)).count() as i64)
        }
        "find" => {
            let (item, from) = (element(0)?, inside(long(args, 1, 0)?, len));
            let items = a.items.borrow();
            found(from.and_then(|from| (from..len).find(|at| items[*at].same(&item))))
        }
        "rfind" => {
            let (item, from) = (element(0)?, inside(long(args, 1, -1)?, len));
            let items = a.items.borrow();
            found(from.and_then(|from| (0..=from).rev().find(|at| items[*at].same(&item))))
        }
        "slice" => {
            let size = len as i64;
            let end = long(args, 1, i64::from(i32::MAX))?;
            let [begin, end] =
                [args[0].to_int()?, end].map(|at| place(at.clamp(-size, size), len) as usize);
            if begin > end {
                let why = "Condition \"begin > end\" is true. Returning: result";
                return refused(Some(with(vec![])), why, "");
            }
            with(a.items.borrow()[begin..end].to_vec())
        }
        "reverse" => {
            a.items.borrow_mut().reverse();
            Value::Nil
        }
        "sort" => {
            let mut items = a.items.borrow().clone();
            sorting::sort(&mut items, less)?;
            a.items.replace(items);
            Value::Nil
        }
        "bsearch" => {
            let item = element(0)?;
            let before = flag(args, 1, true);
            Value::Int(sorting::bisect(&a.items.borrow(), &item, before, less)? as i64)
        }
        "duplicate" => with(a.items.borrow().clone()),
        _ => return Ok(None),
    }))
}

/// `Array`.
pub fn array_method(v: &Value, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let Value::Array(a) = v else {
        return Ok(None);
    };
    let len = a.items.borrow().len();
    let with = |items: Vec<Value>| {
        Value::Array(Rc::new(Arr {
            items: items.into(),
            ty: a.ty.clone(),
            ..Default::default()
        }))
    };
    // Not `assign`, which Godot lets change a read-only array.
    let writes = matches!(
        name,
        "append"
            | "append_array"
            | "clear"
            | "erase"
            | "fill"
            | "insert"
            | "pop_at"
            | "pop_back"
            | "pop_front"
            | "push_back"
            | "push_front"
            | "remove_at"
            | "resize"
            | "reverse"
            | "shuffle"
            | "sort"
            | "sort_custom"
    );
    if writes && a.readonly.get() {
        return locked(name).map(Some);
    }
    // The value the array keeps, or looks for, in place of the argument.
    macro_rules! element {
        ($at:expr, $doing:expr, $without:expr) => {
            match a.validated(args[$at].clone(), $doing)? {
                Some(item) => item,
                None => return Ok(Some($without)),
            }
        };
    }
    // An element as it is now: a callback can change the array.
    let at = |i: usize| a.items.borrow().get(i).cloned();
    let untouched = |at: i64, size: &str, limit: usize, returning: &str, and: &str| {
        report(
            &format!("Index p_pos = {at} is out of bounds ({size} = {limit}).{returning}"),
            &format!(
                "The calculated index {at} is out of bounds (the array has {len} elements). Leaving \
                 the array untouched{and}."
            ),
        );
    };
    let remove = |at: usize| a.items.borrow_mut().remove(at);
    Ok(Some(match name {
        "size" => Value::Int(len as i64),
        "is_empty" => Value::Bool(len == 0),
        "get" | "set" => get_or_set(a, None, args)?,
        "push_back" | "append" => {
            let item = element!(0, "push_back", Value::Nil);
            a.items.borrow_mut().push(item);
            Value::Nil
        }
        "push_front" => {
            let item = element!(0, "push_front", Value::Nil);
            a.items.borrow_mut().insert(0, item);
            Value::Nil
        }
        "append_array" => {
            let mut items = vec![];
            for item in args[0].items().context("expected an array")? {
                match a.validated(item, "append_array")? {
                    Some(item) => items.push(item),
                    None => return Ok(Some(Value::Nil)),
                }
            }
            a.items.borrow_mut().extend(items);
            Value::Nil
        }
        "assign" => {
            a.assign(&args[0])?;
            Value::Nil
        }
        "insert" => {
            let item = element!(1, "insert", Value::Int(31));
            let at = place(int(args, 0, 0)?, len);
            let Some(index) = usize::try_from(at).ok().filter(|at| *at <= len) else {
                untouched(at, "_p->array.size() + 1", len + 1, "", "");
                return Ok(Some(Value::Int(31)));
            };
            a.items.borrow_mut().insert(index, item);
            Value::Int(0)
        }
        "clear" => {
            drop(a.items.take());
            Value::Nil
        }
        "resize" => {
            let fill = match a.ty.as_deref().map(typing::builtin) {
                Some(t) if t != T::Object => ops::default(t),
                _ => Value::Nil,
            };
            resized(a, int(args, 0, 0)?, fill)?
        }
        "fill" => {
            let item = element!(0, "fill", Value::Nil);
            drop(a.items.replace(vec![item; len]));
            Value::Nil
        }
        "erase" => {
            let item = element!(0, "erase", Value::Nil);
            let at = a.items.borrow().iter().position(|v| v.hash_compare(&item));
            drop(at.map(remove));
            Value::Nil
        }
        "remove_at" | "pop_at" => {
            let pops = name == "pop_at";
            // An empty array has nothing to pop.
            if pops && len == 0 {
                return Ok(Some(Value::Nil));
            }
            let at = place(int(args, 0, 0)?, len);
            let Some(index) = inside(at, len).filter(|_| at >= 0) else {
                let (returning, and) = match pops {
                    true => (" Returning: Variant()", " and returning `null`"),
                    false => ("", ""),
                };
                untouched(at, "_p->array.size()", len, returning, and);
                return Ok(Some(Value::Nil));
            };
            let gone = remove(index);
            if pops { gone } else { Value::Nil }
        }
        "pop_back" => a.items.borrow_mut().pop().unwrap_or_default(),
        "pop_front" if len == 0 => Value::Nil,
        "pop_front" => remove(0),
        "front" | "back" | "pick_random" if len == 0 => refused(
            Value::Nil,
            "Condition \"_p->array.is_empty()\" is true. Returning: Variant()",
            "Can't take value from empty array.",
        )?,
        "front" => a.items.borrow()[0].clone(),
        "back" => a.items.borrow()[len - 1].clone(),
        "pick_random" => a.items.borrow()[random::bits() as usize % len].clone(),
        "has" => {
            let item = element!(0, "use 'has' with", Value::Bool(false));
            Value::Bool(a.items.borrow().iter().any(|v| v.found(&item)))
        }
        "find" | "rfind" | "rfind_custom" if len == 0 => Value::Int(-1),
        "count" if len == 0 => Value::Int(0),
        "count" => {
            let item = element!(0, name, Value::Int(0));
            Value::Int(a.items.borrow().iter().filter(|v| v.found(&item)).count() as i64)
        }
        "find" => {
            let item = element!(0, name, Value::Int(-1));
            let from = usize::try_from(int(args, 1, 0)?).ok();
            let items = a.items.borrow();
            found(from.and_then(|from| (from..len).find(|at| items[*at].found(&item))))
        }
        "rfind" => {
            let item = element!(0, name, Value::Int(-1));
            let from = inside(int(args, 1, -1)?, len).unwrap_or(len - 1);
            let items = a.items.borrow();
            found((0..=from).rev().find(|at| items[*at].found(&item)))
        }
        "find_custom" | "rfind_custom" => {
            let (backward, returning) = match name {
                "rfind_custom" => (true, "-1"),
                _ => (false, "ret"),
            };
            let from = int(args, 1, if backward { -1 } else { 0 })?;
            let mut next = match backward {
                true => Some(inside(from, len).unwrap_or(len - 1)),
                false => usize::try_from(from).ok(),
            };
            while let Some(index) = next {
                let Some(item) = at(index) else { break };
                let Some(result) = callback(&args[0], name, returning, vec![item])? else {
                    break;
                };
                let Value::Bool(result) = result else {
                    report(
                        &format!(
                            "Condition \"res.get_type() != Variant::Type::BOOL\" is true. \
                             Returning: {returning}"
                        ),
                        &format!(
                            "Error calling method from '{name}': Return type of callable must be \
                             boolean."
                        ),
                    );
                    break;
                };
                if result {
                    return Ok(Some(Value::Int(index as i64)));
                }
                next = match backward {
                    true => index.checked_sub(1),
                    false => Some(index + 1),
                };
            }
            Value::Int(-1)
        }
        "duplicate" => saver::duplicate_value(v, flag(args, 0, false).then_some(0))?,
        "duplicate_deep" => saver::duplicate_value(v, Some(int(args, 0, 1)?))?,
        "reverse" => {
            a.items.borrow_mut().reverse();
            Value::Nil
        }
        "shuffle" => {
            random::shuffle(&mut a.items.borrow_mut());
            Value::Nil
        }
        "sort" => {
            let mut items = a.items.borrow().clone();
            sorting::sort(&mut items, ops::less)?;
            a.items.replace(items);
            Value::Nil
        }
        "sort_custom" => {
            let mut items = a.items.borrow().clone();
            sorting::sort(&mut items, |a, b| comparison(&args[0], a, b))?;
            a.items.replace(items);
            Value::Nil
        }
        "bsearch" => {
            let item = element!(0, "binary search using", Value::Int(-1));
            let before = flag(args, 1, true);
            Value::Int(sorting::bisect(&a.items.borrow(), &item, before, ops::less)? as i64)
        }
        "bsearch_custom" => {
            let doing = "binary search with a custom comparator using";
            let item = element!(0, doing, Value::Int(-1));
            let items = a.items.borrow().clone();
            let less = |a: &Value, b: &Value| comparison(&args[1], a, b);
            Value::Int(sorting::bisect(&items, &item, flag(args, 2, true), less)? as i64)
        }
        "slice" => slice(
            a,
            int(args, 0, 0)?,
            int(args, 1, i32::MAX)?,
            int(args, 2, 1)?,
            flag(args, 3, false),
        )
        .map(with)?,
        "map" => {
            let mut made = vec![Value::Nil; len];
            for (i, slot) in made.iter_mut().enumerate() {
                let Some(item) = at(i) else { break };
                match callback(&args[0], name, "Array()", vec![item])? {
                    Some(item) => *slot = item,
                    None => return Ok(Some(array(vec![]))),
                }
            }
            ensure!(
                a.items.borrow().len() <= len,
                "map() of an array that its function makes longer is unsupported"
            );
            array(made)
        }
        "filter" => {
            let mut kept = vec![];
            let mut i = 0;
            while let Some(item) = at(i) {
                match callback(&args[0], name, "Array()", vec![item.clone()])? {
                    Some(keep) if keep.truthy() => kept.push(at(i).unwrap_or(item)),
                    Some(_) => {}
                    None => return Ok(Some(array(vec![]))),
                }
                i += 1;
            }
            with(kept)
        }
        "reduce" => {
            let first = args.get(1).filter(|first| first.kind() != T::Nil).cloned();
            let (mut total, mut i) = match first {
                Some(first) => (first, 0),
                None => (at(0).unwrap_or_default(), 1),
            };
            while let Some(item) = at(i) {
                match callback(&args[0], name, "Variant()", vec![total, item])? {
                    Some(v) => total = v,
                    None => return Ok(Some(Value::Nil)),
                }
                i += 1;
            }
            total
        }
        "any" | "all" => {
            let any = name == "any";
            let mut i = 0;
            while let Some(item) = at(i) {
                match callback(&args[0], name, "false", vec![item])? {
                    Some(v) if v.truthy() == any => return Ok(Some(Value::Bool(any))),
                    Some(_) => {}
                    None => return Ok(Some(Value::Bool(false))),
                }
                i += 1;
            }
            Value::Bool(!any)
        }
        "min" | "max" => {
            let items = a.items.borrow();
            let mut best = items.first();
            for item in items.iter().skip(1) {
                let Some(order) = best.and_then(|best| ops::compare(item, best)) else {
                    return Ok(Some(Value::Nil));
                };
                let better = match name {
                    "min" => order.is_some_and(|o| o.is_lt()),
                    _ => order.is_some_and(|o| o.is_gt()),
                };
                if better {
                    best = Some(item);
                }
            }
            best.cloned().unwrap_or_default()
        }
        "is_read_only" => Value::Bool(a.readonly.get()),
        "make_read_only" => {
            a.readonly.set(true);
            Value::Nil
        }
        "hash" => Value::Int(v.hash()?.into()),
        "is_typed" => Value::Bool(typing::is_typed(a.ty.as_deref())),
        "is_same_typed" => {
            let Value::Array(other) = &args[0] else {
                return Ok(None);
            };
            Value::Bool(same_type(a.ty.as_deref(), other.ty.as_deref())?)
        }
        "get_typed_builtin" | "get_typed_class_name" | "get_typed_script" => {
            element_type(a.ty.as_deref(), name.trim_start_matches("get_typed_"))?
        }
        _ => return Ok(None),
    }))
}

/// Whether two containers are made for the same elements.
pub fn same_type(a: Option<&DataType>, b: Option<&DataType>) -> Result<bool> {
    for what in ["builtin", "class_name", "script"] {
        if !element_type(a, what)?.identical(&element_type(b, what)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `Array::slice`.
fn slice(a: &Arr, begin: i64, end: i64, step: i64, deep: bool) -> Result<Vec<Value>> {
    let refuse = |condition: &str, why: &str| {
        let code = format!("Condition \"{condition}\" is true. Returning: result");
        refused(vec![], &code, why)
    };
    if step == 0 {
        return refuse("p_step == 0", "Slice step cannot be zero.");
    }
    let items = a.items.borrow();
    let size = items.len() as i64;
    if size == 0 || (begin < -size && step < 0) || (begin >= size && step > 0) {
        return Ok(vec![]);
    }
    let begin = place(begin.clamp(-size, size - 1), items.len());
    let end = place(end.clamp(-size - 1, size), items.len());
    if step > 0 && begin > end {
        return refuse(
            "p_step > 0 && begin > end",
            "Slice step is positive, but bounds are decreasing.",
        );
    }
    if step < 0 && begin < end {
        return refuse(
            "p_step < 0 && begin < end",
            "Slice step is negative, but bounds are increasing.",
        );
    }
    let count = (end - begin) / step + i64::from((end - begin) % step != 0);
    (0..count)
        .map(|i| {
            let item = &items[(begin + i * step) as usize];
            match deep {
                true => saver::duplicate_value(item, Some(0)),
                false => Ok(item.clone()),
            }
        })
        .collect()
}
