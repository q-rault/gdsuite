//! The methods that only PackedByteArray has, and `to_byte_array` of the others.
use super::{
    compression,
    faults::refused,
    lists::int,
    marshalls::{self, from_raw},
    multibyte, strings,
    value::{Arr, Value, packed_element, text},
};
use anyhow::Result;
use gdanalyzer::types::VariantType as T;

/// What `decode_half` gives.
pub fn from_half(half: u16) -> f64 {
    let (sign, rest) = (u32::from(half & 0x8000) << 16, u32::from(half & 0x7fff));
    match rest >> 10 {
        // A denormal has the value of its bits.
        0 => {
            let n = f64::from(rest) / f64::from(1 << 24);
            if sign == 0 { n } else { -n }
        }
        31 => f32::from_bits(sign + 0x7f80_0000 + ((rest & 0x3ff) << 13)).into(),
        _ => f32::from_bits(sign + ((rest + 0x1c000) << 13)).into(),
    }
}
/// `make_half_float`, which loses the smallest numbers and their sign.
pub fn to_half(n: f64) -> u16 {
    let bits = (n as f32).to_bits();
    let sign = (bits >> 31 << 15) as u16;
    let (mantissa, exponent) = (bits & 0x7f_ffff, bits & 0x7f80_0000);
    if exponent >= 0x4780_0000 {
        let is_nan = mantissa > 0 && exponent == 0x7f80_0000;
        return sign | 0x7c00 | if is_nan { 0x3ff } else { 0 };
    }
    if exponent <= 0x3800_0000 {
        return 0;
    }
    sign | ((exponent - 0x3800_0000) >> 13) as u16 | (mantissa >> 13) as u16
}

/// Text in UTF-16, which starts with the order of its bytes or has that of the machine.
fn from_utf16(bytes: &[u8]) -> Result<String> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect();
    strings::from_utf16(&units)
}
fn from_utf32(bytes: &[u8]) -> String {
    let code = |b: &[u8]| i64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| strings::chr(code(b)))
        .collect()
}

/// Reverses the bytes of numbers of this size.
fn swap(a: &Arr, size: usize, from: i64, count: i64) -> Result<Value> {
    let len = a.items.borrow().len() as i64;
    if len == 0 || count == 0 {
        return Ok(Value::Nil);
    }
    let wide = size as i64;
    if from < 0 || from > len - wide {
        let why = format!("Condition \"p_offset < 0 || p_offset > int64_t(sz) - {size}\" is true.");
        return refused(Value::Nil, &why, "");
    }
    let most = (len - from) / wide;
    if count > most {
        let why = format!("Condition \"p_count > floor((sz - p_offset) / {size})\" is true.");
        return refused(Value::Nil, &why, "");
    }
    let count = if count < 0 { most } else { count };
    let mut items = a.items.borrow_mut();
    let wanted = &mut items[from as usize..(from + count * wide) as usize];
    wanted.chunks_exact_mut(size).for_each(<[Value]>::reverse);
    Ok(Value::Nil)
}

/// How many bytes a number in `decode_*` or `encode_*` has.
fn size_of(kind: &str) -> Option<usize> {
    Some(match kind {
        "u8" | "s8" => 1,
        "u16" | "s16" | "half" => 2,
        "u32" | "s32" | "float" => 4,
        "u64" | "s64" | "double" => 8,
        _ => return None,
    })
}
/// The size a place leaves no room for.
fn outside(at: i64, len: usize, size: usize, decodes: bool) -> Option<String> {
    if at >= 0 && at <= len as i64 - size as i64 {
        return None;
    }
    let (open, close) = if decodes && size > 1 {
        ("(", ")")
    } else {
        ("", "")
    };
    Some(format!(
        "Condition \"p_offset < 0 || p_offset > {open}int64_t(size) - {size}{close}\" is true.{}",
        if decodes { " Returning: 0" } else { "" }
    ))
}

fn decode(kind: &str, b: &[u8]) -> Value {
    let mut wide = [0; 8];
    wide[..b.len()].copy_from_slice(b);
    let n = u64::from_le_bytes(wide);
    Value::Int(match kind {
        "s8" => (n as i8).into(),
        "s16" => (n as i16).into(),
        "s32" => (n as i32).into(),
        "half" => return Value::Float(from_half(n as u16)),
        "float" => return Value::Float(f32::from_bits(n as u32).into()),
        "double" => return Value::Float(f64::from_bits(n)),
        _ => n as i64,
    })
}
fn encode(kind: &str, v: &Value) -> Result<[u8; 8]> {
    Ok(match kind {
        "half" => u64::from(to_half(v.to_float()?)).to_le_bytes(),
        "float" => u64::from((v.to_float()? as f32).to_bits()).to_le_bytes(),
        "double" => v.to_float()?.to_le_bytes(),
        _ => v.to_int()?.to_le_bytes(),
    })
}

/// A value inside of the bytes, and how many it takes.
fn inside(bytes: &[u8], args: &[Value]) -> Result<Option<(Value, usize)>> {
    let at = args[0].to_int()? as usize;
    let whole = args.get(1).is_some_and(Value::truthy);
    marshalls::decode(bytes.get(at..).unwrap_or_default(), whole)
}

pub fn method(v: &Value, name: &str, args: &[Value]) -> Result<Option<Value>> {
    if name == "to_byte_array" {
        return marshalls::to_bytes(v).map(Some);
    }
    let Value::Packed(T::PackedByteArray, a) = v else {
        return Ok(None);
    };
    let at = || args.first().map_or(Ok(0), Value::to_int);
    let long = |at: usize, default| args.get(at).map_or(Ok(default), Value::to_int);
    if let Some(bits @ ("16" | "32" | "64")) = name.strip_prefix("bswap") {
        let size = bits.parse::<usize>()? / 8;
        return swap(a, size, long(0, 0)?, long(1, -1)?).map(Some);
    }
    if let Some(kind) = name.strip_prefix("encode_")
        && let Some(size) = size_of(kind)
    {
        let at = at()?;
        if let Some(why) = outside(at, a.items.borrow().len(), size, false) {
            return refused(Some(Value::Nil), &why, "");
        }
        let encoded = encode(kind, &args[1])?;
        let mut items = a.items.borrow_mut();
        for (item, byte) in items[at as usize..].iter_mut().zip(&encoded[..size]) {
            *item = Value::Int((*byte).into());
        }
        return Ok(Some(Value::Nil));
    }
    let bytes = super::builtins::bytes(v)?;
    if let Some(kind) = name.strip_prefix("decode_")
        && let Some(size) = size_of(kind)
    {
        let at = at()?;
        if let Some(why) = outside(at, bytes.len(), size, true) {
            let is_real = matches!(kind, "half" | "float" | "double");
            let none = if is_real {
                Value::Float(0.)
            } else {
                Value::Int(0)
            };
            return refused(Some(none), &why, "");
        }
        let at = at as usize;
        return Ok(Some(decode(kind, &bytes[at..at + size])));
    }
    let packed = |bytes: Vec<u8>| from_raw(T::PackedByteArray, &bytes);
    let negative =
        |returning: &str| format!("Condition \"p_offset < 0\" is true. Returning: {returning}");
    Ok(Some(match name {
        "get_string_from_ascii" => {
            let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
            text(
                bytes[..end]
                    .iter()
                    .map(|b| char::from(*b))
                    .collect::<String>(),
            )
        }
        "get_string_from_utf8" => text(strings::from_utf8(&bytes)),
        "get_string_from_utf16" => text(from_utf16(&bytes)?),
        "get_string_from_utf32" => text(from_utf32(&bytes)),
        "get_string_from_wchar" if cfg!(windows) => text(from_utf16(&bytes)?),
        "get_string_from_wchar" => text(from_utf32(&bytes)),
        "get_string_from_multibyte_char" if bytes.is_empty() => text(""),
        "get_string_from_multibyte_char" => {
            let encoding = args.first().map_or(Ok("".into()), Value::to_text)?;
            text(multibyte::decode(&encoding, &bytes)?)
        }
        "hex_encode" => text(bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        "compress" => packed(compression::compress(&bytes, int(args, 0, 0)?)?),
        "decompress" => {
            let (size, mode) = (args[0].to_int()?, int(args, 1, 0)?);
            packed(compression::decompress(&bytes, size, mode)?)
        }
        "decompress_dynamic" => {
            let (most, mode) = (args[0].to_int()?, int(args, 1, 0)?);
            packed(compression::decompress_dynamic(&bytes, most, mode)?)
        }
        "has_encoded_var" if at()? < 0 => refused(Value::Bool(false), &negative("false"), "")?,
        "has_encoded_var" => Value::Bool(inside(&bytes, args)?.is_some()),
        "decode_var" if at()? < 0 => refused(Value::Nil, &negative("Variant()"), "")?,
        "decode_var" => inside(&bytes, args)?.map(|v| v.0).unwrap_or_default(),
        "decode_var_size" if at()? < 0 => refused(Value::Int(0), &negative("0"), "")?,
        "decode_var_size" => Value::Int(inside(&bytes, args)?.map_or(0, |v| v.1 as i64)),
        "encode_var" => {
            let at = at()?;
            if at < 0 {
                return refused(Some(Value::Int(-1)), &negative("-1"), "");
            }
            let whole = args.get(2).is_some_and(Value::truthy);
            let Some(encoded) = marshalls::encode(&args[1], whole)? else {
                return Ok(Some(Value::Int(-1)));
            };
            if at + encoded.len() as i64 > bytes.len() as i64 {
                return Ok(Some(Value::Int(-1)));
            }
            let mut items = a.items.borrow_mut();
            for (item, byte) in items[at as usize..].iter_mut().zip(&encoded) {
                *item = Value::Int((*byte).into());
            }
            Value::Int(encoded.len() as i64)
        }
        _ => {
            let (t, numbers) = match name {
                "to_int32_array" => (T::PackedInt32Array, "32-bit integer"),
                "to_int64_array" => (T::PackedInt64Array, "64-bit integer"),
                "to_float32_array" => (T::PackedFloat32Array, "32-bit float"),
                "to_float64_array" => (T::PackedFloat64Array, "64-bit double"),
                "to_vector2_array" => (T::PackedVector2Array, "Vector2"),
                "to_vector3_array" => (T::PackedVector3Array, "Vector3"),
                "to_vector4_array" => (T::PackedVector4Array, "Vector4"),
                "to_color_array" => (T::PackedColorArray, "Color variant"),
                _ => return Ok(None),
            };
            let size = packed_element(t).1;
            if bytes.len() % size != 0 {
                let of = match t {
                    T::PackedInt32Array => "int32_t",
                    T::PackedInt64Array => "int64_t",
                    T::PackedFloat32Array => "float",
                    T::PackedFloat64Array => "double",
                    _ => packed_element(t).0.name(),
                };
                let code = format!("Condition \"size % sizeof({of})\" is true. Returning: dest");
                let why = format!(
                    "PackedByteArray size must be a multiple of {size} (size of {numbers}) to \
                     convert to {}.",
                    t.name()
                );
                return refused(Some(from_raw(t, &[])), &code, &why);
            }
            from_raw(t, &bytes)
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_keep_what_fits() {
        for (n, kept) in [
            (1., 1.),
            (-2.5, -2.5),
            (65504., 65504.),
            (1e6, f64::INFINITY),
            (1e-9, 0.),
            (0.1, 0.099_975_585_937_5),
        ] {
            assert_eq!(from_half(to_half(n)), kept);
        }
        assert_eq!(from_half(1), 2f64.powi(-24));
    }
}
