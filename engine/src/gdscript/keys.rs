//! The names of keys, as `keyboard.cpp` has them.

/// What a key code holds besides the key.
pub const CODE: i64 = (1 << 23) - 1;
pub const COMMAND_OR_CONTROL: i64 = 1 << 24;
pub const SHIFT: i64 = 1 << 25;
pub const ALT: i64 = 1 << 26;
pub const META: i64 = 1 << 27;
pub const CTRL: i64 = 1 << 28;

pub const KEY_SHIFT: i64 = 0x40_0015;
pub const KEY_CTRL: i64 = 0x40_0016;
pub const KEY_META: i64 = 0x40_0017;
pub const KEY_ALT: i64 = 0x40_0018;
const UNKNOWN: i64 = 0x7f_ffff;

/// The first code of each run, and the names of its keys.
const NAMES: [(i64, &str); 12] = [
    (
        0x20,
        "Space|Exclam|QuoteDbl|NumberSign|Dollar|Percent|Ampersand|Apostrophe|ParenLeft|ParenRight|Asterisk|Plus|Comma|Minus|Period|Slash|0|1|2|3|4|5|6|7|8|9|Colon|Semicolon|Less|Equal|Greater|Question|At|A|B|C|D|E|F|G|H|I|J|K|L|M|N|O|P|Q|R|S|T|U|V|W|X|Y|Z|BracketLeft|BackSlash|BracketRight|AsciiCircum|UnderScore|QuoteLeft",
    ),
    (0x7b, "BraceLeft|Bar|BraceRight|AsciiTilde"),
    (0xa5, "Yen"),
    (0xa7, "Section"),
    (
        0x400001,
        "Escape|Tab|Backtab|Backspace|Enter|Kp Enter|Insert|Delete|Pause|Print|SysReq|Clear|Home|End|Left|Up|Right|Down|PageUp|PageDown|Shift|Ctrl",
    ),
    (
        0x400019,
        "CapsLock|NumLock|ScrollLock|F1|F2|F3|F4|F5|F6|F7|F8|F9|F10|F11|F12|F13|F14|F15|F16|F17|F18|F19|F20|F21|F22|F23|F24|F25|F26|F27|F28|F29|F30|F31|F32|F33|F34|F35",
    ),
    (0x400042, "Menu|Hyper"),
    (0x400045, "Help"),
    (
        0x400048,
        "Back|Forward|Stop|Refresh|VolumeDown|VolumeMute|VolumeUp",
    ),
    (
        0x400054,
        "MediaPlay|MediaStop|MediaPrevious|MediaNext|MediaRecord|HomePage|Favorites|Search|StandBy|OpenURL|LaunchMail|LaunchMedia|Launch0|Launch1|Launch2|Launch3|Launch4|Launch5|Launch6|Launch7|Launch8|Launch9|LaunchA|LaunchB|LaunchC|LaunchD|LaunchE|LaunchF|Globe|On-screen keyboard|JIS Eisu|JIS Kana",
    ),
    (
        0x400081,
        "Kp Multiply|Kp Divide|Kp Subtract|Kp Period|Kp Add|Kp 0|Kp 1|Kp 2|Kp 3|Kp 4|Kp 5|Kp 6|Kp 7|Kp 8|Kp 9",
    ),
    (0x7fffff, "Unknown"),
];
/// Every name of these keys, and first the one of this platform.
const ALIASES: [(i64, &str); 5] = if cfg!(target_os = "macos") {
    [
        (KEY_META, "Command"),
        (KEY_META, "Windows"),
        (KEY_META, "Meta"),
        (KEY_ALT, "Option"),
        (KEY_ALT, "Alt"),
    ]
} else if cfg!(windows) {
    [
        (KEY_META, "Windows"),
        (KEY_META, "Command"),
        (KEY_META, "Meta"),
        (KEY_ALT, "Alt"),
        (KEY_ALT, "Option"),
    ]
} else {
    [
        (KEY_META, "Meta"),
        (KEY_META, "Windows"),
        (KEY_META, "Command"),
        (KEY_ALT, "Alt"),
        (KEY_ALT, "Option"),
    ]
};

fn named() -> impl Iterator<Item = (i64, &'static str)> {
    let runs = NAMES.iter().flat_map(|(first, names)| {
        let names = names.split('|').enumerate();
        names.map(move |(i, name)| (first + i as i64, name))
    });
    runs.chain(ALIASES)
}

/// `find_keycode_name`. Empty for a key without a name.
pub fn name(key: i64) -> &'static str {
    named()
        .find(|(code, _)| *code == key)
        .map_or("", |(_, name)| name)
}

/// `keycode_get_string`, with the modifiers the code holds.
pub fn show(code: i64) -> String {
    let mac = cfg!(target_os = "macos");
    let mut parts: Vec<String> = [
        (COMMAND_OR_CONTROL, KEY_CTRL, !mac),
        (CTRL, KEY_CTRL, true),
        (ALT, KEY_ALT, true),
        (SHIFT, KEY_SHIFT, true),
        (COMMAND_OR_CONTROL, KEY_META, mac),
        (META, KEY_META, true),
    ]
    .into_iter()
    .filter(|(mask, _, here)| *here && code & mask != 0)
    .map(|(_, key, _)| name(key).into())
    .collect();
    let key = code & CODE;
    if key != 0 {
        parts.push(match name(key) {
            "" => char::from_u32(key as u32).unwrap_or('\u{fffd}').into(),
            name => name.into(),
        });
    }
    parts.join("+")
}

/// `find_keycode`. Zero for a key without a name.
pub fn find(written: &str) -> i64 {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let mut parts = written.split('+').rev();
    let last = parts.next().unwrap_or_default();
    let key = named().find(|(_, name)| same(name, last));
    parts.fold(key.map_or(0, |(code, _)| code), |code, part| {
        let modifiers = [
            (KEY_SHIFT, SHIFT),
            (KEY_CTRL, CTRL),
            (KEY_META, META),
            (KEY_ALT, ALT),
        ];
        let found = modifiers.iter().find(|(key, _)| same(name(*key), part));
        code | found.map_or(0, |(_, mask)| *mask)
    })
}

/// `keycode_has_unicode`.
pub fn has_unicode(key: i64) -> bool {
    let is_keypad = (0x40_0081..=0x40_008f).contains(&key);
    key < 0x40_0000 || is_keypad || key == UNKNOWN || name(key).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_written_and_found() {
        let shifted = SHIFT | CTRL | i64::from(b'B');
        assert_eq!(show(shifted), "Ctrl+Shift+B");
        assert_eq!(find("shift+ctrl+b"), shifted);
        assert_eq!(show(0xe9), "é");
        assert_eq!(name(0x40_0016), "Ctrl");
        assert_eq!(name(0x40_0017), name(KEY_META));
        assert_eq!(find("F35"), 0x40_003e);
        assert_eq!(find("nothing"), 0);
    }
}
