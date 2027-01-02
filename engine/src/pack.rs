//! The unencrypted PCKs that Godot 4.8 reads, alone or at the end of a game. Those
//! written here have the format of 4.8.
use anyhow::{Context, Result, bail, ensure};
use indexmap::IndexMap;
use std::fs;
use std::path::Path;

const BASE: usize = 128;
const ENCRYPTED: u32 = 1;
const RELATIVE: u32 = 2;
const REMOVED: u32 = 2;

fn validate(name: &str) -> Result<()> {
    ensure!(
        !name.contains(['\\', ':', '\0'])
            && !name.split('/').any(|part| matches!(part, "" | "." | "..")),
        "invalid PCK path {name:?}"
    );
    Ok(())
}

pub fn read(path: &Path) -> Result<IndexMap<String, Vec<u8>>> {
    decode(&fs::read(path)?).with_context(|| format!("reading {}", path.display()))
}

fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8]> {
    input.split_off(..len).context("truncated PCK")
}

fn word(input: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_le_bytes(take(input, 4)?.try_into()?))
}

fn offset(input: &mut &[u8]) -> Result<usize> {
    Ok(u64::from_le_bytes(take(input, 8)?.try_into()?).try_into()?)
}

/// The part of a file that is a pack. An exported game can have it at its end.
fn find(bytes: &[u8]) -> Option<&[u8]> {
    const MAGIC: &[u8] = b"GDPC";
    if bytes.starts_with(MAGIC) {
        return Some(bytes);
    }
    let (game, size) = bytes.strip_suffix(MAGIC)?.split_last_chunk()?;
    let start = game
        .len()
        .checked_sub(u64::from_le_bytes(*size).try_into().ok()?)?;
    bytes[start..].starts_with(MAGIC).then(|| &bytes[start..])
}

fn decode(bytes: &[u8]) -> Result<IndexMap<String, Vec<u8>>> {
    let file = bytes;
    let bytes = find(file).context("bad PCK magic")?;
    let mut header = &bytes[4..];
    let format = word(&mut header)?;
    ensure!((2..=4).contains(&format), "unsupported PCK format {format}");
    let major = word(&mut header)?;
    let minor = word(&mut header)?;
    let _patch = word(&mut header)?;
    ensure!(
        major == 4 && minor <= 8,
        "unsupported engine {major}.{minor}"
    );
    let flags = word(&mut header)?;
    ensure!(flags & ENCRYPTED == 0, "encrypted PCKs are unsupported");
    ensure!(matches!(flags, 0 | RELATIVE), "unsupported PCK flags");
    let base = offset(&mut header)?;
    let (mut index, data) = if format == 2 {
        // The directory comes first, after words that are reserved.
        take(&mut header, 64)?;
        let from = if flags == RELATIVE { bytes } else { file };
        (header, from.get(base..))
    } else {
        let directory = offset(&mut header)?;
        ensure!(base >= 104, "PCK data inside header");
        let data = bytes.get(base..directory);
        (bytes.get(directory..).unwrap_or_default(), data)
    };
    let data = data.context("invalid PCK data range")?;
    let mut files = IndexMap::new();
    let mut budget = data.len();
    for _ in 0..word(&mut index)? {
        let len = word(&mut index)? as usize;
        let name = std::str::from_utf8(take(&mut index, len)?)?.trim_end_matches('\0');
        let name = name.strip_prefix("res://").unwrap_or(name);
        validate(name)?;
        let start = offset(&mut index)?;
        let size = offset(&mut index)?;
        let digest = take(&mut index, 16)?;
        match word(&mut index)? {
            0 => {}
            REMOVED => {
                files.shift_remove(&format!("res://{name}"));
                continue;
            }
            _ => bail!("{name} is encrypted or a patch: unsupported"),
        }
        let contents = data
            .get(start..)
            .and_then(|tail| tail.get(..size))
            .with_context(|| format!("invalid PCK range for {name}"))?;
        // Bound copies even if many directory entries refer to the same bytes.
        budget = budget.checked_sub(size).context("oversized PCK contents")?;
        ensure!(md5(contents) == digest, "PCK checksum mismatch for {name}");
        ensure!(
            files
                .insert(format!("res://{name}"), contents.to_vec())
                .is_none(),
            "duplicate PCK entry {name}"
        );
    }
    Ok(files)
}

fn collect(dir: &Path, prefix: &str, destination: &Path, names: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name();
        let name = name.to_str().context("non-UTF-8 project path")?;
        if name.starts_with('.') || entry.path() == destination {
            continue;
        }
        let path = format!("{prefix}{name}");
        validate(&path)?;
        if kind.is_dir() {
            collect(&entry.path(), &format!("{path}/"), destination, names)?;
        } else if kind.is_file() {
            names.push(path);
        }
    }
    Ok(())
}

pub fn export(root: &Path, destination: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    let mut names = Vec::new();
    collect(
        &root,
        "",
        &destination.canonicalize().unwrap_or_default(),
        &mut names,
    )?;
    names.sort_unstable();
    let mut bytes = b"GDPC".to_vec();
    for field in [4, 4, 8, 0, RELATIVE] {
        bytes.extend(field.to_le_bytes());
    }
    bytes.extend((BASE as u64).to_le_bytes());
    bytes.resize(BASE, 0);
    let mut index = u32::try_from(names.len())?.to_le_bytes().to_vec();
    for name in names {
        let contents = fs::read(root.join(&name))?;
        let padded = name.len().next_multiple_of(4);
        index.extend(u32::try_from(padded)?.to_le_bytes());
        index.extend(name.as_bytes());
        index.resize(index.len() + padded - name.len(), 0);
        index.extend(((bytes.len() - BASE) as u64).to_le_bytes());
        index.extend((contents.len() as u64).to_le_bytes());
        index.extend(md5(&contents));
        index.extend(0u32.to_le_bytes());
        bytes.extend(contents);
        bytes.resize(bytes.len().next_multiple_of(32), 0);
    }
    let directory = bytes.len() as u64;
    bytes[32..40].copy_from_slice(&directory.to_le_bytes());
    bytes.extend(index);
    fs::write(destination, bytes)?;
    Ok(())
}

// RFC 1321 checksum field used by PCKPacker.
fn md5(input: &[u8]) -> [u8; 16] {
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    const ROT: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];
    let mut state = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let (blocks, tail) = input.as_chunks::<64>();
    let mut padding = [0; 128];
    padding[..tail.len()].copy_from_slice(tail);
    padding[tail.len()] = 0x80;
    let end = if tail.len() < 56 { 64 } else { 128 };
    padding[end - 8..end].copy_from_slice(&(input.len() as u64 * 8).to_le_bytes());
    for block in blocks.iter().chain(padding[..end].as_chunks::<64>().0) {
        let [mut a, mut b, mut c, mut d] = state;
        for (i, k) in K.into_iter().enumerate() {
            let (f, j) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let word = u32::from_le_bytes(block[4 * j..4 * j + 4].try_into().unwrap());
            let sum = a.wrapping_add(f).wrapping_add(k).wrapping_add(word);
            [a, b, c, d] = [d, b.wrapping_add(sum.rotate_left(ROT[i / 16][i % 4])), b, c];
        }
        for (s, v) in state.iter_mut().zip([a, b, c, d]) {
            *s = s.wrapping_add(v);
        }
    }
    let mut result = [0; 16];
    for (out, v) in result.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        out.copy_from_slice(&v.to_le_bytes());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut bytes = vec![0; BASE + 1];
        bytes[..4].copy_from_slice(b"GDPC");
        bytes[4] = 4;
        bytes[8] = 4;
        bytes[24] = BASE as u8;
        bytes[32] = bytes.len() as u8;
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"file");
        bytes.extend(0u64.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.extend(md5(&[0]));
        bytes.extend(0u32.to_le_bytes());
        bytes
    }

    #[test]
    fn rejects_every_truncation() {
        let bytes = fixture();
        assert_eq!(decode(&bytes).unwrap()["res://file"], [0]);
        for end in 0..bytes.len() {
            assert!(decode(&bytes[..end]).is_err(), "accepted {end} bytes");
        }
    }

    #[test]
    fn reads_older_formats_and_the_end_of_a_game() {
        let mut pack = fixture();
        pack[4] = 3;
        assert_eq!(decode(&pack).unwrap()["res://file"], [0]);
        let mut game = b"program".to_vec();
        game.extend(&pack);
        game.extend((pack.len() as u64).to_le_bytes());
        game.extend(b"GDPC");
        assert_eq!(decode(&game).unwrap()["res://file"], [0]);

        // The directory of the first format comes before the files.
        let directory = pack.split_off(BASE + 1);
        let mut old = pack[..32].to_vec();
        old[4] = 2;
        old.resize(96, 0);
        old.extend(&directory);
        old[24] = old.len() as u8;
        old.push(0);
        assert_eq!(decode(&old).unwrap()["res://file"], [0]);
    }

    #[test]
    fn rejects_bad_ranges_and_flags() {
        let dir = BASE + 1;
        for (start, width) in [
            (20, 4),
            (24, 8),
            (32, 8),
            (dir, 4),
            (dir + 4, 4),
            (dir + 12, 8),
            (dir + 20, 8),
            (dir + 28, 16),
            (dir + 44, 4),
        ] {
            let mut bytes = fixture();
            bytes[start..start + width].fill(0xff);
            assert!(decode(&bytes).is_err(), "accepted corruption at {start}");
        }
        let mut bytes = fixture();
        bytes[dir + 20] = 2;
        assert!(decode(&bytes).is_err());
        bytes[32] = 1;
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn rejects_ambiguous_names() {
        for name in [b"../x", b"/foo", b"a//b", b"a\0bc", b"a\\bc", b"x:/y"] {
            let mut bytes = fixture();
            bytes[BASE + 9..BASE + 13].copy_from_slice(name);
            assert!(decode(&bytes).is_err());
        }
    }
}
