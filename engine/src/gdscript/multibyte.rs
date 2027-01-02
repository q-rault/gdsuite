//! Text in the encodings of the system, for `to_multibyte_char_buffer` and
//! `get_string_from_multibyte_char`.
use super::faults::report;
use anyhow::Result;

fn failed<V: Default>(why: &str, condition: &str, returning: &str) -> Result<V> {
    report(
        &format!("{condition} Returning: {returning}"),
        &format!("Conversion failed: {why}"),
    );
    Ok(V::default())
}

/// The code pages of Windows by the names that Godot gives them.
#[cfg(windows)]
const CODE_PAGES: &str = "\
CP_ACP 0 CP_OEMCP 1 CP_MACCP 2 CP_THREAD_ACP 3 CP_SYMBOL 42 IBM037 37 IBM437 437 IBM500 500 \
ASMO-708 708 ASMO-449 709 DOS-710 710 DOS-720 720 IBM737 737 IBM775 775 IBM850 850 \
IBM852 852 IBM855 855 IBM857 857 IBM00858 858 IBM860 860 IBM861 861 DOS-862 862 IBM863 863 \
IBM864 864 IBM865 865 CP866 866 IBM869 869 IBM870 870 WINDOWS-874 874 CP875 875 \
SHIFT_JIS 932 GB2312 936 KS_C_5601-1987 949 BIG5 950 IBM1026 1026 IBM01047 1047 \
IBM01140 1140 IBM01141 1141 IBM01142 1142 IBM01143 1143 IBM01144 1144 IBM01145 1145 \
IBM01146 1146 IBM01147 1147 IBM01148 1148 IBM01149 1149 UTF-16 1200 UNICODEFFFE 1201 \
WINDOWS-1250 1250 WINDOWS-1251 1251 WINDOWS-1252 1252 WINDOWS-1253 1253 WINDOWS-1254 1254 \
WINDOWS-1255 1255 WINDOWS-1256 1256 WINDOWS-1257 1257 WINDOWS-1258 1258 JOHAB 1361 \
MACINTOSH 10000 X-MAC-JAPANESE 10001 X-MAC-CHINESETRAD 10002 X-MAC-KOREAN 10003 \
X-MAC-ARABIC 10004 X-MAC-HEBREW 10005 X-MAC-GREEK 10006 X-MAC-CYRILLIC 10007 \
X-MAC-CHINESESIMP 10008 X-MAC-ROMANIAN 10010 X-MAC-UKRAINIAN 10017 X-MAC-THAI 10021 \
X-MAC-CE 10029 X-MAC-ICELANDIC 10079 X-MAC-TURKISH 10081 X-MAC-CROATIAN 10082 UTF-32 12000 \
UTF-32BE 12001 X-CHINESE_CNS 20000 X-CP20001 20001 X_CHINESE-ETEN 20002 X-CP20003 20003 \
X-CP20004 20004 X-CP20005 20005 X-IA5 20105 X-IA5-GERMAN 20106 X-IA5-SWEDISH 20107 \
X-IA5-NORWEGIAN 20108 US-ASCII 20127 X-CP20261 20261 X-CP20269 20269 IBM273 20273 \
IBM277 20277 IBM278 20278 IBM280 20280 IBM284 20284 IBM285 20285 IBM290 20290 IBM297 20297 \
IBM420 20420 IBM423 20423 IBM424 20424 X-EBCDIC-KOREANEXTENDED 20833 IBM-THAI 20838 \
KOI8-R 20866 IBM871 20871 IBM880 20880 IBM905 20905 IBM00924 20924 EUC-JP 51932 \
X-CP20936 20936 X-CP20949 20949 CP1025 21025 KOI8-U 21866 ISO-8859-1 28591 ISO-8859-2 28592 \
ISO-8859-3 28593 ISO-8859-4 28594 ISO-8859-5 28595 ISO-8859-6 28596 ISO-8859-7 28597 \
ISO-8859-8 28598 ISO-8859-9 28599 ISO-8859-13 28603 ISO-8859-15 28605 X-EUROPA 29001 \
ISO-8859-8-I 38598 ISO-2022-JP 50222 CSISO2022JP 50221 ISO-2022-KR 50225 X-CP50227 50227 \
EBCDIC-JP 50930 EBCDIC-US-JP 50931 EBCDIC-KR 50933 EBCDIC-CN-eXT 50935 EBCDIC-CN 50936 \
EBCDIC-US-CN 50937 EBCDIC-JP-EXT 50939 EUC-CN 51936 EUC-KR 51949 HZ-GB-2312 52936 \
GB18030 54936 X-ISCII-DE 57002 X-ISCII-BE 57003 X-ISCII-TA 57004 X-ISCII-TE 57005 \
X-ISCII-AS 57006 X-ISCII-OR 57007 X-ISCII-KA 57008 X-ISCII-MA 57009 X-ISCII-GU 57010 \
X-ISCII-PA 57011 UTF-7 65000 UTF-8 65001";

const BYTES: &str = "PackedByteArray()";
const TEXT: &str = "String()";

#[cfg(windows)]
fn code_page(encoding: &str) -> Option<u32> {
    let encoding = super::strings::upper(encoding);
    if encoding.is_empty() {
        return Some(0);
    }
    let mut pages = CODE_PAGES.split(' ');
    pages.find(|name| *name == encoding)?;
    pages.next()?.parse().ok()
}
/// What the last call to the system that failed tells.
#[cfg(windows)]
fn system_error() -> String {
    let error = std::io::Error::last_os_error();
    let code = error.raw_os_error().unwrap_or_default();
    let why = error.to_string();
    let why = why.split(" (os error").next().unwrap_or_default();
    format!("Error {code}: {why}")
}

/// The text of some bytes.
#[cfg(windows)]
pub fn decode(encoding: &str, bytes: &[u8]) -> Result<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MultiByteToWideChar(
            page: u32,
            flags: u32,
            bytes: *const u8,
            size: i32,
            text: *mut u16,
            length: i32,
        ) -> i32;
    }
    let Some(page) = code_page(encoding) else {
        return failed("Unknown encoding", "Parameter \"encoding\" is null.", TEXT);
    };
    let size = i32::try_from(bytes.len())?;
    let convert = |text: *mut u16, length: i32| unsafe {
        MultiByteToWideChar(page, 0, bytes.as_ptr(), size, text, length)
    };
    let length = convert(std::ptr::null_mut(), 0);
    let mut wide = vec![0; usize::try_from(length)?];
    if length == 0 || convert(wide.as_mut_ptr(), length) == 0 {
        return failed(&system_error(), "Method/function failed.", TEXT);
    }
    super::strings::from_utf16(&wide)
}
/// The text of some bytes.
#[cfg(not(windows))]
pub fn decode(encoding: &str, bytes: &[u8]) -> Result<String> {
    Ok(super::strings::from_utf8(&convert(
        "UTF-8", encoding, bytes, TEXT,
    )?))
}

/// The bytes of a text, which end with a zero when it isn't empty.
#[cfg(windows)]
pub fn encode(encoding: &str, s: &str) -> Result<Vec<u8>> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WideCharToMultiByte(
            page: u32,
            flags: u32,
            text: *const u16,
            length: i32,
            bytes: *mut u8,
            size: i32,
            default: *const u8,
            used: *mut i32,
        ) -> i32;
    }
    let Some(page) = code_page(encoding) else {
        return failed("Unknown encoding", "Parameter \"encoding\" is null.", BYTES);
    };
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    if !wide.is_empty() {
        wide.push(0);
    }
    let length = i32::try_from(wide.len())?;
    let convert = |bytes: *mut u8, size: i32| unsafe {
        WideCharToMultiByte(
            page,
            0,
            wide.as_ptr(),
            length,
            bytes,
            size,
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    let size = convert(std::ptr::null_mut(), 0);
    let mut bytes = vec![0; usize::try_from(size)?];
    if size == 0 || convert(bytes.as_mut_ptr(), size) == 0 {
        return failed(&system_error(), "Method/function failed.", BYTES);
    }
    Ok(bytes)
}

/// The bytes of a text, which end with a zero when it isn't empty.
#[cfg(not(windows))]
pub fn encode(encoding: &str, s: &str) -> Result<Vec<u8>> {
    let mut input = s.as_bytes().to_vec();
    if !input.is_empty() {
        input.push(0);
    }
    convert(encoding, "UTF-8", &input, BYTES)
}

/// Bytes of one encoding in another one.
#[cfg(not(windows))]
fn convert(to: &str, from: &str, bytes: &[u8], returning: &str) -> Result<Vec<u8>> {
    use std::ffi::CString;
    anyhow::ensure!(
        !to.is_empty() && !from.is_empty(),
        "text in the encoding of the system is unsupported on this platform"
    );
    let mut input = bytes.to_vec();
    let (to, from) = (CString::new(to)?, CString::new(from)?);
    let context = unsafe { libc::iconv_open(to.as_ptr(), from.as_ptr()) };
    if context as isize == -1 {
        let condition = "Condition \"ctx == (gd_iconv_t)(-1)\" is true.";
        return failed("Unknown encoding", condition, returning);
    }
    let mut bytes = vec![0u8; input.len()];
    let mut from = input.as_mut_ptr().cast::<libc::c_char>();
    let (mut left, mut written) = (input.len(), 0);
    let result = loop {
        let mut room = bytes.len() - written;
        let mut to = unsafe { bytes.as_mut_ptr().add(written) }.cast::<libc::c_char>();
        let done = unsafe { libc::iconv(context, &mut from, &mut left, &mut to, &mut room) };
        written = bytes.len() - room;
        if done != usize::MAX {
            break Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::E2BIG) {
            break Err(error);
        }
        bytes.resize(bytes.len() + left.max(16) * 4, 0);
    };
    unsafe { libc::iconv_close(context) };
    if let Err(error) = result {
        let code = error.raw_os_error().unwrap_or_default();
        let why = error.to_string();
        let why = why.split(" (os error").next().unwrap_or_default();
        return failed(
            &format!("{code} - {why}"),
            "Method/function failed.",
            returning,
        );
    }
    bytes.truncate(written);
    Ok(bytes)
}
