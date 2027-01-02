//! The methods of dictionaries.
use super::{
    builtins::element_type,
    faults::refused,
    lists::{int, same_type},
    ops, saver, sorting,
    typing::is_typed,
    value::{Arr, Dict, Value},
};
use anyhow::{Context, Result};
use gdanalyzer::types::DataType;
use std::rc::Rc;

/// The type of the keys, or of the values.
fn side(d: &Dict, i: usize) -> Option<&DataType> {
    d.ty.as_ref().map(|ty| &ty[i])
}

fn merge(d: &Dict, other: &Dict, overwrite: bool) -> Result<()> {
    let others: Vec<_> = other.map.borrow().values().cloned().collect();
    for (key, value) in others {
        let Some(key) = d.validated(0, key, "merge")? else {
            break;
        };
        let Some(value) = d.validated(1, value, "merge")? else {
            break;
        };
        if overwrite || d.get(&key).is_none() {
            d.set(key, value)?;
        }
    }
    Ok(())
}

pub fn method(v: &Value, name: &str, args: &[Value]) -> Result<Option<Value>> {
    let Value::Dict(d) = v else {
        return Ok(None);
    };
    let other = || match args.first() {
        Some(Value::Dict(other)) => Ok(other),
        _ => anyhow::bail!("expected a Dictionary"),
    };
    let flag = |at: usize| args.get(at).is_some_and(Value::truthy);
    // The key as the dictionary has it, or what the method gives without one.
    macro_rules! key {
        ($doing:expr, $without:expr) => {
            match d.validated(0, args[0].clone(), $doing)? {
                Some(key) => key,
                None => return Ok(Some($without)),
            }
        };
    }
    let locked = || {
        refused(
            Some(Value::Nil),
            "Condition \"_p->read_only\" is true.",
            "Dictionary is in read-only state.",
        )
    };
    let default = || args.get(1).cloned().unwrap_or_default();
    Ok(Some(match name {
        "size" => Value::Int(d.map.borrow().len() as i64),
        "is_empty" => Value::Bool(d.map.borrow().is_empty()),
        "keys" | "values" => {
            let values = name == "values";
            let map = d.map.borrow();
            let items = map
                .values()
                .map(|(k, v)| if values { v } else { k })
                .cloned()
                .collect::<Vec<_>>();
            let ty = side(d, usize::from(values)).filter(|ty| is_typed(Some(ty)));
            Value::Array(Rc::new(Arr {
                items: items.into(),
                ty: ty.cloned().map(Rc::new),
                ..Default::default()
            }))
        }
        "has" => Value::Bool(d.get(&key!("use 'has'", Value::Bool(false))).is_some()),
        "has_all" => {
            for key in args[0].items().context("expected an Array")? {
                let Some(key) = d.validated(0, key, "use 'has_all'")? else {
                    return Ok(Some(Value::Bool(false)));
                };
                if d.get(&key).is_none() {
                    return Ok(Some(Value::Bool(false)));
                }
            }
            Value::Bool(true)
        }
        "get" => d.get(&key!("get", default())).unwrap_or_else(default),
        "get_or_add" => {
            let key = key!("get_or_add", default());
            if let Some(value) = d.get(&key) {
                return Ok(Some(value));
            }
            let Some(value) = d.validated(1, default(), "add")? else {
                return Ok(Some(default()));
            };
            // Without a word when it can't change.
            if !d.readonly.get() {
                d.set(key, value.clone())?;
            }
            value
        }
        "set" => Value::Bool(d.put(args[0].clone(), args[1].clone())?),
        "erase" => {
            let key = key!("erase", Value::Bool(false));
            if d.readonly.get() {
                return refused(
                    Some(Value::Bool(false)),
                    "Condition \"_p->read_only\" is true. Returning: false",
                    "Dictionary is in read-only state.",
                );
            }
            let gone = d.map.borrow_mut().shift_remove(&key.key());
            Value::Bool(gone.is_some())
        }
        "clear" | "sort" | "merge" if d.readonly.get() => return locked(),
        "clear" => {
            drop(d.map.take());
            Value::Nil
        }
        "sort" => {
            let entries: Vec<_> = d.map.borrow().clone().into_iter().collect();
            let sorted = sorting::sort_list(entries, |(_, (a, _)), (_, (b, _))| ops::less(a, b))?;
            d.map.replace(sorted.into_iter().collect());
            Value::Nil
        }
        "merge" => {
            merge(d, other()?, flag(1))?;
            Value::Nil
        }
        "merged" => {
            let copy = saver::duplicate_value(v, None)?;
            if let Value::Dict(copy) = &copy {
                merge(copy, other()?, flag(1))?;
            }
            copy
        }
        "find_key" => {
            let Some(value) = d.validated(1, args[0].clone(), name)? else {
                return Ok(Some(Value::Nil));
            };
            let map = d.map.borrow();
            let found = map.values().find(|(_, v)| v.hash_compare(&value));
            found.map_or(Value::Nil, |(key, _)| key.clone())
        }
        "duplicate" => saver::duplicate_value(v, flag(0).then_some(0))?,
        "duplicate_deep" => saver::duplicate_value(v, Some(int(args, 0, 1)?))?,
        "assign" => {
            d.assign(other()?)?;
            Value::Nil
        }
        "is_read_only" => Value::Bool(d.readonly.get()),
        "make_read_only" => {
            d.readonly.set(true);
            Value::Nil
        }
        "hash" => Value::Int(v.hash()?.into()),
        "recursive_equal" => {
            let depth = int(args, 1, 0)?;
            Value::Bool(Value::equal_entries(d, other()?, depth))
        }
        "is_typed" => Value::Bool(is_typed(side(d, 0)) || is_typed(side(d, 1))),
        "is_typed_key" => Value::Bool(is_typed(side(d, 0))),
        "is_typed_value" => Value::Bool(is_typed(side(d, 1))),
        "is_same_typed" | "is_same_typed_key" | "is_same_typed_value" => {
            let same = |i| same_type(side(d, i), side(other()?, i));
            Value::Bool(match name {
                "is_same_typed_key" => same(0)?,
                "is_same_typed_value" => same(1)?,
                _ => same(0)? && same(1)?,
            })
        }
        _ => {
            for (i, prefix) in ["get_typed_key_", "get_typed_value_"].iter().enumerate() {
                if let Some(what) = name.strip_prefix(prefix) {
                    return element_type(side(d, i), what).map(Some);
                }
            }
            return Ok(None);
        }
    }))
}
