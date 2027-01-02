//! Binary scenes and resources, as `ResourceSaver` writes them: see
//! `core/io/resource_format_binary.cpp`. A file that says it holds more than it
//! does is refused before anything is allocated for it.
use super::{
    cache::{self, Mode},
    object::Obj,
    resource::{external, inside, make},
    value::{Arr, Dict, Value, array, components, math, packed_element, rows, text},
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use ruzstd::decoding::StreamingDecoder;
use std::{io::Read, rc::Rc};

/// What Godot 4 writes. Before, the resources inside a file had no names.
const FORMATS: std::ops::RangeInclusive<u32> = 4..=6;
const NAMED_IDS: u32 = 1;
const UIDS: u32 = 2;
const DOUBLES: u32 = 4;
const SCRIPT_CLASS: u32 = 8;
const RESERVED: usize = 11;
/// How deep arrays and dictionaries can be in each other.
const MAX_DEPTH: usize = 100;
/// The size of the blocks `FileAccessCompressed` writes, and its `MODE_ZSTD`.
const BLOCK: usize = 4096;
const ZSTD: u32 = 2;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    big_endian: bool,
    doubles: bool,
    strings: Vec<Rc<str>>,
    external: Vec<Value>,
    internal: Vec<Value>,
    mode: Mode,
}

/// Reads the resource at `path`, whose content is `bytes`.
pub fn read(path: &str, bytes: &[u8], mode: Mode) -> Result<Obj> {
    let content;
    let (bytes, at) = match bytes.get(..4) {
        Some(b"RSRC") => (bytes, 4),
        Some(b"RSCC") => {
            content = decompress(&bytes[4..])?;
            (&content[..], 0)
        }
        _ => bail!("it is not a binary resource"),
    };
    let mut reader = Reader {
        bytes,
        at,
        big_endian: false,
        doubles: false,
        strings: vec![],
        external: vec![],
        internal: vec![],
        mode,
    };
    reader.file(path)
}

pub fn decompress(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut words = bytes.as_chunks::<4>().0.iter();
    let mut word = || -> Result<u32> {
        Ok(u32::from_le_bytes(
            *words.next().context("the file is truncated")?,
        ))
    };
    let mode = word()?;
    ensure!(mode == ZSTD, "its compression mode {mode} is unsupported");
    let block = word()?;
    ensure!(
        block as usize == BLOCK,
        "its blocks of {block} bytes are unsupported"
    );
    let size = word()? as usize;
    // There is a last block even when it is empty.
    let count = size / BLOCK + 1;
    let mut blocks = bytes
        .get(12 + count * 4..)
        .context("the file is truncated")?;
    let mut content = vec![];
    for _ in 0..count {
        let block = blocks
            .split_off(..word()? as usize)
            .context("the file is truncated")?;
        let expected = BLOCK.min(size - content.len());
        let before = content.len();
        StreamingDecoder::new_with_max_window_size(block, 1 << 20)
            .context("a compressed block is corrupt")?
            .take(BLOCK as u64 + 1)
            .read_to_end(&mut content)
            .context("a compressed block is corrupt")?;
        ensure!(
            content.len() - before == expected,
            "a compressed block has the wrong size"
        );
    }
    Ok(content)
}

fn packed(t: T, items: Vec<Value>) -> Value {
    Value::Packed(
        t,
        Rc::new(Arr {
            items: items.into(),
            ..Default::default()
        }),
    )
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        let found = self
            .bytes
            .get(self.at..)
            .and_then(|rest| rest.get(..len))
            .context("the file is truncated")?;
        self.at += len;
        Ok(found)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut bytes: [u8; N] = self.take(N)?.try_into()?;
        if self.big_endian {
            bytes.reverse();
        }
        Ok(bytes)
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    fn half(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }
    fn long(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.array()?))
    }
    fn single(&mut self) -> Result<f64> {
        Ok(f32::from_le_bytes(self.array()?).into())
    }
    /// A `real_t`. The engine has those of a build in single precision.
    fn real(&mut self) -> Result<f64> {
        if self.doubles {
            Ok(f64::from_le_bytes(self.array()?) as f32 as f64)
        } else {
            self.single()
        }
    }

    /// How many elements follow, each of at least `size` bytes.
    fn count(&mut self, size: usize) -> Result<usize> {
        let count = self.word()? as usize;
        self.fits(count, size)
    }
    fn fits(&self, count: usize, size: usize) -> Result<usize> {
        let left = self.bytes.len() - self.at;
        ensure!(
            count.checked_mul(size).is_some_and(|all| all <= left),
            "the file is truncated"
        );
        Ok(count)
    }

    fn string(&mut self) -> Result<Rc<str>> {
        let len = self.count(1)?;
        self.characters(len)
    }
    /// The length counts the zero at the end.
    fn characters(&mut self, len: usize) -> Result<Rc<str>> {
        let bytes = self.take(len)?;
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(len);
        let text = std::str::from_utf8(&bytes[..end]).context("a string is not UTF-8")?;
        Ok(text.into())
    }
    /// A string of the table, or one written in place.
    fn name(&mut self) -> Result<Rc<str>> {
        let id = self.word()?;
        if id & 0x8000_0000 != 0 {
            return self.characters((id & 0x7FFF_FFFF) as usize);
        }
        let found = self.strings.get(id as usize).cloned();
        found.with_context(|| format!("unknown string {id}"))
    }

    fn file(&mut self, path: &str) -> Result<Obj> {
        self.big_endian = self.word()? != 0;
        let _real64 = self.word()?;
        let (major, minor, format) = (self.word()?, self.word()?, self.word()?);
        ensure!(
            major == 4 && FORMATS.contains(&format),
            "the format {format} of Godot {major}.{minor} is unsupported"
        );
        let _class = self.string()?;
        let _import = self.long()?;
        let flags = self.word()?;
        ensure!(
            flags & NAMED_IDS != 0,
            "resources without a name are unsupported"
        );
        self.doubles = flags & DOUBLES != 0;
        let _uid = self.long()?;
        if flags & SCRIPT_CLASS != 0 {
            self.string()?;
        }
        self.take(RESERVED * 4)?;
        for _ in 0..self.count(4)? {
            let string = self.string()?;
            self.strings.push(string);
        }
        for _ in 0..self.count(8)? {
            let _class = self.string()?;
            let target = self.string()?;
            let uid = match flags & UIDS {
                0 => None,
                _ => Some(self.long()?),
            };
            // Godot takes relative paths from the root of the project, and
            // writes some that lead out of it.
            ensure!(
                target.contains("://") || !target.contains(".."),
                "the relative path {target} is unsupported"
            );
            self.external.push(external("res://", &target, uid)?);
        }
        let mut places = vec![];
        for _ in 0..self.count(12)? {
            places.push((self.string()?, self.long()?));
        }
        // The last one is the resource of the file.
        let (_, main) = places.pop().context("it holds no resource")?;
        for (name, offset) in places {
            let resource = match name.strip_prefix("local://") {
                Some(id) => {
                    let class = self.class(offset)?;
                    inside(path, id, &class, self.mode, || self.properties(&class))?
                }
                // A file that had the others put in it keeps their paths.
                None => match cache::get(&name) {
                    Some(known) if self.mode == Mode::Reuse => known,
                    _ => bail!("the resource {name} put in the file is unsupported"),
                },
            };
            self.internal.push(Value::Object(resource));
        }
        let class = self.class(main)?;
        let properties = self.properties(&class)?;
        let is_first = self.mode != Mode::Ignore && cache::get(path).is_none();
        make(&class, properties, |object| {
            if is_first {
                object.set_path(path, false);
            }
            Ok(())
        })
    }

    /// The class of the resource at this place. Its properties follow.
    fn class(&mut self, offset: u64) -> Result<Rc<str>> {
        self.at = usize::try_from(offset)?;
        ensure!(self.at <= self.bytes.len(), "the file is truncated");
        self.string()
    }
    fn properties(&mut self, class: &str) -> Result<Vec<(String, Value)>> {
        let mut properties = vec![];
        for _ in 0..self.count(8)? {
            let name = self.name()?;
            ensure!(!name.is_empty(), "a property has no name");
            let value = self
                .value(0)
                .with_context(|| format!("property {name} of a {class}"))?;
            properties.push((name.to_string(), value));
        }
        Ok(properties)
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        let kind = self.word()?;
        if !matches!(kind, 26 | 30) {
            return self.single_value(kind);
        }
        ensure!(
            depth < MAX_DEPTH,
            "more than {MAX_DEPTH} nested arrays and dictionaries are unsupported"
        );
        // The highest bit told that the container was shared.
        let count = (self.word()? & 0x7FFF_FFFF) as usize;
        if kind == 30 {
            let items = (0..self.fits(count, 4)?).map(|_| self.value(depth + 1));
            return items.collect::<Result<_>>().map(array);
        }
        let dict = Dict::default();
        for _ in 0..self.fits(count, 8)? {
            let key = self.value(depth + 1)?;
            dict.set(key, self.value(depth + 1)?)?;
        }
        Ok(Value::Dict(dict.into()))
    }

    /// A value that isn't an array or a dictionary.
    fn single_value(&mut self, kind: u32) -> Result<Value> {
        let t = match kind {
            1 => return Ok(Value::Nil),
            2 => return Ok(Value::Bool(self.word()? != 0)),
            3 => return Ok(Value::Int((self.word()? as i32).into())),
            4 => return Ok(Value::Float(self.real()?)),
            5 => return Ok(Value::Str(self.string()?)),
            // Godot can't save the next one. It gives its number back.
            23 => return Ok(Value::Int(self.word()?.into())),
            22 => return self.node_path(),
            24 => return self.object(),
            40 => return Ok(Value::Int(self.long()? as i64)),
            41 => return Ok(Value::Float(f64::from_le_bytes(self.array()?))),
            42 => return Ok(Value::Empty(T::Callable)),
            43 => return Ok(Value::Empty(T::Signal)),
            44 => return Ok(Value::Name(self.string()?)),
            10 => T::Vector2,
            11 => T::Rect2,
            12 => T::Vector3,
            13 => T::Plane,
            14 => T::Quaternion,
            15 => T::Aabb,
            16 => T::Basis,
            17 => T::Transform3D,
            18 => T::Transform2D,
            20 => T::Color,
            45 => T::Vector2i,
            46 => T::Rect2i,
            47 => T::Vector3i,
            50 => T::Vector4,
            51 => T::Vector4i,
            52 => T::Projection,
            31 => return self.packed(T::PackedByteArray),
            32 => return self.packed(T::PackedInt32Array),
            33 => return self.packed(T::PackedFloat32Array),
            34 => return self.packed(T::PackedStringArray),
            35 => return self.packed(T::PackedVector3Array),
            36 => return self.packed(T::PackedColorArray),
            37 => return self.packed(T::PackedVector2Array),
            48 => return self.packed(T::PackedInt64Array),
            49 => return self.packed(T::PackedFloat64Array),
            53 => return self.packed(T::PackedVector4Array),
            _ => bail!("unknown type of value {kind}"),
        };
        let (count, integers) = components(t).context("expected a math type")?;
        let parts = (0..count)
            .map(|_| match t {
                _ if integers => Ok(f64::from(self.word()? as i32)),
                T::Color => self.single(),
                _ => self.real(),
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(match t {
            // Files have rows where values have columns.
            T::Basis | T::Transform3D => math(t, rows(&parts)),
            _ => math(t, parts),
        })
    }

    fn node_path(&mut self) -> Result<Value> {
        let names = self.half()?;
        let subnames = self.half()?;
        let mut path = String::new();
        for i in 0..names {
            if i > 0 || subnames & 0x8000 != 0 {
                path.push('/');
            }
            path += &self.name()?;
        }
        if names == 0 && subnames & 0x8000 != 0 {
            path.push('/');
        }
        for _ in 0..subnames & 0x7FFF {
            path.push(':');
            path += &self.name()?;
        }
        Ok(Value::Path(path.into()))
    }

    fn object(&mut self) -> Result<Value> {
        let kind = self.word()?;
        let known = match kind {
            0 => return Ok(Value::Nil),
            2 => &self.internal,
            3 => &self.external,
            _ => bail!("unknown kind of resource {kind}"),
        };
        let known = known.len();
        let index = self.word()? as usize;
        ensure!(index < known, "unknown resource {index}");
        Ok(match kind {
            2 => self.internal[index].clone(),
            _ => self.external[index].clone(),
        })
    }

    fn packed(&mut self, t: T) -> Result<Value> {
        let size = match packed_element(t).1 {
            0 => 4,
            // Vectors have the precision of the build.
            size if self.doubles
                && matches!(
                    t,
                    T::PackedVector2Array | T::PackedVector3Array | T::PackedVector4Array
                ) =>
            {
                size * 2
            }
            size => size,
        };
        let count = self.count(size)?;
        // Godot doesn't swap the bytes of these in a big-endian file, though it
        // writes them swapped.
        let swapped = self.big_endian;
        let doubled = self.doubles && size > packed_element(t).1;
        self.big_endian = swapped && (t == T::PackedStringArray || doubled);
        let items = (0..count)
            .map(|_| {
                Ok(match t {
                    T::PackedByteArray => Value::Int(self.take(1)?[0].into()),
                    T::PackedInt32Array => Value::Int((self.word()? as i32).into()),
                    T::PackedInt64Array => Value::Int(self.long()? as i64),
                    T::PackedFloat32Array => Value::Float(self.single()?),
                    T::PackedFloat64Array => Value::Float(f64::from_le_bytes(self.array()?)),
                    T::PackedStringArray => text(self.string()?),
                    T::PackedColorArray => {
                        let parts = [(); 4].map(|_| self.single());
                        math(T::Color, parts.into_iter().collect::<Result<Vec<_>>>()?)
                    }
                    _ => {
                        let element = packed_element(t).0;
                        let (count, _) = components(element).context("expected a vector")?;
                        let parts = (0..count).map(|_| self.real());
                        math(element, parts.collect::<Result<Vec<_>>>()?)
                    }
                })
            })
            .collect::<Result<Vec<_>>>();
        self.big_endian = swapped;
        if t == T::PackedByteArray {
            self.take(count.next_multiple_of(4) - count)?;
        }
        Ok(packed(t, items?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gdscript::object::Native;

    // conformance/binary/make.gd writes both.
    const VALUES: &[u8] = include_bytes!("../../tests/binary/values.res");
    const NODES: &[u8] = include_bytes!("../../tests/binary/nodes.scn");

    /// A file that holds one Resource, with this value as its property.
    fn holding(value: &[u8]) -> Vec<u8> {
        let words = |words: &[u32]| words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let parts: [Vec<u8>; 8] = [
            b"RSRC".to_vec(),
            words(&[0, 0, 4, 8, 6, 0, 0, 0, NAMED_IDS, 0, 0]),
            vec![0; RESERVED * 4],
            [words(&[1, 11]), b"metadata/v\0".to_vec()].concat(),
            // No other file, and one resource after this table.
            words(&[0, 1, 0, 0x83, 0]),
            [words(&[9]), b"Resource\0".to_vec()].concat(),
            words(&[1, 0]),
            value.to_vec(),
        ];
        parts.concat()
    }

    /// Metadata with the value null is none.
    fn held(value: &[u8]) -> Result<Value> {
        let resource = read("res://one.res", &holding(value), Mode::Reuse)?;
        let held = resource.metadata().pop();
        Ok(held.map_or(Value::Nil, |(_, value)| value))
    }

    fn nested(depth: usize) -> Vec<u8> {
        let array = [30u32, 1].map(u32::to_le_bytes).concat();
        [array.repeat(depth), 1u32.to_le_bytes().to_vec()].concat()
    }

    #[test]
    fn reads_what_godot_writes() {
        let values = read("res://values.res", VALUES, Mode::Reuse).unwrap();
        let list = values.metadata().remove(0).1.items().unwrap();
        assert!(matches!(list[7], Value::Int(0x8000_0000)));
        assert!(matches!(&list[17], Value::Str(s) if &**s == "text é 😀\n"));
        let scene = read("res://nodes.scn", NODES, Mode::Reuse).unwrap();
        assert!(matches!(scene.native_data, Native::Scene(_)));
    }

    #[test]
    fn rejects_every_truncation() {
        // Godot repeats the signature at the end, which nothing reads.
        for bytes in [VALUES, NODES] {
            for end in 0..bytes.len() - 4 {
                assert!(
                    read("res://cut", &bytes[..end], Mode::Reuse).is_err(),
                    "accepted {end}"
                );
            }
        }
    }

    #[test]
    fn corruption_is_never_a_crash() {
        for bytes in [VALUES, NODES] {
            for at in 0..bytes.len() {
                for change in [0xff, 0x80, 0x01] {
                    let mut bytes = bytes.to_vec();
                    bytes[at] ^= change;
                    let _ = read("res://corrupt", &bytes, Mode::Reuse);
                }
            }
        }
    }

    #[test]
    fn rejects_what_does_not_fit_in_the_file() {
        assert!(matches!(held(&nested(0)).unwrap(), Value::Nil));
        let endless = u32::MAX.to_le_bytes();
        for kind in [5u32, 26, 30, 31, 32, 33, 34, 35, 36, 37, 44, 48, 49, 53] {
            let value = [&kind.to_le_bytes(), &endless[..]].concat();
            let error = format!("{:#}", held(&value).err().unwrap());
            assert!(error.contains("truncated"), "{kind}: {error}");
        }
        let error = held(&99u32.to_le_bytes()).err().unwrap();
        assert!(format!("{error:#}").contains("unknown type of value 99"));
    }

    #[test]
    fn rejects_endless_nesting() {
        assert!(held(&nested(MAX_DEPTH)).is_ok());
        let error = held(&nested(100_000)).err().unwrap();
        assert!(format!("{error:#}").contains("nested"), "{error:#}");
    }

    #[test]
    fn rejects_other_formats() {
        for (at, value, why) in [
            (0, b'X', "not a binary"),
            (12, 3, "Godot 3.8"),
            (20, 7, "format 7"),
        ] {
            let mut bytes = holding(&nested(0));
            bytes[at] = value;
            let error = format!(
                "{:#}",
                read("res://old.res", &bytes, Mode::Reuse).err().unwrap()
            );
            assert!(error.contains(why), "{error}");
        }
    }
}
