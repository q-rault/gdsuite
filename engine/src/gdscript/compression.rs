//! What `PackedByteArray.compress` and its relatives do: `core/io/compression.cpp`.
//! FastLZ gives the bytes that Godot gives. Those of the others are read by Godot, and
//! theirs here, but the libraries don't choose the same ones.
use super::faults::{refused, report, warn};
use anyhow::{Context, Result, bail, ensure};
use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState};
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use ruzstd::{
    decoding::FrameDecoder,
    encoding::{CompressionLevel, compress_to_vec},
};

const FASTLZ: i64 = 0;
const DEFLATE: i64 = 1;
pub const ZSTD: i64 = 2;
const GZIP: i64 = 3;
const BROTLI: i64 = 4;

const CHUNK: usize = 16384;
const WINDOW: u8 = 15;

const FAILED: &str = "Method/function failed. Returning: -1";
const ONLY_READ: &str = "Only brotli decompression is supported.";

pub fn compress(bytes: &[u8], mode: i64) -> Result<Vec<u8>> {
    if bytes.is_empty() {
        return Ok(vec![]);
    }
    Ok(match mode {
        FASTLZ => fastlz::compress(bytes),
        DEFLATE | GZIP => deflate(bytes, mode == GZIP)?,
        ZSTD => compress_to_vec(bytes, CompressionLevel::Fastest),
        _ => {
            let why = if mode == BROTLI { ONLY_READ } else { "" };
            // No size, then no bytes.
            report(FAILED, why);
            report(
                "Condition \"p_size < 0\" is true. Returning: ERR_INVALID_PARAMETER",
                "",
            );
            return refused(vec![], FAILED, why);
        }
    })
}

/// A block of a compressed file, which can be empty. None for a format that can't be written.
pub fn compress_block(bytes: &[u8], mode: i64) -> Option<Vec<u8>> {
    match mode {
        FASTLZ => Some(fastlz::compress(bytes)),
        DEFLATE | GZIP => deflate(bytes, mode == GZIP).ok(),
        ZSTD => Some(compress_to_vec(bytes, CompressionLevel::Fastest)),
        BROTLI => {
            // First for the size, then for the bytes.
            report(FAILED, ONLY_READ);
            report(FAILED, ONLY_READ);
            None
        }
        _ => {
            report(FAILED, "");
            None
        }
    }
}
/// What such a block holds. None when it can't be read.
pub fn decompress_block(bytes: &[u8], size: usize, mode: i64) -> Result<Option<Vec<u8>>> {
    if size == 0 {
        return Ok(Some(vec![]));
    }
    if bytes.is_empty() {
        return Ok(None);
    }
    let found = decompress(bytes, size as i64, mode)?;
    // Godot takes those of FastLZ and zstd whatever they are.
    ensure!(
        !matches!(mode, FASTLZ | ZSTD) || !found.is_empty(),
        "the bytes that a broken block gives are unknown"
    );
    Ok((found.len() == size).then_some(found))
}

fn deflate(bytes: &[u8], gzip: bool) -> Result<Vec<u8>> {
    let level = Compression::default();
    let mut stream = match gzip {
        true => Compress::new_gzip(level, WINDOW),
        false => Compress::new_with_window_bits(level, true, WINDOW),
    };
    let mut out = Vec::with_capacity(bytes.len() / 2 + 64);
    loop {
        let rest = &bytes[stream.total_in() as usize..];
        if stream.compress_vec(rest, &mut out, FlushCompress::Finish)? == Status::StreamEnd {
            return Ok(out);
        }
        out.reserve(CHUNK);
    }
}
fn inflater(mode: i64) -> Decompress {
    match mode {
        GZIP => Decompress::new_gzip(WINDOW),
        _ => Decompress::new_with_window_bits(true, WINDOW),
    }
}

/// At most `size` bytes. None when there are more, or when they can't be read.
pub fn decompress(bytes: &[u8], size: i64, mode: i64) -> Result<Vec<u8>> {
    if size <= 0 {
        let why = "Decompression buffer size must be greater than zero.";
        return refused(
            vec![],
            "Method/function failed. Returning: decompressed",
            why,
        );
    }
    if bytes.is_empty() {
        let why = "Compressed buffer size must be greater than zero.";
        return refused(
            vec![],
            "Method/function failed. Returning: decompressed",
            why,
        );
    }
    ensure!(
        size <= 1 << 30,
        "decompressing up to {size} bytes is unsupported"
    );
    let size = size as usize;
    match mode {
        FASTLZ if size < 16 => {
            let found = fastlz::decompress(bytes, 16);
            let mut found = found.context("the bytes that broken FastLZ gives are unknown")?;
            ensure!(
                found.len() >= size,
                "the bytes that broken FastLZ gives are unknown"
            );
            found.truncate(size);
            Ok(found)
        }
        FASTLZ => Ok(fastlz::decompress(bytes, size).unwrap_or_default()),
        DEFLATE | GZIP => {
            let mut stream = inflater(mode);
            let mut out = vec![0; size];
            match stream.decompress(bytes, &mut out, FlushDecompress::Finish) {
                Ok(Status::StreamEnd) => {
                    out.truncate(stream.total_out() as usize);
                    Ok(out)
                }
                _ => {
                    let why = "Condition \"err != 1\" is true. Returning: -1";
                    refused(vec![], why, "")
                }
            }
        }
        ZSTD => Ok(zstd(bytes, size)?.unwrap_or_default()),
        BROTLI => {
            let mut stream = Brotli::new();
            let mut out = vec![0; size];
            let mut at = 0;
            match stream.read(bytes, &mut 0, &mut out, &mut at) {
                BrotliResult::ResultSuccess => {
                    out.truncate(at);
                    Ok(out)
                }
                _ => {
                    let why = "Condition \"res != BROTLI_DECODER_RESULT_SUCCESS\" is true. \
                               Returning: -1";
                    refused(vec![], why, "")
                }
            }
        }
        _ => refused(vec![], FAILED, ""),
    }
}

/// Every frame, or nothing when one is broken or there is no room for all.
fn zstd(bytes: &[u8], size: usize) -> Result<Option<Vec<u8>>> {
    let mut rest = bytes;
    let mut out = vec![];
    while !rest.is_empty() {
        let magic = rest
            .get(..4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if let Some(0x184d_2a50..=0x184d_2a5f) = magic {
            let Some(b) = rest.get(4..8) else {
                return Ok(None);
            };
            let skipped = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
            match rest.get(8 + skipped..) {
                Some(after) => rest = after,
                None => return Ok(None),
            }
            continue;
        }
        if magic != Some(0xfd2f_b528) {
            return Ok(None);
        }
        let mut frame = FrameDecoder::new();
        if frame.reset(&mut rest).is_err() {
            return Ok(None);
        }
        // A size of zero can also be one that isn't told.
        let (start, declared) = (out.len(), frame.content_size() as usize);
        while !frame.is_finished() {
            let limit = ruzstd::decoding::BlockDecodingStrategy::UptoBytes(CHUNK);
            if frame.decode_blocks(&mut rest, limit).is_err() {
                return Ok(None);
            }
            out.extend(frame.collect().unwrap_or_default());
            if out.len() > size {
                return Ok(None);
            }
        }
        out.extend(frame.collect().unwrap_or_default());
        let told = frame.get_checksum_from_data();
        if declared != 0 && out.len() - start != declared {
            return Ok(None);
        }
        if out.len() > size || told.is_some() && told != frame.get_calculated_checksum() {
            return Ok(None);
        }
    }
    Ok(Some(out))
}

/// All the bytes, unless there are more than `most` when that isn't negative.
pub fn decompress_dynamic(bytes: &[u8], most: i64, mode: i64) -> Result<Vec<u8>> {
    if let Some(found) = all(bytes, most, mode)? {
        return Ok(found);
    }
    let code = "Method/function failed. Returning: decompressed";
    refused(vec![], code, "Decompression failed.")
}

fn all(bytes: &[u8], most: i64, mode: i64) -> Result<Option<Vec<u8>>> {
    if bytes.is_empty() {
        let why = "Condition \"p_src_size <= 0\" is true. Returning: (-3)";
        return refused(None, why, "");
    }
    let too_many = |count: usize| most > -1 && count as i64 > most;
    let mut out = vec![];
    if mode == BROTLI {
        let mut stream = Brotli::new();
        let (mut read, mut at) = (0, 0);
        loop {
            out.resize(out.len() + CHUNK, 0);
            let result = stream.read(bytes, &mut read, &mut out, &mut at);
            match result {
                BrotliResult::ResultFailure => {
                    warn(&stream.error());
                    return Ok(None);
                }
                _ if too_many(at) => return Ok(None),
                BrotliResult::ResultSuccess => {
                    out.truncate(at);
                    return Ok(Some(out));
                }
                BrotliResult::NeedsMoreInput => {
                    bail!("brotli cut short, for which Godot never stops, is unsupported")
                }
                BrotliResult::NeedsMoreOutput => {}
            }
        }
    }
    if !matches!(mode, DEFLATE | GZIP) {
        let why = "Dynamic decompression is only supported with gzip, DEFLATE, and Brotli \
                   compression methods.";
        let condition = "Condition \"p_mode != MODE_DEFLATE && p_mode != MODE_GZIP\" is true. \
                         Returning: (-1)";
        return refused(None, condition, why);
    }
    let mut stream = inflater(mode);
    loop {
        let from = out.len();
        out.resize(from + CHUNK, 0);
        let mut ended = false;
        loop {
            let (read, at) = (stream.total_in() as usize, stream.total_out() as usize);
            let (rest, room) = (&bytes[read..], &mut out[at..]);
            match stream.decompress(rest, room, FlushDecompress::Sync) {
                Ok(Status::StreamEnd) => ended = true,
                Ok(Status::BufError) => return Ok(None),
                Ok(Status::Ok) => {}
                Err(e) => {
                    if let Some(why) = e.message() {
                        warn(why);
                    }
                    return Ok(None);
                }
            }
            let (read, at) = (stream.total_in() as usize, stream.total_out() as usize);
            if at == out.len() || read == bytes.len() {
                break;
            }
            ensure!(
                !ended,
                "bytes after the end of a stream, for which Godot never stops, are unsupported"
            );
        }
        let count = stream.total_out() as usize;
        if too_many(count) {
            return Ok(None);
        }
        if ended {
            out.truncate(count);
            return Ok(Some(out));
        }
    }
}

struct Brotli(
    BrotliState<
        brotli_decompressor::StandardAlloc,
        brotli_decompressor::StandardAlloc,
        brotli_decompressor::StandardAlloc,
    >,
);
impl Brotli {
    fn new() -> Self {
        let alloc = brotli_decompressor::StandardAlloc::default;
        Self(BrotliState::new_strict(alloc(), alloc(), alloc()))
    }
    fn read(
        &mut self,
        bytes: &[u8],
        read: &mut usize,
        out: &mut [u8],
        at: &mut usize,
    ) -> BrotliResult {
        let (mut left, mut room) = (bytes.len() - *read, out.len() - *at);
        BrotliDecompressStream(
            &mut left,
            read,
            bytes,
            &mut room,
            at,
            out,
            &mut 0,
            &mut self.0,
        )
    }
    fn error(&self) -> String {
        let name = format!("{:?}", self.0.error_code);
        name.trim_start_matches("BROTLI_DECODER").into()
    }
}

/// FastLZ 0.5, by Ariya Hidayat, as Godot has it (MIT license).
mod fastlz {
    const MAX_COPY: usize = 32;
    const MAX_LEN: usize = 264;
    const MAX_L1_DISTANCE: usize = 8192;
    const MAX_L2_DISTANCE: usize = 8191;
    const MAX_FAR_DISTANCE: usize = 65535 + MAX_L2_DISTANCE - 1;
    const HASH_LOG: u32 = 13;
    /// Shorter blocks use the first level.
    const LONG: usize = 65536;

    pub fn compress(bytes: &[u8]) -> Vec<u8> {
        if bytes.len() >= 16 {
            return with_level(bytes, bytes.len() >= LONG);
        }
        let mut padded = [0; 16];
        padded[..bytes.len()].copy_from_slice(bytes);
        with_level(&padded, false)
    }

    /// Of at least four bytes.
    fn with_level(input: &[u8], second: bool) -> Vec<u8> {
        let pair = |at: usize| u32::from(input[at]) | u32::from(input[at + 1]) << 8;
        let hash = |at: usize| {
            let v = pair(at);
            ((v ^ pair(at + 1) ^ (v >> (16 - HASH_LOG))) & ((1 << HASH_LOG) - 1)) as usize
        };
        let bound = input.len() - 2;
        let limit = input.len().saturating_sub(13);
        let mut known = vec![0usize; 1 << HASH_LOG];
        let mut out = vec![MAX_COPY as u8 - 1, input[0], input[1]];
        let (mut ip, mut copy) = (2, 2);
        while ip < limit {
            let anchor = ip;
            let run = second
                && input[ip] == input[ip - 1]
                && input[ip] == input[ip + 1]
                && input[ip + 1] == input[ip + 2];
            let (mut distance, mut len) = (1, 3);
            if !run {
                let slot = &mut known[hash(ip)];
                let from = std::mem::replace(slot, anchor);
                distance = anchor - from;
                let most = if second {
                    MAX_FAR_DISTANCE
                } else {
                    MAX_L1_DISTANCE
                };
                let far = second && distance >= MAX_L2_DISTANCE;
                if far {
                    len = 5;
                }
                let same = || input[from..from + len] == input[anchor..anchor + len];
                if distance == 0 || distance >= most || !same() {
                    out.push(input[anchor]);
                    ip = anchor + 1;
                    copy += 1;
                    if copy == MAX_COPY {
                        copy = 0;
                        out.push(MAX_COPY as u8 - 1);
                    }
                    continue;
                }
            }
            ip = anchor + len;
            let mut from = ip - distance;
            if distance == 1 {
                let x = input[ip - 1];
                while ip < bound && input[from] == x {
                    from += 1;
                    ip += 1;
                }
            } else {
                // The first eight comparisons don't look at the bound.
                let mut count = 0;
                while count < 8 || ip < bound {
                    count += 1;
                    let same = input[from] == input[ip];
                    from += 1;
                    ip += 1;
                    if !same {
                        break;
                    }
                }
            }
            if copy > 0 {
                let at = out.len() - copy - 1;
                out[at] = copy as u8 - 1;
            } else {
                out.pop();
            }
            copy = 0;
            ip -= 3;
            len = ip - anchor;
            distance -= 1;
            if second {
                write_second(&mut out, len, distance);
            } else {
                write_first(&mut out, len, distance);
            }
            for _ in 0..2 {
                known[hash(ip)] = ip;
                ip += 1;
            }
            out.push(MAX_COPY as u8 - 1);
        }
        for byte in &input[ip..] {
            out.push(*byte);
            copy += 1;
            if copy == MAX_COPY {
                copy = 0;
                out.push(MAX_COPY as u8 - 1);
            }
        }
        if copy > 0 {
            let at = out.len() - copy - 1;
            out[at] = copy as u8 - 1;
        } else {
            out.pop();
        }
        if second {
            out[0] |= 1 << 5;
        }
        out
    }

    fn write_first(out: &mut Vec<u8>, mut len: usize, distance: usize) {
        let (high, low) = ((distance >> 8) as u8, distance as u8);
        while len > MAX_LEN - 2 {
            out.extend([(7 << 5) + high, (MAX_LEN - 2 - 7 - 2) as u8, low]);
            len -= MAX_LEN - 2;
        }
        match len < 7 {
            true => out.extend([((len as u8) << 5) + high, low]),
            false => out.extend([(7 << 5) + high, (len - 7) as u8, low]),
        }
    }
    fn write_second(out: &mut Vec<u8>, len: usize, distance: usize) {
        let far = distance.checked_sub(MAX_L2_DISTANCE);
        let high = if far.is_some() {
            31
        } else {
            (distance >> 8) as u8
        };
        if len < 7 {
            out.push(((len as u8) << 5) + high);
        } else {
            out.push((7 << 5) + high);
            out.extend(std::iter::repeat_n(255, (len - 7) / 255));
            out.push(((len - 7) % 255) as u8);
        }
        match far {
            Some(far) => out.extend([255, (far >> 8) as u8, far as u8]),
            None => out.push(distance as u8),
        }
    }

    /// At most `size` bytes, or nothing when they don't fit or are broken.
    pub fn decompress(input: &[u8], size: usize) -> Option<Vec<u8>> {
        let second = match input.first()? >> 5 {
            0 => false,
            1 => true,
            _ => return None,
        };
        let mut out: Vec<u8> = vec![];
        let mut control = usize::from(input[0] & 31);
        let mut ip = 1;
        loop {
            if control >= 32 {
                let mut len = (control >> 5) - 1;
                let mut offset = (control & 31) << 8;
                if len == 6 {
                    loop {
                        if ip + 2 > input.len() {
                            return None;
                        }
                        let code = input[ip];
                        ip += 1;
                        len += usize::from(code);
                        if !second || code != 255 {
                            break;
                        }
                    }
                }
                let code = *input.get(ip)?;
                ip += 1;
                let is_far = second && code == 255 && offset == 31 << 8;
                offset += usize::from(code);
                if is_far {
                    if ip + 2 >= input.len() {
                        return None;
                    }
                    offset = usize::from(input[ip]) << 8 | usize::from(input[ip + 1]);
                    offset += MAX_L2_DISTANCE;
                    ip += 2;
                }
                len += 3;
                if out.len() + len > size {
                    return None;
                }
                let from = out.len().checked_sub(offset + 1)?;
                for at in from..from + len {
                    out.push(out[at]);
                }
            } else {
                let count = control + 1;
                if out.len() + count > size {
                    return None;
                }
                out.extend(input.get(ip..ip + count)?);
                ip += count;
            }
            let end = input.len() - if second { 0 } else { 1 };
            if ip >= end {
                return Some(out);
            }
            control = input[ip].into();
            ip += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_go_both_ways() {
        let noise = |n: u32| (n.wrapping_mul(2_654_435_761) >> 24) as u8;
        let contents: [Vec<u8>; 4] = [
            vec![1, 2, 3],
            b"abcabcabcabcabcabcabcabcabcabcabcabc".repeat(9),
            (0..100_000).map(|n| noise(n % 9000 + n / 30_000)).collect(),
            vec![7; 70_000],
        ];
        for bytes in contents {
            for mode in [FASTLZ, DEFLATE, ZSTD, GZIP] {
                let small = compress(&bytes, mode).unwrap();
                let size = bytes.len() as i64;
                assert_eq!(decompress(&small, size, mode).unwrap(), bytes, "{mode}");
            }
        }
    }
}
