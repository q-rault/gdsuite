//! The text of values, as `var_to_str` and the text files of Godot have it:
//! `VariantWriter`, in `core/variant/variant_parser.cpp`.
use super::{
    faults::report,
    grisu, ops, system,
    value::{
        Value, components, escape, escape_multiline, num, packed_element, rows, type_name, typed,
    },
    vm,
};
use anyhow::{Result, bail, ensure};
use gdanalyzer::{
    engine::engine,
    types::{DataType, TypeKind, VariantType as T},
};

/// How deep a value is written.
const MAX_RECURSION: usize = 100;

/// How a file names a resource or a script.
pub type Encode<'a> = &'a dyn Fn(&Value) -> Result<String>;

pub struct Writer<'a> {
    /// Whether older versions of Godot 4 can read the text.
    pub compat: bool,
    pub encode: Option<Encode<'a>>,
}

/// `var_to_str`.
pub fn var_to_str(value: &Value) -> Result<String> {
    let writer = Writer {
        compat: true,
        encode: None,
    };
    writer.text(value)
}

/// `StringLikeVariantOrder`: by type, but for texts, then by value.
fn key_order(a: &Value, b: &Value) -> Result<bool> {
    let is_text = |v: &Value| matches!(v.kind(), T::String | T::StringName);
    match a.kind() == b.kind() || is_text(a) && is_text(b) {
        true => ops::order(a, b),
        false => Ok((a.kind() as u8) < (b.kind() as u8)),
    }
}

impl Writer<'_> {
    pub fn text(&self, value: &Value) -> Result<String> {
        let mut out = String::new();
        self.write(value, 0, &mut out)?;
        Ok(out)
    }

    /// `rtos_fix`.
    fn real(&self, n: f64) -> String {
        match n {
            0. => "0".into(),
            f64::NEG_INFINITY if self.compat => "inf_neg".into(),
            n if n.is_finite() => grisu::text(n),
            n => num(n, 0),
        }
    }

    fn container(&self, ty: &DataType) -> Result<String> {
        if !matches!(ty.kind, TypeKind::Script | TypeKind::Class) {
            return Ok(type_name(ty));
        }
        let class = vm::class_of(ty)?;
        if let Some(encode) = self.encode {
            return encode(&Value::Class(class));
        }
        let path = class.resource_path();
        ensure!(
            !path.is_empty() && !system::file_exists(&format!("{path}.uid"))?,
            "text of a container of {} is unsupported",
            type_name(ty)
        );
        Ok(format!("Resource(\"{}\")", escape_multiline(path)))
    }

    fn list(&self, items: &[Value], depth: usize, out: &mut String) -> Result<()> {
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            self.write(item, depth, out)?;
        }
        Ok(())
    }

    fn write(&self, value: &Value, depth: usize, out: &mut String) -> Result<()> {
        // Godot writes nothing in what is deeper, and says so.
        let too_deep = depth > MAX_RECURSION;
        if too_deep && matches!(value, Value::Array(_) | Value::Dict(_) | Value::Object(_)) {
            report("Max recursion reached", "");
        }
        match value {
            Value::Nil => out.push_str("null"),
            Value::Bool(_) | Value::Int(_) => *out += &value.show()?,
            Value::Float(f) => {
                let s = self.real(*f);
                *out += &s;
                if f.is_finite() && !s.contains(['.', 'e']) {
                    out.push_str(".0");
                }
            }
            Value::Str(s) => *out += &format!("\"{}\"", escape_multiline(s)),
            Value::Name(s) => *out += &format!("&\"{}\"", escape(s)),
            Value::Path(s) => *out += &format!("NodePath(\"{}\")", escape(s)),
            Value::Math(t, c) => {
                let c = match t {
                    T::Basis | T::Transform3D => rows(c),
                    _ => c.to_vec(),
                };
                let parts: Vec<_> = match components(*t) {
                    Some((_, true)) => c.iter().map(f64::to_string).collect(),
                    _ => c.iter().map(|f| self.real(*f)).collect(),
                };
                *out += &format!("{}({})", t.name(), parts.join(", "));
            }
            Value::Array(a) => {
                let ty = a.ty.as_ref().filter(|ty| typed(ty));
                if let Some(ty) = ty {
                    *out += &format!("Array[{}](", self.container(ty)?);
                }
                out.push('[');
                if !too_deep {
                    self.list(&a.items.borrow(), depth + 1, out)?;
                }
                out.push(']');
                if ty.is_some() {
                    out.push(')');
                }
            }
            Value::Packed(t, a) => {
                let items = a.items.borrow();
                let parts: Vec<String> = match packed_element(*t).0 {
                    T::Int if *t == T::PackedByteArray && !self.compat && !items.is_empty() => {
                        vec![format!("\"{}\"", base64(&super::builtins::bytes(value)?))]
                    }
                    T::Float => (items.iter())
                        .map(|v| Ok(self.real(v.to_float()?)))
                        .collect::<Result<_>>()?,
                    T::Int => items.iter().map(Value::show).collect::<Result<_>>()?,
                    T::String => (items.iter())
                        .map(|v| Ok(format!("\"{}\"", escape(&v.to_text()?))))
                        .collect::<Result<_>>()?,
                    _ => (items.iter())
                        .flat_map(|v| match v {
                            Value::Math(_, c) => c.iter().map(|f| self.real(*f)).collect(),
                            _ => vec![],
                        })
                        .collect(),
                };
                *out += &format!("{}({})", t.name(), parts.join(", "));
            }
            Value::Dict(d) => {
                let ty = d.ty.as_ref().filter(|ty| ty.iter().any(typed));
                if let Some(ty) = ty {
                    let (key, value) = (self.container(&ty[0])?, self.container(&ty[1])?);
                    *out += &format!("Dictionary[{key}, {value}](");
                }
                let mut pairs: Vec<_> = d.map.borrow().values().cloned().collect();
                ops::sort(&mut pairs, |(a, _), (b, _)| key_order(a, b))?;
                out.push('{');
                if !too_deep && !pairs.is_empty() {
                    for (i, (key, value)) in pairs.iter().enumerate() {
                        out.push_str(if i > 0 { ",\n" } else { "\n" });
                        self.write(key, depth + 1, out)?;
                        out.push_str(": ");
                        self.write(value, depth + 1, out)?;
                    }
                    out.push('\n');
                }
                out.push('}');
                if ty.is_some() {
                    out.push(')');
                }
            }
            Value::Empty(T::Object) => out.push_str("null"),
            Value::Empty(t) => *out += &format!("{}()", t.name()),
            Value::Callable(_) => out.push_str("Callable()"),
            Value::Signal(..) => out.push_str("Signal()"),
            Value::Object(o) if o.freed.get() || too_deep => out.push_str("null"),
            Value::Object(o) if let Some(encode) = self.encode => {
                ensure!(
                    o.is_native("Resource"),
                    "saving an object that isn't a resource ({}) is unsupported",
                    o.native
                );
                *out += &encode(value)?;
            }
            Value::Class(_) if let Some(encode) = self.encode => *out += &encode(value)?,
            Value::Native(name) if engine().classes.contains_key(&**name) => {
                out.push_str("Object(GDScriptNativeClass,\"script\":null)\n");
            }
            _ => bail!("text of an object is unsupported"),
        }
        Ok(())
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (0..3).fold(0, |n, i| {
            n << 8 | u32::from(chunk.get(i).copied().unwrap_or(0))
        });
        for i in 0..4 {
            out.push(match i <= chunk.len() {
                true => char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]),
                false => '=',
            });
        }
    }
    out
}

/// The bytes of a base64 text, or nothing when it isn't one.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let digits = text.trim_end_matches('=');
    if !text.len().is_multiple_of(4) || text.len() - digits.len() > 2 {
        return None;
    }
    let mut out = vec![];
    for chunk in digits.as_bytes().chunks(4) {
        let mut n = 0;
        for i in 0..4 {
            let digit = match chunk.get(i) {
                Some(c) => ALPHABET.iter().position(|a| a == c)?,
                None => 0,
            };
            n = n << 6 | digit as u32;
        }
        out.extend(&n.to_be_bytes()[1..chunk.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_goes_both_ways() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(base64(bytes.as_bytes()), text);
            assert_eq!(from_base64(text).as_deref(), Some(bytes.as_bytes()));
        }
        assert_eq!(from_base64("Zg="), None);
        assert_eq!(from_base64("Z!=="), None);
    }
}
