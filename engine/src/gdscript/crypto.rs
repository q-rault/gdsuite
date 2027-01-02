//! Hashes, codes of authentication and AES: `core/crypto` and `modules/mbedtls`.
use super::{
    builtins,
    faults::{refused, warn},
    marshalls, strings,
    value::{Value, text},
    writer::{base64, from_base64},
};
use aes::{
    Aes128, Aes256,
    cipher::{BlockDecrypt, BlockEncrypt, KeyInit},
};
use anyhow::{Result, anyhow};
use gdanalyzer::types::VariantType as T;
use md5::{Digest, Md5};
use sha1::Sha1;
use sha2::Sha256;
use std::cell::RefCell;

const FAILED: i64 = 1;
const UNAVAILABLE: i64 = 2;
const UNCONFIGURED: i64 = 3;
const FILE_IN_USE: i64 = 11;
const IN_USE: i64 = 22;
const INVALID_DATA: i64 = 30;
const INVALID_PARAMETER: i64 = 31;

const NO_BYTES: &str = "Returning: PackedByteArray()";

fn packed(bytes: &[u8]) -> Value {
    marshalls::from_raw(T::PackedByteArray, bytes)
}
fn wrong(condition: &str, returning: &str) -> String {
    format!("Condition \"{condition}\" is true. Returning: {returning}")
}

#[derive(Clone)]
enum Hash {
    Md5(Md5),
    Sha1(Sha1),
    Sha256(Sha256),
}
impl Hash {
    fn new(kind: i64) -> Option<Self> {
        Some(match kind {
            0 => Self::Md5(Md5::new()),
            1 => Self::Sha1(Sha1::new()),
            2 => Self::Sha256(Sha256::new()),
            _ => return None,
        })
    }
    fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Md5(hash) => hash.update(bytes),
            Self::Sha1(hash) => hash.update(bytes),
            Self::Sha256(hash) => hash.update(bytes),
        }
    }
    fn finish(self) -> Vec<u8> {
        match self {
            Self::Md5(hash) => hash.finalize().to_vec(),
            Self::Sha1(hash) => hash.finalize().to_vec(),
            Self::Sha256(hash) => hash.finalize().to_vec(),
        }
    }
}

// ---- HashingContext ----

#[derive(Default)]
pub struct Hashing(RefCell<Option<Hash>>);
impl Hashing {
    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let mut hash = self.0.borrow_mut();
        Ok(Some(match (name, args) {
            ("start", [_]) if hash.is_some() => refused(
                Value::Int(IN_USE),
                &wrong("ctx != nullptr", "ERR_ALREADY_IN_USE"),
                "",
            )?,
            ("start", [kind]) => {
                *hash = Hash::new(kind.to_int()?);
                match *hash {
                    Some(_) => Value::Int(0),
                    None => refused(Value::Int(UNAVAILABLE), "Parameter \"ctx\" is null.", "")?,
                }
            }
            ("update", [bytes]) => {
                let bytes = builtins::bytes(bytes)?;
                match &mut *hash {
                    None => refused(Value::Int(UNCONFIGURED), "Parameter \"ctx\" is null.", "")?,
                    Some(_) if bytes.is_empty() => {
                        refused(Value::Int(FAILED), &wrong("len == 0", "FAILED"), "")?
                    }
                    Some(hash) => {
                        hash.update(&bytes);
                        Value::Int(0)
                    }
                }
            }
            ("finish", []) => match hash.take() {
                Some(hash) => packed(&hash.finish()),
                None => refused(packed(&[]), "Parameter \"ctx\" is null.", "")?,
            },
            _ => return Ok(None),
        }))
    }
}

// ---- HMACContext ----

/// A hash of the key and the data, and that of the key and the first one.
struct Code {
    inner: Hash,
    outer: Hash,
}
#[derive(Default)]
pub struct Hmac(RefCell<Option<Code>>);
impl Hmac {
    fn start(&self, kind: i64, key: &[u8]) -> Result<i64> {
        if self.0.borrow().is_some() {
            let code = wrong("key_slot != ((psa_key_id_t)0)", "ERR_FILE_ALREADY_IN_USE");
            return refused(FILE_IN_USE, &code, "HMACContext already started.");
        }
        if key.is_empty() {
            let code = wrong("p_key.is_empty()", "ERR_INVALID_PARAMETER");
            return refused(INVALID_PARAMETER, &code, "Key must not be empty.");
        }
        let Some(hash) = Hash::new(kind).filter(|hash| !matches!(hash, Hash::Md5(_))) else {
            let code = wrong("!allowed", "ERR_INVALID_PARAMETER");
            return refused(INVALID_PARAMETER, &code, "Unsupported hash type.");
        };
        // mbedTLS refuses a key of more than 0xfff8 bits.
        if key.len() > 8191 {
            let code = wrong("ret != ((psa_status_t)0)", "FAILED");
            return refused(FAILED, &code, "Error import key: -134");
        }
        let mut block = match key.len() > 64 {
            true => {
                let mut hash = hash.clone();
                hash.update(key);
                hash.finish()
            }
            false => key.to_vec(),
        };
        block.resize(64, 0);
        let keyed = |mask: u8| {
            let mut hash = hash.clone();
            hash.update(&block.iter().map(|b| b ^ mask).collect::<Vec<_>>());
            hash
        };
        self.0.replace(Some(Code {
            inner: keyed(0x36),
            outer: keyed(0x5c),
        }));
        Ok(0)
    }
    fn update(&self, bytes: &[u8]) -> Result<i64> {
        let mut code = self.0.borrow_mut();
        let Some(code) = &mut *code else {
            let code = wrong("key_slot == ((psa_key_id_t)0)", "ERR_INVALID_DATA");
            return refused(INVALID_DATA, &code, "Start must be called before update.");
        };
        if bytes.is_empty() {
            let code = wrong("p_data.is_empty()", "ERR_INVALID_PARAMETER");
            return refused(INVALID_PARAMETER, &code, "Src must not be empty.");
        }
        code.inner.update(bytes);
        Ok(0)
    }
    fn finish(&self) -> Result<Vec<u8>> {
        let Some(mut code) = self.0.take() else {
            let code = wrong("key_slot == ((psa_key_id_t)0)", "PackedByteArray()");
            return refused(vec![], &code, "Start must be called before finish.");
        };
        code.outer.update(&code.inner.finish());
        Ok(code.outer.finish())
    }
    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        Ok(Some(match (name, args) {
            ("start", [kind, key]) => {
                Value::Int(self.start(kind.to_int()?, &builtins::bytes(key)?)?)
            }
            ("update", [bytes]) => Value::Int(self.update(&builtins::bytes(bytes)?)?),
            ("finish", []) => packed(&self.finish()?),
            _ => return Ok(None),
        }))
    }
}

// ---- AESContext ----

enum Cipher {
    Short(Box<Aes128>),
    Long(Box<Aes256>),
}
impl Cipher {
    fn new(key: &[u8]) -> Result<Self> {
        let wrong = |e| anyhow!("AES: {e}");
        Ok(match key.len() {
            16 => Self::Short(Aes128::new_from_slice(key).map_err(wrong)?.into()),
            _ => Self::Long(Aes256::new_from_slice(key).map_err(wrong)?.into()),
        })
    }
    fn apply(&self, block: &mut [u8; 16], encrypts: bool) {
        let block = block.into();
        match (self, encrypts) {
            (Self::Short(aes), true) => aes.encrypt_block(block),
            (Self::Short(aes), false) => aes.decrypt_block(block),
            (Self::Long(aes), true) => aes.encrypt_block(block),
            (Self::Long(aes), false) => aes.decrypt_block(block),
        }
    }
}

struct Started {
    cipher: Cipher,
    encrypts: bool,
    /// The last encrypted block, when each one depends on it.
    chain: Option<[u8; 16]>,
}
#[derive(Default)]
pub struct Aes(RefCell<Option<Started>>);
impl Aes {
    fn start(&self, mode: i64, key: &[u8], iv: &[u8]) -> Result<i64> {
        let refuse = |error: i64, condition: &str, name: &str, why: &str| {
            refused(error, &wrong(condition, name), why)
        };
        let invalid = "ERR_INVALID_PARAMETER";
        if self.0.borrow().is_some() {
            let why = "AESContext already started. Call 'finish' before starting a new one.";
            return refuse(IN_USE, "mode != MODE_MAX", "ERR_ALREADY_IN_USE", why);
        }
        if !(0..4).contains(&mode) {
            let condition = "p_mode < 0 || p_mode >= MODE_MAX";
            return refuse(
                INVALID_PARAMETER,
                condition,
                invalid,
                "Invalid mode requested.",
            );
        }
        if !matches!(key.len(), 16 | 32) {
            let condition = "key_bits != 128 && key_bits != 256";
            let why = "AES key must be either 16 or 32 bytes";
            return refuse(INVALID_PARAMETER, condition, invalid, why);
        }
        let chain = match (mode >= 2, <[u8; 16]>::try_from(iv)) {
            (true, Ok(iv)) => Some(iv),
            (true, Err(_)) => {
                let condition = "ctx_cipher == AESCipher::CBC && iv.size() != 16";
                let why = "The initialization vector (IV) must be exactly 16 bytes.";
                return refuse(INVALID_PARAMETER, condition, invalid, why);
            }
            (false, _) => {
                if !iv.is_empty() {
                    warn(
                        "ECB mode does not require an initialization vector (IV). Pass an empty \
                         IV argument when using ECB.",
                    );
                }
                None
            }
        };
        self.0.replace(Some(Started {
            cipher: Cipher::new(key)?,
            encrypts: mode % 2 == 0,
            chain,
        }));
        Ok(0)
    }
    fn update(&self, mut bytes: Vec<u8>) -> Result<Vec<u8>> {
        let mut started = self.0.borrow_mut();
        let Some(started) = &mut *started else {
            let code = wrong("mode < 0 || mode >= MODE_MAX", "PackedByteArray()");
            let why = "AESContext not started. Call 'start' before calling 'update'.";
            return refused(vec![], &code, why);
        };
        if !bytes.len().is_multiple_of(16) {
            let why = "The number of bytes to be encrypted must be multiple of 16. Add padding if \
                       needed";
            return refused(vec![], &wrong("len % 16", "PackedByteArray()"), why);
        }
        let mix = |block: &mut [u8; 16], with: &[u8; 16]| {
            block.iter_mut().zip(with).for_each(|(a, b)| *a ^= b);
        };
        for block in bytes.as_chunks_mut::<16>().0 {
            let given = *block;
            if let (Some(before), true) = (&started.chain, started.encrypts) {
                mix(block, before);
            }
            started.cipher.apply(block, started.encrypts);
            if let Some(before) = &mut started.chain {
                if !started.encrypts {
                    mix(block, before);
                }
                *before = if started.encrypts { *block } else { given };
            }
        }
        Ok(bytes)
    }
    pub fn call(&self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        Ok(Some(match (name, args) {
            ("start", [mode, key, rest @ ..]) => {
                let iv = rest.first().map_or(Ok(vec![]), builtins::bytes)?;
                Value::Int(self.start(mode.to_int()?, &builtins::bytes(key)?, &iv)?)
            }
            ("update", [bytes]) => packed(&self.update(builtins::bytes(bytes)?)?),
            ("get_iv_state", []) => refused(
                packed(&[]),
                &format!("Method/function failed. {NO_BYTES}"),
                "Calling 'get_iv_state' is no longer supported.",
            )?,
            ("finish", []) => {
                self.0.take();
                Value::Nil
            }
            _ => return Ok(None),
        }))
    }
}

// ---- Crypto ----

/// The methods of Crypto that need no key of their own.
pub fn call(name: &str, args: &[Value]) -> Result<Option<Value>> {
    Ok(Some(match (name, args) {
        ("generate_random_bytes", [size]) => {
            let size = super::lists::int(std::slice::from_ref(size), 0, 0)?;
            let Ok(size) = usize::try_from(size) else {
                let code = wrong("p_bytes < 0", "PackedByteArray()");
                return refused(Some(packed(&[])), &code, "");
            };
            let mut bytes = vec![0; size];
            getrandom::fill(&mut bytes).map_err(|e| anyhow!("no random: {e}"))?;
            packed(&bytes)
        }
        ("hmac_digest", [kind, key, message]) => {
            let hmac = Hmac::default();
            let code = wrong("err != OK", "PackedByteArray()");
            if hmac.start(kind.to_int()?, &builtins::bytes(key)?)? != 0
                || hmac.update(&builtins::bytes(message)?)? != 0
            {
                return refused(Some(packed(&[])), &code, "");
            }
            packed(&hmac.finish()?)
        }
        ("constant_time_compare", [a, b]) => {
            let (a, b) = (builtins::bytes(a)?, builtins::bytes(b)?);
            let differs = a.iter().zip(&b).fold(0, |all, (a, b)| all | (a ^ b));
            Value::Bool(a.len() == b.len() && std::hint::black_box(differs) == 0)
        }
        _ => return Ok(None),
    }))
}

// ---- Marshalls ----

/// The singleton that turns values into base64 and back.
pub fn marshalls(name: &str, args: &[Value]) -> Result<Option<Value>> {
    let Some(first) = args.first() else {
        return Ok(None);
    };
    let flag = args.get(1).is_some_and(Value::truthy);
    let encoded = |bytes: &[u8]| -> Result<Value> {
        match base64(bytes) {
            empty if empty.is_empty() => refused(text(""), &wrong("ret.is_empty()", "ret"), ""),
            found => Ok(text(found)),
        }
    };
    let decoded = |returning: &str| -> Result<Option<Vec<u8>>> {
        let s = first.to_text()?;
        let found = from_base64(&s);
        if found.is_none() {
            let size = if name == "base64_to_raw" {
                "arr_len"
            } else {
                "len"
            };
            let condition = format!(
                "CryptoCore::b64_decode(&w[0], buf.size(), &{size}, (unsigned char \
                 *)cstr.get_data(), strlen) != OK"
            );
            return refused(None, &wrong(&condition, returning), "");
        }
        Ok(found)
    };
    Ok(Some(match name {
        "variant_to_base64" => match marshalls::encode(first, flag)? {
            Some(bytes) => encoded(&bytes)?,
            None => refused(
                text(""),
                &wrong("err != OK", "\"\""),
                "Error when trying to encode Variant.",
            )?,
        },
        "base64_to_variant" => match decoded("Variant()")? {
            Some(bytes) => match marshalls::decode(&bytes, flag)? {
                Some((value, _)) => value,
                None => refused(
                    Value::Nil,
                    &wrong("err != OK", "Variant()"),
                    "Error when trying to decode Variant.",
                )?,
            },
            None => Value::Nil,
        },
        "raw_to_base64" => encoded(&builtins::bytes(first)?)?,
        "base64_to_raw" => packed(&decoded("Vector<uint8_t>()")?.unwrap_or_default()),
        "utf8_to_base64" => match &*first.to_text()? {
            "" => text(""),
            s => encoded(s.as_bytes())?,
        },
        "base64_to_utf8" => text(strings::from_utf8(
            &decoded("String()")?.unwrap_or_default(),
        )),
        _ => return Ok(None),
    }))
}
