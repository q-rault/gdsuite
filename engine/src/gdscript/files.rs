//! `FileAccess`: files of the system, of a pack, compressed and encrypted.
use super::{
    builtins, bytes, compression,
    disk::{self, CANT_OPEN, FAILED, From, Stream, UNAVAILABLE},
    faults::{failed, refused, report, warn},
    marshalls,
    object::{Native, Obj},
    settings::simplify,
    strings, system,
    value::{Value, array, text},
};
use aes::{
    Aes256,
    cipher::{BlockEncrypt, KeyInit},
};
use anyhow::{Context, Result, bail, ensure};
use gdanalyzer::types::VariantType as T;
use md5::{Digest, Md5};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
};

const READ: i64 = 1;
const WRITE: i64 = 2;
const READ_WRITE: i64 = 3;
const WRITE_READ: i64 = 7;

const BAD_PATH: i64 = 9;
const CANT_WRITE: i64 = 13;
const CANT_READ: i64 = 14;
const UNRECOGNIZED: i64 = 15;
const CORRUPT: i64 = 16;
const END: i64 = 18;
const INVALID_PARAMETER: i64 = 31;

const CLOSED: &str = "File must be opened before use.";
const NOT_TO_READ: &str = "File has not been opened in read mode.";
const NOT_TO_WRITE: &str = "File has not been opened in write mode.";
const BLOCK: u32 = 4096;
const COMPRESSED: &[u8] = b"GCPF";
const ENCRYPTED: u32 = 0x4345_4447;

thread_local! {
    static OPEN_ERROR: Cell<i64> = const { Cell::new(0) };
}

// ---- Paths ----

/// Where a file is, as Godot tells it and for the system.
pub struct Place {
    pub shown: String,
    pub native: PathBuf,
}

/// `FileAccess::fix_path`, with what the system adds to it.
pub fn place(path: &str) -> Result<Place> {
    ensure!(
        !path.starts_with("pipe://"),
        "pipes are unsupported: {path}"
    );
    let path = path.replace('\\', "/");
    let found = match path.strip_prefix("user://") {
        Some(name) => format!("{}/{name}", system::user_folder()?),
        None if path.starts_with("uid://") => match system::located(&path) {
            Some(path) => system::in_project(&path)?,
            None => {
                system::unknown_uid(&path);
                String::new()
            }
        },
        None => system::in_project(&path)?,
    };
    let full = disk::from(&system::working_folder()?, &found);
    let shown = match cfg!(windows) {
        true => simplify(&full),
        false => found,
    };
    let native = match &*shown {
        // Linux doesn't take it for the current folder.
        "" => PathBuf::new(),
        _ => disk::native(if cfg!(windows) { &shown } else { &full }),
    };
    Ok(Place { shown, native })
}

// ---- The kinds of files ----

/// A file of the system.
struct Disk {
    stream: Option<Stream>,
    path: String,
    place: Place,
    mode: i64,
    error: i64,
    /// What was last done, as a stream can't both read and write without a pause.
    last: i64,
}
/// A file of the pack that runs.
struct Packed {
    bytes: Option<Vec<u8>>,
    size: i64,
    path: String,
    at: i64,
    ended: bool,
}
enum Base {
    Disk(Disk),
    Pack(Packed),
}

struct Compressed {
    base: Option<Base>,
    writing: bool,
    mode: u32,
    block: u32,
    /// All of it when it is written, and the current block when it is read.
    bytes: Vec<u8>,
    at: u64,
    size: u64,
    /// Where each block is, and its size.
    blocks: Vec<(u64, u32)>,
    current: usize,
    at_end: bool,
    ended: bool,
}
struct Encrypted {
    base: Option<Base>,
    writing: bool,
    key: Vec<u8>,
    iv: Vec<u8>,
    bytes: Vec<u8>,
    at: u64,
    ended: bool,
}
enum Kind {
    Base(Base),
    Compressed(Compressed),
    Encrypted(Encrypted),
}

pub struct File {
    kind: RefCell<Kind>,
    big_endian: Cell<bool>,
    /// The file to remove after use.
    temporary: Option<PathBuf>,
}

impl Drop for File {
    fn drop(&mut self) {
        self.kind.borrow_mut().close();
        if let Some(path) = &self.temporary {
            disk::remove(path);
        }
    }
}

/// An error about a closed file, which systems don't all explain.
fn closed<V>(value: V, explained: bool) -> V {
    let why = if explained || cfg!(unix) { CLOSED } else { "" };
    report("Parameter \"f\" is null.", why);
    value
}
/// The same for a compressed file or one of a pack.
fn gone<V>(value: V, returning: &str) -> V {
    let returning = match returning {
        "" => String::new(),
        returning => format!(" Returning: {returning}"),
    };
    report(
        &format!("Condition \"f.is_null()\" is true.{returning}"),
        CLOSED,
    );
    value
}

impl Disk {
    fn open(path: &str, mode: i64) -> Result<Result<Self, i64>> {
        if disk::is_reserved(path) {
            if mode != READ {
                warn(&format!(
                    "The path :{path} is a reserved Windows system pipe, so it can't be used for \
                     creating files."
                ));
            }
            return Ok(Err(INVALID_PARAMETER));
        }
        let place = place(path)?;
        let how = match mode {
            READ => "rb",
            WRITE => "wb",
            READ_WRITE => "rb+",
            WRITE_READ => "wb+",
            _ => return Ok(Err(INVALID_PARAMETER)),
        };
        if disk::is_folder(&place.native) || place.shown.ends_with(":/") {
            return Ok(Err(CANT_OPEN));
        }
        let reads = if cfg!(windows) {
            mode == READ
        } else {
            mode & READ != 0
        };
        if reads && let Some(stored) = disk::stored_as(&place.native) {
            Self::warn_of_case(path, &place.shown, &stored)?;
        }
        Ok(Stream::open(&place.native, how).map(|stream| Self {
            stream: Some(stream),
            path: path.into(),
            place,
            mode,
            error: 0,
            last: 0,
        }))
    }
    fn warn_of_case(path: &str, shown: &str, stored: &str) -> Result<()> {
        let (path, stored) = if cfg!(unix) {
            (shown, stored.into())
        } else {
            let (scheme, folder) = match path {
                _ if path.starts_with("res://") || path.starts_with("uid://") => {
                    ("res://", system::in_project("res://")?)
                }
                _ if path.starts_with("user://") => ("user://", system::user_folder()?),
                _ if !super::settings::is_absolute(path) => ("", system::working_folder()?),
                // Godot doesn't look at the others.
                _ => return Ok(()),
            };
            let folder = folder.trim_end_matches('/').len() + 1;
            let (Some(asked), Some(inside)) = (shown.get(folder..), stored.get(folder..)) else {
                return Ok(());
            };
            if asked == inside {
                return Ok(());
            }
            (path, format!("{scheme}{inside}"))
        };
        warn(&format!(
            "Case mismatch opening requested file '{path}', stored as '{stored}' in the \
             filesystem. This file will not open when exported to other case-sensitive platforms."
        ));
        Ok(())
    }

    fn check(&mut self, writes: bool) {
        let Some(stream) = &self.stream else {
            return closed((), false);
        };
        self.error = match stream.failed() {
            true if writes => CANT_WRITE,
            _ if !writes && stream.at_end() => END,
            true => CANT_READ,
            false => 0,
        };
    }
    fn both_ways(&self) -> bool {
        cfg!(windows) && matches!(self.mode, READ_WRITE | WRITE_READ)
    }
    fn read(&mut self, size: usize) -> Option<Vec<u8>> {
        let both = self.both_ways();
        let Some(stream) = &self.stream else {
            return closed(None, false);
        };
        if both {
            if self.last == WRITE {
                stream.flush();
            }
            self.last = READ;
        }
        let mut found = vec![0; size];
        let read = stream.read(&mut found);
        found.truncate(read);
        self.check(false);
        Some(found)
    }
    fn write(&mut self, bytes: &[u8]) -> bool {
        let both = self.both_ways();
        let Some(stream) = &self.stream else {
            return closed(false, false);
        };
        if both {
            if self.last == READ && self.error != END {
                stream.seek(0, From::Here);
            }
            self.last = WRITE;
        }
        let written = stream.write(bytes) == bytes.len();
        self.check(true);
        written
    }
    fn seek(&mut self, offset: i64, from: From) {
        let Some(stream) = &self.stream else {
            return closed((), false);
        };
        if !stream.seek(offset, from) {
            self.check(false);
        }
        self.last = 0;
    }
    fn position(&mut self) -> i64 {
        let Some(stream) = &self.stream else {
            return closed(0, true);
        };
        let at = stream.tell();
        if at < 0 {
            self.check(false);
        }
        at
    }
    fn length(&mut self) -> i64 {
        if self.stream.is_none() {
            return closed(0, false);
        }
        let at = self.position();
        let Some(stream) = &self.stream else {
            return 0;
        };
        stream.seek(0, From::End);
        let size = stream.tell();
        stream.seek(at, From::Start);
        size
    }
}

impl Packed {
    fn read(&mut self, size: usize) -> Option<Vec<u8>> {
        let Some(bytes) = &self.bytes else {
            return gone(None, "-1");
        };
        if self.ended {
            return Some(vec![]);
        }
        let mut wanted = size as i64;
        if wanted + self.at > self.size {
            self.ended = true;
            wanted = self.size - self.at;
        }
        let from = self.at as usize;
        self.at += wanted;
        let to = from + wanted.max(0) as usize;
        Some(bytes.get(from..to).unwrap_or_default().to_vec())
    }
    fn seek(&mut self, position: i64) {
        if self.bytes.is_none() {
            return gone((), "");
        }
        self.ended = !(0..=self.size).contains(&position);
        self.at = position;
    }
}

impl Base {
    /// `FileAccess::open`, or its error.
    fn open(path: &str, mode: i64) -> Result<Result<Self, i64>> {
        if mode & WRITE == 0
            && let Some(bytes) = system::packed(path)
        {
            return Ok(Ok(Self::Pack(Packed {
                size: bytes.len() as i64,
                bytes: Some(bytes),
                path: path.into(),
                at: 0,
                ended: false,
            })));
        }
        Ok(Disk::open(path, mode)?.map(Self::Disk))
    }
    fn read(&mut self, size: usize) -> Option<Vec<u8>> {
        match self {
            Self::Disk(file) => file.read(size),
            Self::Pack(file) => file.read(size),
        }
    }
    /// A number. Zeros take the place of missing bytes.
    fn word(&mut self) -> u32 {
        let mut word = [0; 4];
        let found = self.read(4).unwrap_or_default();
        word[..found.len()].copy_from_slice(&found);
        u32::from_le_bytes(word)
    }
    fn write(&mut self, bytes: &[u8]) -> bool {
        match self {
            Self::Disk(file) => file.write(bytes),
            Self::Pack(_) => {
                report("Method/function failed. Returning: false", "");
                false
            }
        }
    }
    fn seek(&mut self, position: i64) {
        match self {
            Self::Disk(file) => file.seek(position, From::Start),
            Self::Pack(file) => file.seek(position),
        }
    }
    fn position(&mut self) -> i64 {
        match self {
            Self::Disk(file) => file.position(),
            Self::Pack(file) => file.at,
        }
    }
    fn length(&mut self) -> i64 {
        match self {
            Self::Disk(file) => file.length(),
            Self::Pack(file) => file.size,
        }
    }
    fn path(&self) -> &str {
        match self {
            Self::Disk(file) => &file.path,
            Self::Pack(file) => &file.path,
        }
    }
    fn absolute(&self) -> &str {
        match self {
            Self::Disk(file) => &file.place.shown,
            Self::Pack(file) => &file.path,
        }
    }
}

impl Compressed {
    /// `FileAccessCompressed::open_internal`.
    fn open(path: &str, mode: i64, format: i64) -> Result<Result<Self, i64>> {
        if mode == READ_WRITE {
            let code = "Condition \"p_mode_flags == READ_WRITE\" is true. Returning: \
                        ERR_UNAVAILABLE";
            return refused(Err(UNAVAILABLE), code, "");
        }
        let mut base = match Base::open(path, mode)? {
            Ok(base) => base,
            Err(error) => return Ok(Err(error)),
        };
        let mut file = Self {
            base: None,
            writing: mode & WRITE != 0,
            mode: format as u32,
            block: BLOCK,
            bytes: vec![],
            at: 0,
            size: 0,
            blocks: vec![],
            current: 0,
            at_end: false,
            ended: false,
        };
        if file.writing {
            file.base = Some(base);
            return Ok(Ok(file));
        }
        if base.read(4).as_deref() != Some(COMPRESSED) {
            return Ok(Err(UNRECOGNIZED));
        }
        file.mode = base.word();
        file.block = base.word();
        if file.block == 0 {
            let why =
                format!("Can't open compressed file '{path}' with block size 0, it is corrupted.");
            let code = "Method/function failed. Returning: ERR_FILE_CORRUPT";
            return refused(Err(CORRUPT), code, &why);
        }
        let size = base.word();
        file.size = size.into();
        let count = size / file.block + 1;
        ensure!(
            i64::from(count) * 4 <= base.length(),
            "the table of the compressed file {path} is broken: unsupported"
        );
        let mut at = base.position() as u64 + u64::from(count) * 4;
        for _ in 0..count {
            let size = base.word();
            file.blocks.push((at, size));
            at += u64::from(size);
        }
        file.base = Some(base);
        Ok(match file.load(0)? {
            true => Ok(file),
            false => Err(CORRUPT),
        })
    }
    /// Reads a block. Tells whether it could.
    fn load(&mut self, block: usize) -> Result<bool> {
        let (at, size) = self.blocks[block];
        let base = self.base.as_mut().context("the file is closed")?;
        base.seek(at as i64);
        let bytes = base.read(size as usize).unwrap_or_default();
        let last = block + 1 == self.blocks.len();
        let size = match last {
            true => self.size % u64::from(self.block),
            false => self.block.into(),
        };
        let found = compression::decompress_block(&bytes, size as usize, self.mode.into())?;
        self.current = block;
        let is_read = found.is_some();
        self.bytes = found.unwrap_or_default();
        Ok(is_read)
    }

    fn read(&mut self, size: usize) -> Result<Option<Vec<u8>>> {
        if size == 0 {
            return Ok(Some(vec![]));
        }
        let code = |condition: &str| format!("Condition \"{condition}\" is true. Returning: -1");
        if self.base.is_none() {
            return refused(None, &code("f.is_null()"), CLOSED);
        }
        if self.writing {
            return refused(None, &code("writing"), NOT_TO_READ);
        }
        let mut found = vec![];
        if self.at_end {
            self.ended = true;
            return Ok(Some(found));
        }
        loop {
            let rest = &self.bytes[self.at as usize..];
            let taken = rest.len().min(size - found.len());
            found.extend(&rest[..taken]);
            self.at += taken as u64;
            if found.len() == size {
                return Ok(Some(found));
            }
            if self.current + 1 == self.blocks.len() {
                self.at_end = true;
                self.ended = true;
                return Ok(Some(found));
            }
            if !self.load(self.current + 1)? {
                return refused(None, &code("ret == -1"), "Compressed file is corrupt.");
            }
            self.at = 0;
        }
    }
    fn write(&mut self, bytes: &[u8]) -> Result<bool> {
        let code = |condition: &str| format!("Condition \"{condition}\" is true. Returning: false");
        if self.base.is_none() {
            return refused(false, &code("f.is_null()"), CLOSED);
        }
        if !self.writing {
            return refused(false, &code("!writing"), NOT_TO_WRITE);
        }
        overwrite(&mut self.bytes, self.at as usize, bytes);
        self.at += bytes.len() as u64;
        Ok(true)
    }
    fn seek(&mut self, position: u64) -> Result<()> {
        if self.base.is_none() {
            return failed("f.is_null()", CLOSED);
        }
        if self.writing {
            if position > self.bytes.len() as u64 {
                return failed("p_position > write_max", "");
            }
            self.at = position;
            return Ok(());
        }
        if position > self.size {
            return failed("p_position > read_total", "");
        }
        if position == self.size {
            self.at_end = true;
            return Ok(());
        }
        (self.at_end, self.ended) = (false, false);
        let block = (position / u64::from(self.block)) as usize;
        if block != self.current && !self.load(block)? {
            return failed("ret == -1", "Compressed file is corrupt.");
        }
        self.at = position % u64::from(self.block);
        Ok(())
    }
    fn length(&self) -> u64 {
        if self.writing {
            self.bytes.len() as u64
        } else {
            self.size
        }
    }
    fn position(&self) -> u64 {
        match self.writing {
            true => self.at,
            false => self.current as u64 * u64::from(self.block) + self.at,
        }
    }
    fn close(&mut self) {
        let Some(mut base) = self.base.take() else {
            return;
        };
        if !self.writing {
            return;
        }
        let count = self.bytes.len() / BLOCK as usize + 1;
        let mut out = COMPRESSED.to_vec();
        for word in [self.mode, BLOCK, self.bytes.len() as u32] {
            out.extend(word.to_le_bytes());
        }
        let table = out.len();
        out.resize(table + count * 4, 0);
        for i in 0..count {
            let from = i * BLOCK as usize;
            let block = &self.bytes[from..self.bytes.len().min(from + BLOCK as usize)];
            let Some(block) = compression::compress_block(block, self.mode.into()) else {
                base.write(&out);
                // It stays open, and fails again when nothing uses it any more.
                self.base = Some(base);
                let why = "FileAccessCompressed: Error compressing data.";
                return report("Condition \"compressed_size < 0\" is true.", why);
            };
            let at = table + i * 4;
            out[at..at + 4].copy_from_slice(&(block.len() as u32).to_le_bytes());
            out.extend(block);
        }
        out.extend(COMPRESSED);
        base.write(&out);
        self.bytes.clear();
    }
}

fn overwrite(all: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    let end = at + bytes.len();
    if end > all.len() {
        all.resize(end, 0);
    }
    all[at..end].copy_from_slice(bytes);
}

/// AES-256 in CFB mode, by whole blocks.
fn cfb(key: &[u8], iv: &[u8], bytes: &mut [u8], encrypts: bool) -> Result<()> {
    let cipher = Aes256::new_from_slice(key).map_err(|e| anyhow::anyhow!("AES: {e}"))?;
    let mut before: [u8; 16] = iv.try_into()?;
    for block in bytes.as_chunks_mut::<16>().0 {
        let mut mask = before.into();
        cipher.encrypt_block(&mut mask);
        let given = *block;
        for (byte, mask) in block.iter_mut().zip(mask) {
            *byte ^= mask;
        }
        before = if encrypts { *block } else { given };
    }
    Ok(())
}

impl Encrypted {
    /// `FileAccessEncrypted::open_and_parse`.
    fn open(mut base: Base, key: Vec<u8>, writes: bool, iv: Vec<u8>) -> Result<Result<Self, i64>> {
        let refuse = |error: i64, condition: &str, name: &str| {
            let code = format!("Condition \"{condition}\" is true. Returning: {name}");
            refused(Err(error), &code, "")
        };
        if key.len() != 32 {
            let name = "ERR_INVALID_PARAMETER";
            return refuse(INVALID_PARAMETER, "p_key.size() != 32", name);
        }
        let mut file = Self {
            base: None,
            writing: writes,
            key,
            iv,
            bytes: vec![],
            at: 0,
            ended: false,
        };
        if writes {
            if file.iv.is_empty() {
                file.iv = vec![0; 16];
                getrandom::fill(&mut file.iv).map_err(|e| anyhow::anyhow!("no random: {e}"))?;
            }
            ensure!(
                file.iv.len() == 16,
                "encrypting a file with {} bytes of initialization vector is unsupported",
                file.iv.len()
            );
            file.base = Some(base);
            return Ok(Ok(file));
        }
        if base.word() != ENCRYPTED {
            let name = "ERR_FILE_UNRECOGNIZED";
            return refuse(UNRECOGNIZED, "magic != 0x43454447", name);
        }
        let hash = base.read(16).unwrap_or_default();
        let size = base.read(8).unwrap_or_default();
        let size = size.try_into().map_or(0, u64::from_le_bytes);
        file.iv = base.read(16).unwrap_or_default();
        file.iv.resize(16, 0);
        let at = base.position() as u64;
        if (base.length() as u64) < at.wrapping_add(size) {
            let condition = "p_base->get_length() < base + length";
            return refuse(CORRUPT, condition, "ERR_FILE_CORRUPT");
        }
        let whole = size.next_multiple_of(16);
        file.bytes = base.read(whole as usize).unwrap_or_default();
        if file.bytes.len() as u64 != whole {
            return refuse(CORRUPT, "blen != ds", "ERR_FILE_CORRUPT");
        }
        cfb(&file.key, &file.iv, &mut file.bytes, false)?;
        file.bytes.truncate(size as usize);
        if Md5::digest(&file.bytes)[..] != hash {
            let code = "Condition \"String::md5(hash) != String::md5(md5d)\" is true. Returning: \
                        ERR_FILE_CORRUPT";
            let why = "The MD5 sum of the decrypted file does not match the expected value. It \
                       could be that the file is corrupt, or that the provided decryption key is \
                       invalid.";
            return refused(Err(CORRUPT), code, why);
        }
        file.base = Some(base);
        Ok(Ok(file))
    }
    fn read(&mut self, size: usize) -> Result<Option<Vec<u8>>> {
        if self.writing {
            let code = "Condition \"writing\" is true. Returning: -1";
            return refused(None, code, NOT_TO_READ);
        }
        let rest = self.bytes.get(self.at as usize..).unwrap_or_default();
        let found = rest[..size.min(rest.len())].to_vec();
        self.at += found.len() as u64;
        self.ended |= found.len() < size;
        Ok(Some(found))
    }
    fn write(&mut self, bytes: &[u8]) -> Result<bool> {
        if !self.writing {
            let code = "Condition \"!writing\" is true. Returning: false";
            return refused(false, code, NOT_TO_WRITE);
        }
        overwrite(&mut self.bytes, self.at as usize, bytes);
        self.at += bytes.len() as u64;
        Ok(true)
    }
    fn seek(&mut self, position: u64) {
        self.at = position.min(self.bytes.len() as u64);
        self.ended = false;
    }
    fn close(&mut self) {
        let Some(mut base) = self.base.take() else {
            return;
        };
        if !self.writing {
            return;
        }
        let mut bytes = std::mem::take(&mut self.bytes);
        // The Linux build of Godot frees the block that it didn't need.
        if cfg!(target_os = "linux") && bytes.is_empty() {
            report("Parameter \"p_ptr\" is null.", "");
        }
        let mut out = ENCRYPTED.to_le_bytes().to_vec();
        out.extend(Md5::digest(&bytes));
        out.extend((bytes.len() as u64).to_le_bytes());
        out.extend(&self.iv);
        bytes.resize(bytes.len().next_multiple_of(16), 0);
        match cfb(&self.key, &self.iv, &mut bytes, true) {
            Ok(()) => out.extend(bytes),
            Err(e) => super::vm::record_error(e),
        }
        base.write(&out);
    }
}

impl Kind {
    fn close(&mut self) {
        match self {
            Self::Base(Base::Disk(file)) => file.stream = None,
            Self::Base(Base::Pack(file)) => file.bytes = None,
            Self::Compressed(file) => file.close(),
            Self::Encrypted(file) => file.close(),
        }
    }
    fn is_open(&self) -> bool {
        match self {
            Self::Base(Base::Disk(file)) => file.stream.is_some(),
            Self::Base(Base::Pack(file)) => file.bytes.is_some(),
            Self::Compressed(file) => file.base.is_some(),
            Self::Encrypted(file) => file.base.is_some(),
        }
    }
    fn base(&self) -> Option<&Base> {
        match self {
            Self::Base(base) => Some(base),
            Self::Compressed(file) => file.base.as_ref(),
            Self::Encrypted(file) => file.base.as_ref(),
        }
    }
    /// At most this many bytes. None when Godot's count of them is -1.
    fn read(&mut self, size: usize) -> Result<Option<Vec<u8>>> {
        match self {
            Self::Base(file) => Ok(file.read(size)),
            Self::Compressed(file) => file.read(size),
            Self::Encrypted(file) => file.read(size),
        }
    }
    fn write(&mut self, bytes: &[u8]) -> Result<bool> {
        match self {
            Self::Base(file) => Ok(file.write(bytes)),
            Self::Compressed(file) => file.write(bytes),
            Self::Encrypted(file) => file.write(bytes),
        }
    }
    fn seek(&mut self, position: i64) -> Result<()> {
        match self {
            Self::Base(file) => file.seek(position),
            Self::Compressed(file) => file.seek(position as u64)?,
            Self::Encrypted(file) => file.seek(position as u64),
        }
        Ok(())
    }
    fn seek_end(&mut self, offset: i64) -> Result<()> {
        match self {
            Self::Base(Base::Disk(file)) => file.seek(offset, From::End),
            Self::Base(Base::Pack(file)) => file.seek(file.size + offset),
            Self::Compressed(file) => {
                file.seek((file.length() as i64).wrapping_add(offset) as u64)?;
            }
            Self::Encrypted(file) => file.seek((file.bytes.len() as i64 + offset) as u64),
        }
        Ok(())
    }
    fn position(&mut self) -> i64 {
        match self {
            Self::Base(file) => file.position(),
            Self::Compressed(file) if file.base.is_none() => gone(0, "0"),
            Self::Compressed(file) => file.position() as i64,
            Self::Encrypted(file) => file.at as i64,
        }
    }
    fn length(&mut self) -> i64 {
        match self {
            Self::Base(file) => file.length(),
            Self::Compressed(file) if file.base.is_none() => gone(0, "0"),
            Self::Compressed(file) => file.length() as i64,
            Self::Encrypted(file) => file.bytes.len() as i64,
        }
    }
    fn ended(&self) -> Result<bool> {
        Ok(match self {
            // Godot stops there.
            Self::Base(Base::Disk(file)) => {
                let stream = file.stream.as_ref();
                let stream = stream.context("eof_reached() of a closed file is unsupported")?;
                stream.at_end()
            }
            Self::Base(Base::Pack(file)) => file.ended,
            Self::Compressed(file) if file.base.is_none() => gone(false, "false"),
            Self::Compressed(file) => !file.writing && file.ended,
            Self::Encrypted(file) => file.ended,
        })
    }
    fn error(&self) -> i64 {
        let ended = match self {
            Self::Base(Base::Disk(file)) => return file.error,
            Self::Base(Base::Pack(file)) => file.ended,
            Self::Compressed(file) => file.ended,
            Self::Encrypted(file) => file.ended,
        };
        if ended { END } else { 0 }
    }
    fn resize(&mut self, size: i64) -> i64 {
        match self {
            Self::Base(Base::Disk(file)) => match &file.stream {
                Some(stream) => stream.resize(size),
                None => closed(FAILED, true),
            },
            _ => UNAVAILABLE,
        }
    }
    fn flush(&mut self) -> Result<()> {
        match self {
            Self::Base(Base::Disk(file)) => {
                match &file.stream {
                    Some(stream) => stream.flush(),
                    None => closed((), false),
                }
                if file.last == WRITE {
                    file.last = 0;
                }
            }
            Self::Base(Base::Pack(_)) => report("Method/function failed.", ""),
            Self::Compressed(file) if file.base.is_none() => gone((), ""),
            Self::Compressed(Compressed { writing, .. })
            | Self::Encrypted(Encrypted { writing, .. }) => {
                if !*writing {
                    failed("!writing", NOT_TO_WRITE)?;
                }
            }
        }
        Ok(())
    }

    // ---- What Godot builds on them ----

    fn number<const N: usize>(&mut self) -> Result<[u8; N]> {
        let found = self.read(N)?.unwrap_or_default();
        let mut number = [0; N];
        number[..found.len()].copy_from_slice(&found);
        Ok(number)
    }
    fn buffer(&mut self, size: i64) -> Result<Vec<u8>> {
        if size < 0 {
            let code = "Condition \"p_length < 0\" is true. Returning: data";
            return refused(vec![], code, "Length of buffer cannot be smaller than 0.");
        }
        if size == 0 {
            return Ok(vec![]);
        }
        ensure!(size <= 1 << 30, "a buffer of {size} bytes is unsupported");
        match self.read(size as usize)? {
            Some(found) => Ok(found),
            // Godot leaves what its memory held.
            None => bail!("the bytes that a closed file gives are unknown"),
        }
    }
    fn line(&mut self) -> Result<String> {
        let mut line = vec![];
        let [mut c] = self.number()?;
        while !self.ended()? {
            if matches!(c, b'\r' | b'\n' | 0) || self.error() != 0 {
                if c == b'\r' {
                    let before = self.position() - 1;
                    if self.number()? != *b"\n" {
                        self.seek(before)?;
                        self.number::<1>()?;
                    }
                }
                break;
            }
            line.push(c);
            [c] = self.number()?;
        }
        Ok(strings::from_utf8(&line))
    }
    fn csv_line(&mut self, delimiter: &str) -> Result<Vec<Value>> {
        let mut only = delimiter.chars();
        let (Some(delimiter), None) = (only.next(), only.next()) else {
            let code = "Condition \"p_delim.length() != 1\" is true. Returning: Vector<String>()";
            let why = "Only single character delimiters are supported to parse CSV lines.";
            return refused(vec![], code, why);
        };
        if delimiter == '"' {
            let code = "Condition \"p_delim[0] == '\"'\" is true. Returning: Vector<String>()";
            let why = "The double quotation mark character (\") is not supported as a delimiter \
                       for CSV lines.";
            return refused(vec![], code, why);
        }
        let mut line = String::new();
        loop {
            if self.ended()? {
                break;
            }
            line += &self.line()?;
            line.push('\n');
            if line.matches('"').count() % 2 == 0 {
                break;
            }
        }
        line.pop();
        let (mut found, mut current, mut quoted) = (vec![], String::new(), false);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                c if !quoted && c == delimiter => found.push(text(std::mem::take(&mut current))),
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    current.push('"');
                }
                '"' => quoted = !quoted,
                c => current.push(c),
            }
        }
        if quoted {
            let path = self.base().map_or("", Base::path);
            warn(&format!(
                "Reached end of file before closing '\"' in CSV file '{path}'."
            ));
        }
        found.push(text(current));
        Ok(found)
    }
    fn all_text(&mut self) -> Result<String> {
        let at = self.position();
        self.seek(0)?;
        let size = self.length();
        let found = self.read(size.max(0) as usize)?;
        let found = match found.filter(|found| found.len() as i64 == size) {
            Some(found) => strings::from_utf8(&found),
            None => refused(
                String::new(),
                "Condition \"r != len\" is true. Returning: String()",
                "",
            )?,
        };
        self.seek(at)?;
        Ok(found)
    }
}

// ---- The methods ----

impl File {
    pub fn is_big_endian(&self) -> bool {
        self.big_endian.get()
    }
    pub fn set_big_endian(&self, big: bool) -> Result<()> {
        if let Kind::Base(Base::Pack(Packed { bytes: None, .. })) = &*self.kind.borrow() {
            return failed("f.is_null()", CLOSED);
        }
        self.big_endian.set(big);
        Ok(())
    }
    /// A number in the order of the file's bytes.
    fn take<const N: usize>(&self) -> Result<[u8; N]> {
        let mut number = self.kind.borrow_mut().number::<N>()?;
        if self.big_endian.get() {
            number.reverse();
        }
        Ok(number)
    }
    fn put<const N: usize>(&self, mut number: [u8; N]) -> Result<bool> {
        if self.big_endian.get() {
            number.reverse();
        }
        self.kind.borrow_mut().write(&number)
    }

    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let file = || self.kind.borrow_mut();
        let size = |text: &str| (text.len() as u32).to_le_bytes();
        let delimiter = |at: usize| args.get(at).map_or(Ok(",".into()), Value::to_text);
        Ok(Some(match (name, args) {
            ("is_open", []) => Value::Bool(file().is_open()),
            ("close", []) => {
                file().close();
                Value::Nil
            }
            ("flush", []) => {
                file().flush()?;
                Value::Nil
            }
            ("resize", [size]) => Value::Int(file().resize(size.to_int()?)),
            ("get_path", []) => text(file().base().map_or("", Base::path)),
            ("get_path_absolute", []) => text(file().base().map_or("", Base::absolute)),
            ("seek", [position]) => {
                file().seek(position.to_int()?)?;
                Value::Nil
            }
            ("seek_end", rest) => {
                file().seek_end(rest.first().map_or(Ok(0), Value::to_int)?)?;
                Value::Nil
            }
            ("get_position", []) => Value::Int(file().position()),
            ("get_length", []) => Value::Int(file().length()),
            ("eof_reached", []) => Value::Bool(file().ended()?),
            ("get_error", []) => Value::Int(file().error()),

            ("get_8", []) => Value::Int(file().number::<1>()?[0].into()),
            ("get_16", []) => Value::Int(u16::from_le_bytes(self.take()?).into()),
            ("get_32", []) => Value::Int(u32::from_le_bytes(self.take()?).into()),
            ("get_64", []) => Value::Int(i64::from_le_bytes(self.take()?)),
            ("get_half", []) => Value::Float(bytes::from_half(u16::from_le_bytes(self.take()?))),
            ("get_float" | "get_real", []) => Value::Float(f32::from_le_bytes(self.take()?).into()),
            ("get_double", []) => Value::Float(f64::from_le_bytes(self.take()?)),
            ("get_buffer", [size]) => packed(&file().buffer(size.to_int()?)?),
            ("get_line", []) => text(file().line()?),
            ("get_csv_line", _) => words(file().csv_line(&delimiter(0)?)?)?,
            ("get_as_text", []) => text(file().all_text()?),
            ("get_pascal_string", []) => {
                let size = u32::from_le_bytes(self.take()?);
                ensure!(size <= 1 << 30, "a string of {size} bytes is unsupported");
                let found = file().read(size as usize)?.unwrap_or_default();
                ensure!(
                    found.len() == size as usize,
                    "a string with a part missing is unsupported"
                );
                text(strings::from_utf8(&found))
            }
            ("get_var", rest) => {
                let size = u32::from_le_bytes(self.take()?);
                let found = file().buffer(size.into())?;
                if found.len() != size as usize {
                    let code =
                        "Condition \"(uint32_t)buff.size() != len\" is true. Returning: Variant()";
                    return refused(Some(Value::Nil), code, "");
                }
                match marshalls::decode(&found, rest.first().is_some_and(Value::truthy))? {
                    Some((value, _)) => value,
                    None => refused(
                        Value::Nil,
                        "Condition \"err != OK\" is true. Returning: Variant()",
                        "Error when trying to encode Variant.",
                    )?,
                }
            }

            ("store_8", [n]) => Value::Bool(file().write(&[n.to_int()? as u8])?),
            ("store_16", [n]) => Value::Bool(self.put((n.to_int()? as u16).to_le_bytes())?),
            ("store_32", [n]) => Value::Bool(self.put((n.to_int()? as u32).to_le_bytes())?),
            ("store_64", [n]) => Value::Bool(self.put(n.to_int()?.to_le_bytes())?),
            ("store_half", [n]) => {
                Value::Bool(self.put(bytes::to_half(n.to_float()?).to_le_bytes())?)
            }
            ("store_float" | "store_real", [n]) => {
                Value::Bool(self.put((n.to_float()? as f32).to_le_bytes())?)
            }
            ("store_double", [n]) => Value::Bool(self.put(n.to_float()?.to_le_bytes())?),
            ("store_buffer", [buffer]) => {
                let buffer = builtins::bytes(&buffer.lenient(T::PackedByteArray)?)?;
                Value::Bool(buffer.is_empty() || file().write(&buffer)?)
            }
            ("store_string", [line]) => {
                let line = line.to_text()?;
                Value::Bool(line.is_empty() || file().write(line.as_bytes())?)
            }
            ("store_line", [line]) => Value::Bool(self.store_line(&line.to_text()?)?),
            ("store_csv_line", [values, ..]) => {
                let delimiter = delimiter(1)?;
                if delimiter.chars().count() != 1 {
                    let code = "Condition \"p_delim.length() != 1\" is true. Returning: false";
                    return refused(Some(Value::Bool(false)), code, "");
                }
                let values = values.lenient(T::PackedStringArray)?.items();
                let values = values.context("expected texts")?;
                let quoted = |value: &Value| -> Result<String> {
                    let value = value.to_text()?;
                    Ok(
                        match value.contains(['"', '\n']) || value.contains(&*delimiter) {
                            true => format!("\"{}\"", value.replace('"', "\"\"")),
                            false => value.to_string(),
                        },
                    )
                };
                let values = values.iter().map(quoted).collect::<Result<Vec<_>>>()?;
                Value::Bool(self.store_line(&values.join(&delimiter))?)
            }
            ("store_var", [value, rest @ ..]) => {
                let whole = rest.first().is_some_and(Value::truthy);
                let Some(found) = marshalls::encode(value, whole)? else {
                    return refused(
                        Some(Value::Bool(false)),
                        "Condition \"err != OK\" is true. Returning: false",
                        "Error when trying to encode Variant.",
                    );
                };
                let stored = self.put((found.len() as u32).to_le_bytes())?;
                Value::Bool(stored && file().write(&found)?)
            }
            ("store_pascal_string", [line]) => {
                let line = line.to_text()?;
                let stored = self.put(size(&line))?;
                Value::Bool(stored && file().write(line.as_bytes())?)
            }
            _ => return Ok(None),
        }))
    }
    fn store_line(&self, line: &str) -> Result<bool> {
        let mut file = self.kind.borrow_mut();
        Ok((line.is_empty() || file.write(line.as_bytes())?) && file.write(b"\n")?)
    }
}

fn packed(bytes: &[u8]) -> Value {
    marshalls::from_raw(T::PackedByteArray, bytes)
}
fn words(found: Vec<Value>) -> Result<Value> {
    array(found).cast(T::PackedStringArray)
}

// ---- The static methods ----

/// Keeps the error of an opening, and gives the file.
fn opened(found: Result<Kind, i64>, temporary: Option<PathBuf>) -> Value {
    OPEN_ERROR.set(found.as_ref().err().copied().unwrap_or(0));
    found.map_or(Value::Empty(T::Object), |kind| {
        let file = File {
            kind: RefCell::new(kind),
            big_endian: Cell::new(false),
            temporary,
        };
        Value::Object(Obj::with("FileAccess", None, Native::File(file)))
    })
}

/// A file for the project with a name of its own, with the error to keep.
fn create_temp(mode: i64, prefix: &str, extension: &str, keep: bool) -> Result<Value> {
    const WHY: &str = "Error while creating temporary file";
    let refuse = |error: i64, why: String| {
        OPEN_ERROR.set(error);
        let code = "Method/function failed. Returning: Ref<FileAccess>()";
        refused(Value::Empty(T::Object), code, &format!("{WHY}: {why}"))
    };
    for (part, kind) in [(prefix, "prefix"), (extension, "extension")] {
        if !part.is_empty() && !strings::is_file_name(part) {
            return refuse(BAD_PATH, format!("\"{part}\" is not a valid {kind}."));
        }
    }
    let prefix = match prefix {
        "" => String::new(),
        prefix => format!("{prefix}-"),
    };
    let extension = match extension.strip_prefix('.').unwrap_or(extension) {
        "" => String::new(),
        extension => format!(".{extension}"),
    };
    let name = system::temporary_name();
    let path = disk::join(
        &system::temporary_folder(),
        &format!("{prefix}{name}{extension}"),
    );
    if let Err(error) = Disk::open(&path, WRITE)? {
        return refuse(error, format!("could not create \"{path}\"."));
    }
    match Base::open(&path, mode)? {
        Ok(file) => {
            let own = (!keep).then(|| disk::native(file.absolute()));
            Ok(opened(Ok(Kind::Base(file)), own))
        }
        Err(error) => refuse(error, format!("could not open \"{path}\".")),
    }
}

/// Writes a file that holds only this.
pub fn write_whole(path: &str, bytes: &[u8]) -> Result<Result<(), i64>> {
    Ok(Base::open(path, WRITE)?.map(|mut file| {
        file.write(bytes);
    }))
}
pub fn whole(path: &str) -> Result<Result<Vec<u8>, i64>> {
    let mut file = match Base::open(path, READ)? {
        Ok(file) => file,
        Err(error) => return Ok(Err(error)),
    };
    let size = file.length();
    Ok(Ok(file.read(size.max(0) as usize).unwrap_or_default()))
}

pub fn call(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let word = |at: usize| args.get(at).map_or(Ok("".into()), Value::to_text);
    let int = |at: usize| args.get(at).map_or(Ok(0), Value::to_int);
    let raw = |at: usize| match args.get(at) {
        Some(value) => builtins::bytes(&value.lenient(T::PackedByteArray)?),
        None => Ok(vec![]),
    };
    if name == "create_temp" {
        let keep = args.get(3).is_some_and(Value::truthy);
        return create_temp(int(0)?, &word(1)?, &word(2)?, keep).map(Some);
    }
    let path = word(0)?;
    Ok(Some(match name {
        "open" => opened(Base::open(&path, int(1)?)?.map(Kind::Base), None),
        "get_open_error" => Value::Int(OPEN_ERROR.get()),
        "open_compressed" => {
            let found = Compressed::open(&path, int(1)?, int(2)?)?;
            opened(found.map(Kind::Compressed), None)
        }
        "open_encrypted" | "open_encrypted_with_pass" => {
            let mode = int(1)?;
            let (key, iv) = match name {
                "open_encrypted" => (raw(2)?, raw(3)?),
                _ => (key_of(&word(2)?), vec![]),
            };
            let found = match Base::open(&path, mode)? {
                Ok(base) => Encrypted::open(base, key, mode == WRITE, iv)?,
                Err(error) => Err(error),
            };
            opened(found.map(Kind::Encrypted), None)
        }
        "file_exists" => Value::Bool(exists(&path)?),
        "get_file_as_bytes" | "get_file_as_string" => {
            let found = whole(&path)?;
            OPEN_ERROR.set(found.as_ref().err().copied().unwrap_or(0));
            let found = found.unwrap_or_default();
            match name {
                "get_file_as_bytes" => packed(&found),
                _ => text(strings::from_utf8(&found)),
            }
        }
        "get_md5" | "get_sha256" => {
            let hex = |hash: &[u8]| hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
            text(match whole(&path)? {
                Ok(found) if name == "get_md5" => hex(&Md5::digest(found)),
                Ok(found) => hex(&sha2::Sha256::digest(found)),
                Err(_) => String::new(),
            })
        }
        _ => return about(name, &path, args),
    }))
}

/// The key that a password stands for.
pub fn key_of(password: &str) -> Vec<u8> {
    let hash = Md5::digest(password.as_bytes());
    let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    hash.into_bytes()
}

/// Writes a file, encrypted when there is a key, and gives the error. What it holds is
/// only asked once the file is open.
pub fn save(
    path: &str,
    key: Option<Vec<u8>>,
    content: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<i64> {
    let mut file = match locked(path, WRITE, key)? {
        Ok(file) => file,
        Err(error) => return Ok(error),
    };
    file.write(&content()?)?;
    file.close();
    Ok(0)
}
/// The bytes of a file, or the error.
pub fn load(path: &str, key: Option<Vec<u8>>) -> Result<Result<Vec<u8>, i64>> {
    let mut file = match locked(path, READ, key)? {
        Ok(file) => file,
        Err(error) => return Ok(Err(error)),
    };
    let size = file.length().max(0) as usize;
    Ok(Ok(file.read(size)?.unwrap_or_default()))
}
fn locked(path: &str, mode: i64, key: Option<Vec<u8>>) -> Result<Result<Kind, i64>> {
    Ok(match (Base::open(path, mode)?, key) {
        (Err(error), _) => Err(error),
        (Ok(base), None) => Ok(Kind::Base(base)),
        (Ok(base), Some(key)) => {
            Encrypted::open(base, key, mode == WRITE, vec![])?.map(Kind::Encrypted)
        }
    })
}

/// `FileAccess::exists`.
pub fn exists(path: &str) -> Result<bool> {
    if system::packed(path).is_some() {
        return Ok(true);
    }
    Ok(!disk::is_reserved(path) && disk::is_file(&place(path)?.native))
}

/// What the system knows about a file.
fn about(name: &str, path: &str, args: &[Value]) -> Result<Option<Value>> {
    let packed_size = match system::packed(path) {
        Some(bytes) => Some(bytes.len() as i64),
        None => super::folders::is_packed(path).then_some(-1),
    };
    if let Some(size) = packed_size {
        return Ok(Some(match name {
            "get_modified_time" | "get_access_time" | "get_unix_permissions" => Value::Int(0),
            "get_size" => Value::Int(size),
            "get_hidden_attribute" | "get_read_only_attribute" => Value::Bool(false),
            "get_extended_attribute" => packed(&[]),
            "get_extended_attribute_string" => text(""),
            "get_extended_attributes_list" => words(vec![])?,
            _ if name.starts_with("set_") || name.starts_with("remove_") => Value::Int(UNAVAILABLE),
            _ => return Ok(None),
        }));
    }
    let file = place(path)?.native;
    let attribute = || args.get(1).map_or(Ok("".into()), Value::to_text);
    let code = |returning: &str| format!("Method/function failed. Returning: {returning}");
    Ok(Some(match name {
        "get_modified_time" | "get_access_time" if disk::is_reserved(path) => Value::Int(0),
        "get_modified_time" => Value::Int(disk::times(&file).map_or(0, |times| times[0])),
        "get_access_time" => Value::Int(match disk::times(&file) {
            Some(times) => times[1],
            None => {
                let why = format!("Failed to get access time for: {path}");
                refused(0, &code("0"), &why)?
            }
        }),
        "get_size" if disk::is_reserved(path) => Value::Int(0),
        "get_size" => Value::Int(match std::fs::metadata(&file) {
            Ok(known) if known.is_file() => known.len() as i64,
            _ => refused(-1, &code("-1"), &format!("Failed to get size for: {path}"))?,
        }),
        "get_unix_permissions" => Value::Int(match disk::permissions(&file) {
            Some(mode) => mode,
            None => {
                let why = format!("Failed to get unix permissions for: {path}.");
                refused(0, &code("0"), &why)?
            }
        }),
        "set_unix_permissions" => Value::Int(disk::set_permissions(&file, args[1].to_int()?)),
        "get_hidden_attribute" | "get_read_only_attribute" => {
            ensure!(
                !cfg!(target_os = "macos"),
                "{name}() is unsupported on macOS"
            );
            let wanted = match name {
                "get_hidden_attribute" => disk::HIDDEN,
                _ => disk::READ_ONLY,
            };
            Value::Bool(match disk::attributes(&file) {
                Some(attributes) => attributes & wanted != 0,
                None if cfg!(windows) => no_attributes(false, "false", path)?,
                None => false,
            })
        }
        "set_hidden_attribute" | "set_read_only_attribute" => {
            ensure!(
                !cfg!(target_os = "macos"),
                "{name}() is unsupported on macOS"
            );
            let bit = match name {
                "set_hidden_attribute" => disk::HIDDEN,
                _ => disk::READ_ONLY,
            };
            Value::Int(match disk::attributes(&file) {
                Some(known) => {
                    let wanted = if args[1].truthy() {
                        known | bit
                    } else {
                        known & !bit
                    };
                    match disk::set_attributes(&file, wanted) {
                        true => 0,
                        false => {
                            let why = format!("Failed to set attributes for: {path}");
                            let code = "Condition \"!ok\" is true. Returning: FAILED";
                            refused(FAILED, code, &why)?
                        }
                    }
                }
                None if cfg!(windows) => no_attributes(FAILED, "FAILED", path)?,
                None => UNAVAILABLE,
            })
        }
        "get_extended_attributes_list" => {
            words(disk::all_extended(&file)?.into_iter().map(text).collect())?
        }
        _ if name.contains("_extended_attribute") => {
            let attribute = attribute()?;
            let sets = !name.starts_with("get_");
            if attribute.is_empty() {
                let returning = if sets { "FAILED" } else { "PackedByteArray()" };
                let code = format!(
                    "Condition \"p_attribute_name.is_empty()\" is true. Returning: {returning}"
                );
                report(&code, "");
            }
            let value = args.get(2);
            match name {
                _ if sets && attribute.is_empty() => Value::Int(FAILED),
                "get_extended_attribute" | "get_extended_attribute_string" => {
                    let found = match attribute.is_empty() {
                        true => None,
                        false => disk::extended(&file, &attribute)?,
                    };
                    let found = found.unwrap_or_default();
                    match name {
                        "get_extended_attribute" => packed(&found),
                        _ => text(strings::from_utf8(&found)),
                    }
                }
                "remove_extended_attribute" => {
                    Value::Int((!disk::remove_extended(&file, &attribute)?).into())
                }
                _ => {
                    let value = value.context("no value for the attribute")?;
                    let value = match name {
                        // With the zero that ends the text, if there is one.
                        "set_extended_attribute_string" => match value.to_text()? {
                            value if value.is_empty() => vec![],
                            value => [value.as_bytes(), &[0]].concat(),
                        },
                        _ => builtins::bytes(&value.lenient(T::PackedByteArray)?)?,
                    };
                    Value::Int((!disk::set_extended(&file, &attribute, &value)?).into())
                }
            }
        }
        _ => bail!("FileAccess.{name}() is unsupported"),
    }))
}
fn no_attributes<V>(value: V, returning: &str, path: &str) -> Result<V> {
    let code = format!("Condition \"attrib == ((DWORD)-1)\" is true. Returning: {returning}");
    refused(
        value,
        &code,
        &format!("Failed to get attributes for: {path}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfb_matches_the_vectors_of_nist() {
        // SP 800-38A, F.3.17.
        let bytes = |hex: &str| -> Vec<u8> {
            let digits = hex.as_bytes().as_chunks::<2>().0.iter();
            let digits = digits.map(|d| std::str::from_utf8(d).unwrap());
            digits.map(|d| u8::from_str_radix(d, 16).unwrap()).collect()
        };
        let key = bytes("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4");
        let iv: Vec<u8> = (0..16).collect();
        let plain = bytes("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51");
        let mut text = plain.clone();
        cfb(&key, &iv, &mut text, true).unwrap();
        let expected = "dc7e84bfda79164b7ecd8486985d386039ffed143b28b1c832113c6331e5407b";
        assert_eq!(text, bytes(expected));
        cfb(&key, &iv, &mut text, false).unwrap();
        assert_eq!(text, plain);
    }

    #[test]
    fn a_line_is_read_from_a_pack() {
        let mut file = Kind::Base(Base::Pack(Packed {
            bytes: Some(b"a\r\nb\n\nc".to_vec()),
            size: 7,
            path: String::new(),
            at: 0,
            ended: false,
        }));
        let lines: Vec<_> = (0..4).map(|_| file.line().unwrap()).collect();
        assert_eq!(lines, ["a", "b", "", "c"]);
        assert!(file.ended().unwrap());
    }
}
