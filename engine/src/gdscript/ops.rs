//! Operators and constructors of the built-in types.
use super::{
    colors,
    extension::engine,
    faults::{self, CallFaultKind, demand, fault},
    libm::Libm,
    object::Native,
    space::{self, Basis, Transform2},
    spatial,
    typing::convertible,
    value::{Arr, Dict, Value, array, components, math, packed_element, text},
    vectors,
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::{
    ast::BinaryOp as Op,
    types::{ALL_VARIANT_TYPES, DataType, TypeKind, TypeSource, VariantType as T},
};
use std::{cmp::Ordering, rc::Rc};

pub fn default(t: T) -> Value {
    match t {
        T::Nil | T::Object => Value::Nil,
        T::Bool => Value::Bool(false),
        T::Int => Value::Int(0),
        T::Float => Value::Float(0.),
        T::String => text(""),
        T::StringName => Value::Name("".into()),
        T::NodePath => Value::Path("".into()),
        T::Rid | T::Callable | T::Signal => Value::Empty(t),
        T::Dictionary => Value::Dict(Dict::default().into()),
        T::Array => array(vec![]),
        _ => match components(t) {
            Some((n, _)) => math(
                t,
                (0..n).map(|i| match t {
                    T::Quaternion | T::Color => f64::from(i == 3),
                    T::Transform2D => f64::from(i == 0 || i == 3),
                    T::Basis | T::Transform3D => f64::from(i == 0 || i == 4 || i == 8),
                    T::Projection => f64::from(i % 5 == 0),
                    _ => 0.,
                }),
            ),
            None => Value::Packed(t, Arr::default().into()),
        },
    }
}

fn vector(t: T) -> bool {
    matches!(
        t,
        T::Vector2 | T::Vector2i | T::Vector3 | T::Vector3i | T::Vector4 | T::Vector4i
    )
}

/// The type of an integer vector once its components are real.
fn real(t: T) -> T {
    match t {
        T::Vector2i => T::Vector2,
        T::Vector3i => T::Vector3,
        T::Vector4i => T::Vector4,
        t => t,
    }
}

fn symbol(op: Op) -> &'static str {
    match op {
        Op::Addition => "+",
        Op::Subtraction => "-",
        Op::Multiplication => "*",
        Op::Division => "/",
        Op::Modulo => "%",
        Op::Power => "**",
        Op::BitLeftShift => "<<",
        Op::BitRightShift => ">>",
        Op::BitAnd => "&",
        Op::BitOr => "|",
        Op::BitXor => "^",
        Op::LogicAnd => "and",
        Op::LogicOr => "or",
        Op::ContentTest => "in",
        Op::CompEqual => "==",
        Op::CompNotEqual => "!=",
        Op::CompLess => "<",
        Op::CompLessEqual => "<=",
        Op::CompGreater => ">",
        Op::CompGreaterEqual => ">=",
    }
}

fn arithmetic(op: Op, a: f64, b: f64) -> Option<f64> {
    Some(match op {
        Op::Addition => a + b,
        Op::Subtraction => a - b,
        Op::Multiplication => a * b,
        Op::Division => a / b,
        _ => return None,
    })
}

/// The error of an operator: one of the script when Godot has no such
/// operator either.
fn invalid(op: Op, a: &Value, b: &Value) -> anyhow::Error {
    let (op, a, b) = (symbol(op), a.kind().name(), b.kind().name());
    if engine().operator_return(op, a, b).is_some() {
        return anyhow::anyhow!("the operator '{op}' of '{a}' and '{b}' is unsupported");
    }
    faults::script(format!(
        "Invalid operands '{a}' and '{b}' in operator '{op}'."
    ))
}
pub fn invalid_unary(op: &str, v: &Value) -> anyhow::Error {
    let name = v.kind().name();
    let known = op.trim_start_matches("unary");
    if engine().operator_return(op, name, "").is_some()
        || engine().operator_return(known, name, "").is_some()
    {
        return anyhow::anyhow!("the operator '{op}' of '{name}' is unsupported");
    }
    faults::script(format!(
        "Invalid operands '{name}' and 'Nil' in operator '{op}'."
    ))
}

pub fn binary(op: Op, a: &Value, b: &Value) -> Result<Value> {
    use Value::*;
    let invalid = || invalid(op, a, b);
    match op {
        Op::LogicAnd => return Ok(Bool(a.truthy() && b.truthy())),
        Op::LogicOr => return Ok(Bool(a.truthy() || b.truthy())),
        Op::CompEqual | Op::CompNotEqual => {
            let number = |t| matches!(t, T::Int | T::Float);
            let text = |t| matches!(t, T::String | T::StringName | T::NodePath);
            let (x, y) = (a.kind(), b.kind());
            let comparable = x == y
                || x == T::Nil
                || y == T::Nil
                || (number(x) && number(y))
                || (text(x) && text(y));
            if !comparable {
                return Err(invalid());
            }
            return Ok(Bool(a.same(b) == (op == Op::CompEqual)));
        }
        Op::CompLess | Op::CompLessEqual | Op::CompGreater | Op::CompGreaterEqual => {
            let order = compare(a, b).ok_or_else(invalid)?;
            return Ok(Bool(order.is_some_and(|o| match op {
                Op::CompLess => o.is_lt(),
                Op::CompLessEqual => o.is_le(),
                Op::CompGreater => o.is_gt(),
                _ => o.is_ge(),
            })));
        }
        Op::ContentTest => {
            if matches!(b, Object(o) if o.freed.get()) || matches!(b, Empty(T::Object)) {
                return faults::refused(
                    Bool(false),
                    "Parameter \"b\" is null.",
                    "Invalid base object for 'in'.",
                );
            }
            return contains(b, a)?.map(Bool).ok_or_else(invalid);
        }
        _ => {}
    }
    if let (Str(f) | Name(f), Op::Modulo) = (a, op) {
        let args = match b {
            Array(a) => a.items.borrow().clone(),
            _ => vec![b.clone()],
        };
        return format(f, &args)
            .map(text)
            .map_err(|e| match e.downcast_ref::<faults::Fault>() {
                Some(why) => faults::script(format!("{why} in operator '%'.")),
                None => e,
            });
    }
    Ok(match (a, b) {
        (Int(x), Int(y)) => Int(match op {
            Op::Addition => x.wrapping_add(*y),
            Op::Subtraction => x.wrapping_sub(*y),
            Op::Multiplication => x.wrapping_mul(*y),
            Op::Division | Op::Modulo => {
                by_zero(op, *y as f64)?;
                if op == Op::Division {
                    x.wrapping_div(*y)
                } else {
                    x.wrapping_rem(*y)
                }
            }
            Op::Power => (*x as f64).power(*y as f64) as i64,
            Op::BitLeftShift | Op::BitRightShift => {
                // Godot only refuses these when the operator saw other types
                // before. Otherwise it does what the processor does.
                if op == Op::BitLeftShift {
                    x.wrapping_shl(*y as u32)
                } else {
                    x.wrapping_shr(*y as u32)
                }
            }
            Op::BitAnd => x & y,
            Op::BitOr => x | y,
            Op::BitXor => x ^ y,
            _ => return Err(invalid()),
        }),
        (Int(_) | Float(_), Int(_) | Float(_)) => {
            let (x, y) = (a.to_float()?, b.to_float()?);
            Float(match op {
                Op::Power => x.power(y),
                _ => arithmetic(op, x, y).ok_or_else(invalid)?,
            })
        }
        (Str(x) | Name(x), Str(y) | Name(y)) if op == Op::Addition => text(format!("{x}{y}")),
        (Array(x), Array(y)) if op == Op::Addition => {
            let items = [x.items.borrow().clone(), y.items.borrow().clone()].concat();
            let same = match (&x.ty, &y.ty) {
                (Some(a), Some(b)) => a.same_as(b),
                _ => false,
            };
            Value::Array(Rc::new(Arr {
                items: items.into(),
                ty: same.then(|| x.ty.clone()).flatten(),
                ..Default::default()
            }))
        }
        (Packed(t, x), Packed(u, y)) if op == Op::Addition && t == u => {
            let items = [x.items.borrow().clone(), y.items.borrow().clone()].concat();
            Packed(
                *t,
                Rc::new(Arr {
                    items: items.into(),
                    ..Default::default()
                }),
            )
        }
        (Math(..) | Packed(..), Math(..) | Packed(..))
            if op == Op::Multiplication
                && let Some(product) = spatial::product(a, b)? =>
        {
            product
        }
        (Math(t, x), Math(u, y)) if t == u && by_parts(*t) => {
            if !vector(*t) && op == Op::Modulo {
                return Err(invalid());
            }
            let integers = components(*t).is_some_and(|c| c.1);
            let pairs = x.iter().zip(y.iter());
            let parts: Option<Result<Vec<_>>> = pairs
                .map(|(x, y)| match integers {
                    true => whole(op, *x as i32, *y as i64),
                    false => arithmetic(op, *x, *y).map(Ok),
                })
                .collect();
            math(*t, parts.ok_or_else(invalid)??)
        }
        (Math(t, x), Int(_) | Float(_))
            if matches!(op, Op::Multiplication | Op::Division | Op::Modulo) =>
        {
            let integers = components(*t).is_some_and(|c| c.1);
            if let (true, Int(y)) = (integers, b) {
                let parts = x.iter().map(|x| whole(op, *x as i32, *y));
                let parts: Option<Result<Vec<_>>> = parts.collect();
                return Ok(math(*t, parts.ok_or_else(invalid)??));
            }
            if op == Op::Modulo
                || matches!(t, T::Plane | T::Aabb | T::Rect2 | T::Rect2i | T::Projection)
            {
                return Err(invalid());
            }
            // Godot first rounds the scalar to the vector's precision.
            let y = match b {
                Int(y) => *y as f32,
                b => b.to_float()? as f32,
            };
            let y = match op {
                Op::Division => {
                    if integers {
                        by_zero(op, b.to_float()?)?;
                    }
                    y
                }
                _ => y,
            };
            math(
                real(*t),
                x.iter().map(|x| {
                    let x = *x as f32;
                    f64::from(match op {
                        // By the inverse, and not by the number.
                        Op::Division if *t == T::Quaternion => x * (1. / y),
                        Op::Division => x / y,
                        _ => x * y,
                    })
                }),
            )
        }
        (Int(_) | Float(_), Math(t, _)) if op == Op::Multiplication && by_parts(*t) => {
            binary(op, b, a)?
        }
        _ => return Err(invalid()),
    })
}

/// The types whose sums and products go component by component.
fn by_parts(t: T) -> bool {
    vector(t) || matches!(t, T::Color | T::Quaternion)
}
/// An operation on a component of an integer vector. `None` without it.
fn whole(op: Op, x: i32, y: i64) -> Option<Result<f64>> {
    let by = y as i32;
    Some(Ok(f64::from(match op {
        Op::Addition => x.wrapping_add(by),
        Op::Subtraction => x.wrapping_sub(by),
        Op::Multiplication => x.wrapping_mul(by),
        Op::Division | Op::Modulo => {
            if let Err(e) = by_zero(op, y as f64) {
                return Some(Err(e));
            }
            if by == 0 {
                return Some(Err(anyhow::anyhow!("dividing by {y} is unsupported")));
            }
            match op {
                Op::Division => x.wrapping_div(by),
                _ => x.wrapping_rem(by),
            }
        }
        _ => return None,
    })))
}

fn by_zero(op: Op, by: f64) -> Result<()> {
    let name = if op == Op::Division {
        "Division"
    } else {
        "Modulo"
    };
    demand!(
        by != 0.,
        "{name} by zero error in operator '{}'.",
        symbol(op)
    );
    Ok(())
}

pub fn negate(v: &Value) -> Result<Value> {
    Ok(match v {
        Value::Int(i) => Value::Int(i.wrapping_neg()),
        Value::Float(f) => Value::Float(-f),
        Value::Math(T::Color, c) => math(T::Color, c.iter().map(|c| 1. - c)),
        Value::Math(t, c) if vector(*t) || matches!(t, T::Quaternion | T::Plane) => {
            math(*t, c.iter().map(|c| -c))
        }
        _ => return Err(invalid_unary("unary-", v)),
    })
}

/// The `in` operator, where there is one.
fn contains(container: &Value, item: &Value) -> Result<Option<bool>> {
    Ok(Some(match container {
        Value::Array(a) | Value::Packed(_, a) => a.items.borrow().iter().any(|v| v.found(item)),
        Value::Dict(d) => d.map.borrow().contains_key(&item.key()),
        Value::Str(s) | Value::Name(s) => match item {
            Value::Str(item) | Value::Name(item) => s.contains(&**item),
            _ => return Ok(None),
        },
        Value::Object(_) => match item {
            Value::Str(item) | Value::Name(item) => match super::vm::get_member(container, item) {
                Ok(_) => true,
                Err(e) if e.is::<faults::Fault>() => false,
                Err(e) => return Err(e),
            },
            _ => return Ok(None),
        },
        _ => return Ok(None),
    }))
}

/// `<` and its relatives. `None` when the types have no order.
fn compare(a: &Value, b: &Value) -> Option<Option<Ordering>> {
    use Value::*;
    Some(match (a, b) {
        (Int(a), Int(b)) => Some(a.cmp(b)),
        (Bool(a), Bool(b)) => Some(a.cmp(b)),
        (Int(_) | Float(_), Int(_) | Float(_)) => {
            a.to_float().ok()?.partial_cmp(&b.to_float().ok()?)
        }
        (Str(a) | Name(a), Str(b) | Name(b)) => Some(a.chars().cmp(b.chars())),
        (Math(t, a), Math(u, b)) if t == u && (vector(*t) || *t == T::Color) => {
            a.iter().partial_cmp(b.iter())
        }
        (Array(a), Array(b)) => {
            let (a, b) = (a.items.borrow(), b.items.borrow());
            for (a, b) in a.iter().zip(b.iter()) {
                match compare(a, b)? {
                    Some(Ordering::Equal) => {}
                    order => return Some(order),
                }
            }
            Some(a.len().cmp(&b.len()))
        }
        _ => return None,
    })
}

/// The order `sort` uses: by value, then by type when values have no order.
pub fn order(a: &Value, b: &Value) -> Result<bool> {
    Ok(match compare(a, b) {
        Some(order) => order == Some(Ordering::Less),
        None => (a.kind() as u8) < (b.kind() as u8),
    })
}

/// A stable sort whose comparison can fail. `less` may come from a script and
/// contradict itself, which the standard sorts are allowed to panic on.
pub fn sort<I: Clone>(items: &mut [I], mut less: impl FnMut(&I, &I) -> Result<bool>) -> Result<()> {
    let mut width = 1;
    while width < items.len() {
        for run in items.chunks_mut(width * 2) {
            if run.len() <= width {
                continue;
            }
            let (left, right) = (run[..width].to_vec(), run[width..].to_vec());
            let (mut i, mut j) = (0, 0);
            for slot in run.iter_mut() {
                let take_right = i == left.len() || (j < right.len() && less(&right[j], &left[i])?);
                *slot = if take_right {
                    j += 1;
                    right[j - 1].clone()
                } else {
                    i += 1;
                    left[i - 1].clone()
                };
            }
        }
        width *= 2;
    }
    Ok(())
}

/// Where a member sits among the components of a math value.
fn member(t: T, name: &str) -> Option<(usize, usize, T)> {
    let axis = |names: &str| {
        names
            .find(name)
            .filter(|_| name.len() == 1)
            .map(|i| (i, 1, T::Float))
    };
    match t {
        T::Vector2 | T::Vector2i => axis("xy"),
        T::Vector3 | T::Vector3i => axis("xyz"),
        T::Vector4 | T::Vector4i | T::Quaternion => axis("xyzw"),
        T::Color => axis("rgba"),
        T::Plane => match name {
            "normal" => Some((0, 3, T::Vector3)),
            _ => axis("xyzd"),
        },
        T::Rect2 | T::Rect2i => {
            let t = if t == T::Rect2 {
                T::Vector2
            } else {
                T::Vector2i
            };
            match name {
                "position" => Some((0, 2, t)),
                "size" => Some((2, 2, t)),
                _ => None,
            }
        }
        T::Aabb => match name {
            "position" => Some((0, 3, T::Vector3)),
            "size" => Some((3, 3, T::Vector3)),
            _ => None,
        },
        T::Transform2D => match name {
            "x" => Some((0, 2, T::Vector2)),
            "y" => Some((2, 2, T::Vector2)),
            "origin" => Some((4, 2, T::Vector2)),
            _ => None,
        },
        T::Basis => axis("xyz").map(|(i, ..)| (i * 3, 3, T::Vector3)),
        T::Transform3D => match name {
            "basis" => Some((0, 9, T::Basis)),
            "origin" => Some((9, 3, T::Vector3)),
            _ => None,
        },
        T::Projection => axis("xyzw").map(|(i, ..)| (i * 4, 4, T::Vector4)),
        _ => None,
    }
}

fn scalar(t: T, f: f64) -> Value {
    if components(t).is_some_and(|c| c.1) {
        Value::Int(f as i64)
    } else {
        Value::Float(f)
    }
}

pub fn get_part(t: T, c: &[f64], name: &str) -> Option<Value> {
    if let ("end", T::Rect2 | T::Rect2i | T::Aabb) = (name, t) {
        let half = c.len() / 2;
        let (_, _, sub) = member(t, "size")?;
        return Some(math(sub, (0..half).map(|i| c[i] + c[i + half])));
    }
    let Some((at, len, sub)) = member(t, name) else {
        let parts = (t == T::Color).then(|| std::array::from_fn(|i| c[i] as f32));
        return colors::get(parts?, name);
    };
    Some(match len {
        1 => scalar(t, c[at]),
        _ => math(sub, c[at..at + len].iter().copied()),
    })
}

/// Writes a member. `None` when there is none, or for a value of another type.
pub fn set_part(t: T, c: &[f64], name: &str, value: Value) -> Result<Option<Value>> {
    if let ("end", T::Rect2 | T::Rect2i | T::Aabb) = (name, t) {
        let half = c.len() / 2;
        return Ok(match &value {
            Value::Math(given, end) if member(t, "size").is_some_and(|m| m.2 == *given) => {
                let size = (0..half).map(|i| end[i] - c[i]);
                Some(math(t, c[..half].iter().copied().chain(size)))
            }
            _ => None,
        });
    }
    let Some((at, len, sub)) = member(t, name) else {
        if t != T::Color || !matches!(value, Value::Int(_) | Value::Float(_)) {
            return Ok(None);
        }
        let set = colors::set(std::array::from_fn(|i| c[i] as f32), name, &value)?;
        return Ok(set.map(|c| vectors::value(t, c)));
    };
    let mut parts = c.to_vec();
    match value {
        Value::Math(given, new) if len > 1 && given == sub => {
            parts[at..at + len].copy_from_slice(&new);
        }
        Value::Int(_) | Value::Float(_) if len == 1 => parts[at] = value.to_float()?,
        _ => return Ok(None),
    }
    Ok(Some(math(t, parts)))
}

/// Where a number points in a list, if it isn't out of bounds.
pub fn position(index: &Value, len: usize) -> Option<usize> {
    let i = match index {
        Value::Int(i) => *i,
        Value::Float(f) => *f as i64,
        _ => return None,
    };
    let at = if i < 0 { i + len as i64 } else { i };
    usize::try_from(at).ok().filter(|at| *at < len)
}

/// The name an index on a vector or transform stands for.
fn part_name(t: T, index: &Value) -> Option<String> {
    if let Some(s) = index.as_text() {
        return Some(s.to_string());
    }
    let names: &str = match t {
        T::Color => "rgba",
        T::Transform2D => return Some(["x", "y", "origin"][position(index, 3)?].into()),
        _ => "xyzw",
    };
    let size = match t {
        T::Basis => 3,
        T::Projection | T::Quaternion | T::Color => 4,
        _ if vector(t) => components(t).map_or(0, |c| c.0),
        _ => 0,
    };
    Some(names[position(index, size)?..][..1].into())
}
/// Whether a number can index this.
fn has_indexes(base: &Value) -> bool {
    match base {
        Value::Array(_) | Value::Packed(..) | Value::Str(_) => true,
        Value::Math(t, _) => {
            vector(*t)
                || matches!(
                    t,
                    T::Color | T::Quaternion | T::Transform2D | T::Basis | T::Projection
                )
        }
        _ => false,
    }
}
/// An index or a key as errors quote it.
fn quoted(index: &Value) -> Result<String> {
    let s = index.show()?;
    Ok(if s.is_empty() {
        format!("of type '{}'", index.described())
    } else {
        format!("'{s}'")
    })
}
fn number(index: &Value) -> bool {
    matches!(index, Value::Int(_) | Value::Float(_))
}

/// A part of a PackedDataContainer has elements, and no members by index.
fn is_packed_part(base: &Value) -> bool {
    matches!(base, Value::Object(o) if &*o.native == "PackedDataContainerRef")
}

/// Reads an element. `direct` when the analyzer knows that the base has
/// indexes and that this is one: Godot then has another error.
pub fn index(base: &Value, index: &Value, direct: bool) -> Result<Value> {
    let found = match base {
        Value::Array(a) | Value::Packed(_, a) => {
            let items = a.items.borrow();
            position(index, items.len()).map(|at| items[at].clone())
        }
        Value::Dict(d) => d.get(index),
        Value::Str(s) => {
            let chars: Vec<char> = s.chars().collect();
            position(index, chars.len()).map(|at| text(chars[at].to_string()))
        }
        Value::Math(t, c) => part_name(*t, index).and_then(|name| get_part(*t, c, &name)),
        Value::Object(o)
            if matches!(o.native_data, Native::Packed(_))
                && let Some(packed) = o.packed()?
                && let Some(found) = packed.get(index)? =>
        {
            Some(found)
        }
        Value::Object(_) | Value::Class(_) | Value::Native(_)
            if !is_packed_part(base)
                && let Some(name) = index.as_text() =>
        {
            return super::vm::get_member(base, &name);
        }
        _ => None,
    };
    if let Some(found) = found {
        return Ok(found);
    }
    let (at, on) = (quoted(index)?, base.described());
    demand!(
        !has_indexes(base) || !number(index) || !direct,
        "Out of bounds get index {at} (on base: '{on}')"
    );
    demand!(
        !has_indexes(base) || !number(index),
        "Invalid access of index {at} on a base object of type: '{on}'."
    );
    fault!("Invalid access to property or key {at} on a base object of type '{on}'.")
}

/// Writes an element. Gives back the new base when it is not shared.
pub fn set_index(base: &Value, index: &Value, value: Value, direct: bool) -> Result<Option<Value>> {
    let given = value.described();
    let mut out_of_bounds = false;
    let written = match base {
        Value::Array(a) | Value::Packed(_, a) => {
            demand!(
                !a.readonly.get(),
                "Invalid assignment on read-only value (on base: '{}').",
                base.described()
            );
            let at = position(index, a.items.borrow().len());
            out_of_bounds = at.is_none() && number(index);
            let value = match base {
                _ if at.is_none() => None,
                Value::Packed(t, _) => {
                    let element = packed_element(*t).0;
                    let fits = match element {
                        T::Int | T::Float => number(&value),
                        _ => value.kind() == element,
                    };
                    fits.then(|| a.element(Some(*t), value)).transpose()?
                }
                // The error of an element of another type isn't the script's.
                _ => match a.validated(value, "set")? {
                    None => return Ok(None),
                    value => value,
                },
            };
            match (at, value) {
                (Some(at), Some(value)) => {
                    let old = std::mem::replace(&mut a.items.borrow_mut()[at], value);
                    drop(old);
                    true
                }
                _ => false,
            }
        }
        Value::Dict(d) => d.put_from_script(index.clone(), value)?,
        Value::Math(t, c) => {
            let name = part_name(*t, index);
            out_of_bounds = name.is_none() && number(index) && has_indexes(base);
            let new = match name {
                Some(name) => set_part(*t, c, &name, value)?,
                None => None,
            };
            if new.is_some() {
                return Ok(new);
            }
            false
        }
        Value::Object(_) | Value::Class(_) if let Some(name) = index.as_text() => {
            return super::vm::set_member(base, &name, value);
        }
        Value::Str(_) if number(index) => bail!("writing a character of a String is unsupported"),
        _ => false,
    };
    if written {
        return Ok(None);
    }
    let (at, on) = (quoted(index)?, base.described());
    demand!(
        !out_of_bounds || !direct,
        "Out of bounds set index {at} (on base: '{on}')"
    );
    demand!(
        !out_of_bounds,
        "Invalid assignment of index {at} (on base: '{on}') with value of type '{given}'."
    );
    fault!(
        "Invalid assignment of property or key {at} with value of type '{given}' on a base object \
         of type '{on}'."
    )
}

pub fn constant(t: T, name: &str) -> Option<Value> {
    let size = components(t).map_or(0, |c| c.0);
    let direction = |parts: &[f64]| Some(math(t, parts.iter().copied()));
    if t == T::Color {
        return super::colors::named(name).map(hex_color);
    }
    match (t, name) {
        (_, "ZERO") if vector(t) => Some(math(t, vec![0.; size])),
        (_, "ONE") if vector(t) => Some(math(t, vec![1.; size])),
        (_, "INF") if vector(t) => Some(math(t, vec![f64::INFINITY; size])),
        (_, "MIN") if vector(t) => Some(math(t, vec![i32::MIN as f64; size])),
        (_, "MAX") if vector(t) => Some(math(t, vec![i32::MAX as f64; size])),
        (
            T::Transform2D | T::Transform3D | T::Basis | T::Projection | T::Quaternion,
            "IDENTITY",
        ) => Some(default(t)),
        (T::Projection, "ZERO") => direction(&[0.; 16]),
        (T::Basis | T::Transform3D, "FLIP_X" | "FLIP_Y" | "FLIP_Z") => {
            let Value::Math(_, whole) = default(t) else {
                return None;
            };
            let flipped = match name {
                "FLIP_X" => 0,
                "FLIP_Y" => 4,
                _ => 8,
            };
            let parts = whole.iter().enumerate();
            Some(math(
                t,
                parts.map(|(i, c)| if i == flipped { -1. } else { *c }),
            ))
        }
        (T::Plane, "PLANE_YZ") => direction(&[1., 0., 0., 0.]),
        (T::Plane, "PLANE_XZ") => direction(&[0., 1., 0., 0.]),
        (T::Plane, "PLANE_XY") => direction(&[0., 0., 1., 0.]),
        (T::Transform2D, "FLIP_X") => direction(&[-1., 0., 0., 1., 0., 0.]),
        (T::Transform2D, "FLIP_Y") => direction(&[1., 0., 0., -1., 0., 0.]),
        (T::Vector2 | T::Vector2i, "LEFT") => direction(&[-1., 0.]),
        (T::Vector2 | T::Vector2i, "RIGHT") => direction(&[1., 0.]),
        (T::Vector2 | T::Vector2i, "UP") => direction(&[0., -1.]),
        (T::Vector2 | T::Vector2i, "DOWN") => direction(&[0., 1.]),
        (T::Vector3, "MODEL_RIGHT") | (T::Vector3 | T::Vector3i, "LEFT") => {
            direction(&[-1., 0., 0.])
        }
        (T::Vector3, "MODEL_LEFT") | (T::Vector3 | T::Vector3i, "RIGHT") => {
            direction(&[1., 0., 0.])
        }
        (T::Vector3, "MODEL_TOP") | (T::Vector3 | T::Vector3i, "UP") => direction(&[0., 1., 0.]),
        (T::Vector3, "MODEL_BOTTOM") | (T::Vector3 | T::Vector3i, "DOWN") => {
            direction(&[0., -1., 0.])
        }
        (T::Vector3, "MODEL_REAR") | (T::Vector3 | T::Vector3i, "FORWARD") => {
            direction(&[0., 0., -1.])
        }
        (T::Vector3, "MODEL_FRONT") | (T::Vector3 | T::Vector3i, "BACK") => {
            direction(&[0., 0., 1.])
        }
        _ => None,
    }
}

fn hex_color(hex: u32) -> Value {
    vectors::value(T::Color, colors::hex(hex.to_be_bytes()))
}

/// The element type the long constructors of containers describe.
fn element(kind: &Value, class: &Value, script: &Value) -> Result<DataType> {
    let source = TypeSource::AnnotatedExplicit;
    if let Value::Class(class) = script {
        return Ok(class.instance_type());
    }
    let (kind, _) = ALL_VARIANT_TYPES
        .get(usize::try_from(kind.to_int()?)?)
        .context("invalid type")?;
    Ok(match kind {
        T::Nil => DataType {
            kind: TypeKind::Variant,
            type_source: source,
            ..Default::default()
        },
        T::Object => DataType::native(&class.to_text()?, source),
        kind => DataType::builtin(*kind, source),
    })
}

/// Whether Godot has a constructor for these arguments.
pub fn constructible(t: T, args: &[Value]) -> Result<()> {
    let known = engine().builtins.get(t.name()).is_some_and(|b| {
        b.constructors.iter().any(|types| {
            types.len() == args.len()
                && types
                    .iter()
                    .zip(args)
                    .all(|(ty, v)| convertible(v.kind(), T::from_name(ty).unwrap_or(T::Nil)))
        })
    });
    if !known {
        return Err(faults::call(CallFaultKind::NoMethod, args.len()));
    }
    Ok(())
}

pub fn construct(t: T, args: Vec<Value>) -> Result<Value> {
    let invalid = || {
        let kinds: Vec<_> = args.iter().map(|a| a.kind().name()).collect();
        anyhow::anyhow!(
            "No constructor of \"{}\" matches ({}).",
            t.name(),
            kinds.join(", ")
        )
    };
    if args.is_empty() {
        return Ok(default(t));
    }
    if let [v] = args.as_slice() {
        if v.kind() == t && t != T::Array {
            return Ok(v.clone());
        }
        match (t, v) {
            (T::Array, Value::Array(_)) => return Ok(v.clone()),
            (T::String, _) => return v.show().map(text),
            (T::StringName | T::NodePath, _) => {
                let s = v.to_text()?;
                return Ok(if t == T::StringName {
                    Value::Name(s)
                } else {
                    Value::Path(s)
                });
            }
            (T::Int, Value::Str(s)) => return Ok(Value::Int(super::builtins::to_int(s))),
            (T::Float, Value::Str(s)) => return Ok(Value::Float(super::builtins::to_float(s))),
            (T::Color, Value::Str(s)) => {
                return Ok(vectors::value(t, colors::from_text(s)?));
            }
            (T::Rid, Value::Object(_) | Value::Nil) => return Ok(Value::Empty(T::Rid)),
            (T::Basis, Value::Math(T::Quaternion, _)) => {
                return Ok(spatial::basis_of(vectors::parts(v)?).to_value());
            }
            (T::Quaternion, Value::Math(T::Basis, _)) => {
                let basis = Basis::from_value(v)?;
                return Ok(vectors::value(t, spatial::quaternion_of(&basis)));
            }
            (T::Plane, Value::Math(T::Vector3, n)) => {
                return Ok(math(t, [n[0], n[1], n[2], 0.]));
            }
            (T::Transform3D, Value::Math(T::Quaternion, _)) => {
                let basis = construct(T::Basis, args)?;
                return construct(t, vec![basis]);
            }
            // By columns, the origin last.
            (
                T::Transform3D,
                Value::Math(from @ (T::Transform2D | T::Basis | T::Projection), c),
            ) => {
                let (size, columns) = match from {
                    T::Transform2D => (2, [0, 1, 3, 2]),
                    T::Basis => (3, [0, 1, 2, 3]),
                    _ => (4, [0, 1, 2, 3]),
                };
                let part = |column: usize, i: usize| {
                    let given = (i < size)
                        .then(|| c.get(columns[column] * size + i))
                        .flatten();
                    let default = f64::from(column == i);
                    given.copied().unwrap_or(default)
                };
                return Ok(math(t, (0..12).map(|i| part(i / 3, i % 3))));
            }
            (T::Transform2D, Value::Math(T::Transform3D, c)) => {
                return Ok(math(t, [0, 1, 3, 4, 9, 10].map(|i| c[i])));
            }
            (T::Projection, Value::Math(T::Transform3D, c)) => {
                let part = |i: usize| match i % 4 {
                    3 => f64::from(i == 15),
                    row => c[i / 4 * 3 + row],
                };
                return Ok(math(t, (0..16).map(part)));
            }
            _ if components(t).is_none() || matches!(v, Value::Math(..)) => {
                return v.clone().cast(t).map_err(|_| invalid());
            }
            _ => {}
        }
    }
    match (t, args.as_slice()) {
        (T::Array, [items, kind, class, script]) => {
            let element = element(kind, class, script)?;
            let made = Arr {
                ty: Some(element).filter(super::value::typed).map(Into::into),
                ..Default::default()
            };
            made.assign(items)?;
            return Ok(Value::Array(made.into()));
        }
        (T::Dictionary, [pairs, k, k_class, k_script, v, v_class, v_script]) => {
            let types = [
                element(k, k_class, k_script)?,
                element(v, v_class, v_script)?,
            ];
            let made = Dict {
                ty: Some(types)
                    .filter(|types| types.iter().any(super::value::typed))
                    .map(Into::into),
                ..Default::default()
            };
            let Value::Dict(pairs) = pairs else {
                bail!("expected a dictionary")
            };
            made.assign(pairs)?;
            return Ok(Value::Dict(made.into()));
        }
        (T::Callable, [object, name]) => {
            return Ok(Value::Callable(Rc::new(super::value::Callable::Method(
                object.clone(),
                name.to_text()?,
            ))));
        }
        (T::Signal, [Value::Object(o), name]) => {
            return Ok(Value::Signal(o.clone(), name.to_text()?));
        }
        (T::Color, [Value::Math(T::Color, c), a]) => {
            return Ok(math(t, [c[0], c[1], c[2], a.to_float()?]));
        }
        (T::Color, [Value::Str(s), a]) => {
            let [r, g, b, _] = colors::from_text(s)?;
            return Ok(vectors::value(t, [r, g, b, a.to_float()? as f32]));
        }
        (T::Transform2D, [angle, Value::Math(T::Vector2, o)]) => {
            let angle = angle.to_float()? as f32;
            let (sin, cos) = (f64::from(angle.sine()), f64::from(angle.cosine()));
            return Ok(math(t, [cos, sin, -sin, cos, o[0], o[1]]));
        }
        (T::Transform2D, [angle, scale @ Value::Math(..), skew, origin]) => {
            let (angle, skew) = (angle.to_float()? as f32, skew.to_float()? as f32);
            let (scale, origin) = (space::to_vector2(scale)?, space::to_vector2(origin)?);
            return Ok(Transform2::from_parts(angle, scale, skew, origin).to_value());
        }
        (T::Basis, [axis, angle]) => {
            let angle = angle.to_float()? as f32;
            return Ok(Basis::from_axis(space::to_vector3(axis)?, angle)?.to_value());
        }
        (T::Quaternion, [from, to @ Value::Math(..)]) => {
            let (from, to) = (space::to_vector3(from)?, space::to_vector3(to)?);
            return Ok(vectors::value(t, spatial::quaternion_between(from, to)?));
        }
        (T::Quaternion, [axis, angle]) => {
            let (axis, angle) = (space::to_vector3(axis)?, angle.to_float()? as f32);
            return Ok(vectors::value(
                t,
                spatial::quaternion_from_axis(axis, angle),
            ));
        }
        (T::Plane, [normal, point @ Value::Math(..)]) => {
            let (normal, point) = (space::to_vector3(normal)?, space::to_vector3(point)?);
            return Ok(vectors::value(t, spatial::plane_through(normal, point)));
        }
        (T::Plane, [a, b, c]) => {
            let [a, b, c] = [a, b, c].map(space::to_vector3);
            return Ok(vectors::value(t, spatial::plane_of_points(a?, b?, c?)));
        }
        _ => {}
    }
    let Some((size, _)) = components(t) else {
        return Err(invalid());
    };
    let mut parts = Vec::new();
    for arg in &args {
        match arg {
            Value::Math(_, c) => parts.extend(c.iter().copied()),
            v => parts.push(v.to_float().map_err(|_| invalid())?),
        }
    }
    if t == T::Color && parts.len() == 3 {
        parts.push(1.);
    }
    ensure!(parts.len() == size, invalid());
    Ok(math(t, parts))
}

/// `String.sprintf`, the `%` operator of strings.
fn format(f: &str, args: &[Value]) -> Result<String> {
    let mut out = String::new();
    let mut args = args.iter();
    let mut chars = f.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let (mut left, mut zeros, mut plus, mut unsigned) = (false, false, false, false);
        let (mut width, mut decimals, mut dot) = (0usize, 6usize, false);
        loop {
            let c = chars
                .next()
                .ok_or_else(|| faults::script("incomplete format"))?;
            let mut next = || {
                args.next()
                    .ok_or_else(|| faults::script("not enough arguments for format string"))
            };
            let pad = |s: String, sign: &str, zeros: bool| {
                let fill = width.saturating_sub(s.chars().count() + sign.len());
                let blank = " ".repeat(fill);
                if left {
                    format!("{sign}{s}{blank}")
                } else if zeros {
                    format!("{sign}{}{s}", "0".repeat(fill))
                } else {
                    format!("{blank}{sign}{s}")
                }
            };
            let sign = |negative: bool| match (negative, plus) {
                (true, _) => "-",
                (_, true) => "+",
                _ => "",
            };
            match c {
                '%' => out.push('%'),
                '-' => {
                    left = true;
                    continue;
                }
                '+' => {
                    plus = true;
                    continue;
                }
                'u' => {
                    unsigned = true;
                    continue;
                }
                '.' => {
                    dot = true;
                    decimals = 0;
                    continue;
                }
                '*' => {
                    let n = next()?;
                    demand!(number(n), "* wants number or vector");
                    let n = n.to_int()?.try_into()?;
                    if dot {
                        decimals = n;
                    } else {
                        width = n;
                    }
                    continue;
                }
                '0'..='9' => {
                    let digit = c as usize - '0' as usize;
                    if dot {
                        decimals = decimals * 10 + digit;
                    } else if digit == 0 && width == 0 {
                        zeros = true;
                    } else {
                        width = width * 10 + digit;
                    }
                    ensure!(width < 100_000 && decimals < 1000, "format too wide");
                    continue;
                }
                'd' | 'o' | 'x' | 'X' => {
                    let v = next()?;
                    demand!(number(v), "a number is required");
                    let n = v.to_int()?;
                    ensure!(!unsigned, "unsigned formats are unsupported");
                    let m = n.unsigned_abs();
                    let digits = match c {
                        'd' => m.to_string(),
                        'o' => format!("{m:o}"),
                        'x' => format!("{m:x}"),
                        _ => format!("{m:X}"),
                    };
                    out += &pad(digits, sign(n < 0), zeros);
                }
                'f' => {
                    let v = next()?;
                    demand!(number(v), "a number is required");
                    let n = v.to_float()?;
                    let digits = if n.is_finite() {
                        super::value::fixed(n.abs(), decimals.min(32))
                    } else {
                        super::value::num(n.abs(), 0)
                    };
                    out += &pad(digits, sign(n.is_sign_negative()), zeros && n.is_finite());
                }
                'v' => {
                    let Value::Math(t, parts) = next()? else {
                        fault!("%v requires a vector type (Vector2/3/4/2i/3i/4i)")
                    };
                    demand!(
                        vector(*t),
                        "%v requires a vector type (Vector2/3/4/2i/3i/4i)"
                    );
                    let parts: Vec<_> = parts
                        .iter()
                        .map(|n| {
                            let digits = super::value::fixed(n.abs(), decimals.min(32));
                            pad(digits, if *n < 0. { "-" } else { "" }, zeros)
                        })
                        .collect();
                    out += &format!("({})", parts.join(", "));
                }
                's' => out += &pad(next()?.show()?, "", false),
                'c' => {
                    let s = match next()? {
                        Value::Int(i) => char::from_u32((*i).try_into()?)
                            .context("invalid character")?
                            .to_string(),
                        Value::Str(s) => s.to_string(),
                        _ => String::new(),
                    };
                    demand!(
                        s.chars().count() == 1,
                        "%c requires number or single-character string"
                    );
                    out += &pad(s, "", false);
                }
                _ => fault!("unsupported format character"),
            }
            break;
        }
    }
    demand!(
        args.next().is_none(),
        "not all arguments converted during string formatting"
    );
    Ok(out)
}

/// The elements a `for` loop or a conversion takes from an array.
pub fn packed(t: T, items: Vec<Value>) -> Result<Value> {
    debug_assert!(packed_element(t).0 != T::Nil);
    array(items).cast(t)
}
