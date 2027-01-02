//! `Variant::hash`. Only an object has one that changes from a run to the next.
use super::{
    extension::builtin_hash,
    faults::report,
    object::Obj,
    value::{Callable, Value, packed_element, rows},
};
use anyhow::{Result, bail};
use gdanalyzer::types::VariantType as T;

const SEED: u32 = 0x7F0_7C65;
const MAX_RECURSION: usize = 100;

/// `hash_murmur3_one_32`.
pub fn mix(input: u32, seed: u32) -> u32 {
    let input = input
        .wrapping_mul(0xcc9e_2d51)
        .rotate_left(15)
        .wrapping_mul(0x1b87_3593);
    (seed ^ input)
        .rotate_left(13)
        .wrapping_mul(5)
        .wrapping_add(0xe654_6b64)
}
/// `hash_fmix32`.
pub fn finish(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}
/// What starts a hash that `mix` goes on with.
pub fn start(input: u32) -> u32 {
    mix(input, SEED)
}

/// `hash_one_uint64`.
fn integer(mut v: u64) -> u32 {
    v = (!v).wrapping_add(v << 18);
    v ^= v >> 31;
    v = v.wrapping_mul(21);
    v ^= v >> 11;
    v = v.wrapping_add(v << 6);
    v ^= v >> 22;
    v as u32
}
fn long(v: u64, seed: u32) -> u32 {
    mix((v >> 32) as u32, mix(v as u32, seed))
}
/// Both zeros have the same hash, as all NaN do.
fn double(f: f64, seed: u32) -> u32 {
    let f = if f.is_nan() { f64::NAN } else { f + 0. };
    long(f.to_bits(), seed)
}
fn single(f: f64, seed: u32) -> u32 {
    let f = if f.is_nan() { f32::NAN } else { f as f32 + 0. };
    mix(f.to_bits(), seed)
}
fn bytes(data: &[u8]) -> u32 {
    let (blocks, tail) = data.as_chunks::<4>();
    let mut h = blocks
        .iter()
        .fold(SEED, |h, block| mix(u32::from_le_bytes(*block), h));
    if !tail.is_empty() {
        let mut last = [0; 4];
        last[..tail.len()].copy_from_slice(tail);
        h ^= u32::from_le_bytes(last)
            .wrapping_mul(0xcc9e_2d51)
            .rotate_left(15)
            .wrapping_mul(0x1b87_3593);
    }
    finish(h ^ data.len() as u32)
}

/// `String::hash`, which is also the one of a StringName.
pub fn string(s: &str) -> u32 {
    s.chars().fold(5381, |h: u32, c| {
        h.wrapping_mul(33).wrapping_add(u32::from(c))
    })
}

fn path(s: &str) -> u32 {
    if s.is_empty() {
        return 0;
    }
    let (names, subnames) = s.split_once(':').unwrap_or((s, ""));
    let parts = |s: &str, separator: &str| {
        let parts: Vec<_> = s.split(separator).filter(|part| !part.is_empty()).collect();
        u64::from(string(&parts.join(separator)))
    };
    let hash = integer(parts(names, "/") << 32 | parts(subnames, ":"));
    if names.starts_with('/') { hash } else { !hash }
}

fn math(t: T, c: &[f64]) -> impl Fn(u32) -> u32 {
    let c = match t {
        T::Basis | T::Transform3D => rows(c),
        _ => c.to_vec(),
    };
    let integers = matches!(t, T::Vector2i | T::Vector3i | T::Vector4i | T::Rect2i);
    move |seed| {
        c.iter().fold(seed, |h, f| match integers {
            true => mix(*f as i32 as u32, h),
            false => single(*f, h),
        })
    }
}

fn packed(t: T, items: &[Value]) -> Result<u32> {
    let numbers = || items.iter().map(Value::to_int).collect::<Result<Vec<_>>>();
    if items.is_empty() {
        return Ok(match t {
            T::PackedByteArray | T::PackedInt32Array | T::PackedInt64Array => long(0, SEED),
            T::PackedFloat32Array => single(0., SEED),
            T::PackedFloat64Array => double(0., SEED),
            _ => SEED,
        });
    }
    let mut h = SEED;
    match t {
        T::PackedByteArray | T::PackedInt32Array | T::PackedInt64Array => {
            let size = packed_element(t).1;
            let written = numbers()?;
            let written = written
                .iter()
                .flat_map(|i| i.to_le_bytes().into_iter().take(size));
            return Ok(bytes(&written.collect::<Vec<_>>()));
        }
        T::PackedFloat32Array => {
            for item in items {
                h = single(item.to_float()?, h);
            }
        }
        T::PackedFloat64Array => {
            for item in items {
                h = double(item.to_float()?, h);
            }
        }
        T::PackedStringArray => {
            for item in items {
                h = mix(string(&item.to_text()?), h);
            }
        }
        _ => {
            for item in items {
                let Value::Math(t, c) = item else {
                    bail!("expected a vector")
                };
                h = math(*t, c)(h);
            }
        }
    }
    Ok(finish(h))
}

impl Callable {
    fn hash(&self) -> Result<u32> {
        let method = |id: i64, name: &str| finish(long(id as u64, string(name)));
        let object = |o: &Obj, name: &str| method(o.show_id(), name);
        Ok(match self {
            Self::Method(Value::Nil, name) => method(0, name),
            Self::Method(Value::Object(o), name) => object(o, name),
            Self::Method(Value::Class(class), name) => method(class.id as i64, name),
            Self::Method(v @ Value::Native(_), _) => {
                bail!("the hash of a method of {} is unsupported", v.described())
            }
            Self::Method(v, name) => {
                let method = builtin_hash(&format!("{}.{name}", v.kind().name()));
                long(method.into(), v.hash()?)
            }
            Self::Utility(name) => string(name),
            Self::Bind(inner, _) | Self::Unbind(inner, _) => inner.hash()?,
            Self::Resume(task) => object(task.state(), "_signal_callback"),
            Self::Custom(custom) => custom.hash(),
            // Godot takes addresses here.
            Self::Redraw(o) => object(o, "_redraw_callback"),
            Self::SettingsChanged => string("_emit_changed"),
            Self::Lambda(_) => integer(std::ptr::from_ref(self) as u64),
        })
    }
}

impl Value {
    pub fn hash(&self) -> Result<u32> {
        self.nested_hash(0)
    }

    fn nested_hash(&self, depth: usize) -> Result<u32> {
        if depth > MAX_RECURSION && matches!(self, Self::Array(_) | Self::Dict(_)) {
            report("Max recursion reached", "");
            return Ok(0);
        }
        Ok(match self {
            Self::Nil => 0,
            Self::Bool(b) => u32::from(*b),
            Self::Int(i) => integer(*i as u64),
            Self::Float(f) => double(*f, SEED),
            Self::Str(s) | Self::Name(s) => string(s),
            Self::Path(s) => path(s),
            Self::Math(t, c) => finish(math(*t, c)(SEED)),
            Self::Packed(t, a) => packed(*t, &a.items.borrow())?,
            Self::Array(a) => {
                let mut h = start(T::Array as u32);
                for item in a.items.borrow().iter() {
                    h = mix(item.nested_hash(depth + 1)?, h);
                }
                finish(h)
            }
            Self::Dict(d) => {
                let mut h = start(T::Dictionary as u32);
                for (key, value) in d.map.borrow().values() {
                    h = mix(key.nested_hash(depth + 1)?, h);
                    h = mix(value.nested_hash(depth + 1)?, h);
                }
                finish(h)
            }
            Self::Empty(T::Object | T::Rid) => integer(0),
            Self::Rid(id) => integer(*id),
            // That of the empty name, then the object it doesn't have.
            Self::Empty(T::Callable) => finish(long(0, string(""))),
            Self::Empty(T::Signal) => long(0, string("")),
            Self::Signal(o, name) => long(o.show_id() as u64, string(name)),
            Self::Callable(c) => c.hash()?,
            // Godot takes the address of the object.
            Self::Object(o) if o.freed.get() => integer(0),
            Self::Object(o) => integer(o.id),
            Self::Class(c) => integer(c.id),
            _ => bail!("the hash of a {} is unsupported", self.kind().name()),
        })
    }
}
