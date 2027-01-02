//! From the keys of the system to those of Godot. The tables are those of
//! Godot's `key_mapping_windows.cpp` and `key_mapping_x11.cpp` (MIT license),
//! with the scancodes of SDL in the second.
#![cfg_attr(not(any(windows, test)), allow(dead_code))]
#![cfg_attr(
    not(any(all(target_os = "linux", target_arch = "x86_64"), test)),
    allow(dead_code)
)]
use crate::gdscript::keys;

/// The first code of each run, and the names of its keys.
type Table = &'static [(u32, &'static str)];

/// The virtual keys of Windows.
const VIRTUAL: Table = &[
    (
        0x08,
        "Backspace|Tab|||Clear|Enter|||Shift|Ctrl|Alt|Pause|CapsLock",
    ),
    (0x1b, "Escape"),
    (
        0x20,
        "Space|PageUp|PageDown|End|Home|Left|Up|Right|Down||Print||Print|Insert|Delete|Help|0|1|2|3|4|5|6|7|8|9",
    ),
    (
        0x41,
        "A|B|C|D|E|F|G|H|I|J|K|L|M|N|O|P|Q|R|S|T|U|V|W|X|Y|Z|Meta|Meta|Menu||StandBy|Kp 0|Kp 1|Kp 2|Kp 3|Kp 4|Kp 5|Kp 6|Kp 7|Kp 8|Kp 9|Kp Multiply|Kp Add|Kp Period|Kp Subtract|Kp Period|Kp Divide|F1|F2|F3|F4|F5|F6|F7|F8|F9|F10|F11|F12|F13|F14|F15|F16|F17|F18|F19|F20|F21|F22|F23|F24",
    ),
    (0x90, "NumLock|ScrollLock|Equal"),
    (
        0xa0,
        "Shift|Shift|Ctrl|Ctrl|Menu|Menu|Back|Forward|Refresh|Stop|Search|Favorites|HomePage|VolumeMute|VolumeDown|VolumeUp|MediaNext|MediaPrevious|MediaStop|MediaPlay|LaunchMail|LaunchMedia|Launch0|Launch1|||Semicolon|Equal|Comma|Minus|Period|Slash|QuoteLeft",
    ),
    (0xdb, "BracketLeft|BackSlash|BracketRight|Apostrophe"),
    (0xe2, "Bar|Help"),
    (0xe6, "Clear"),
    (0xf6, "Escape|Tab|||MediaPlay||||Clear"),
];
/// The scancodes of a PC keyboard.
const PLACES: Table = &[
    (
        0x00,
        "Pause|Escape|1|2|3|4|5|6|7|8|9|0|Minus|Equal|Backspace|Tab|Q|W|E|R|T|Y|U|I|O|P|BracketLeft|BracketRight|Enter|Ctrl|A|S|D|F|G|H|J|K|L|Semicolon|Apostrophe|QuoteLeft|Shift|BackSlash|Z|X|C|V|B|N|M|Comma|Period|Slash|Shift|Kp Multiply|Alt|Space|CapsLock|F1|F2|F3|F4|F5|F6|F7|F8|F9|F10|NumLock|ScrollLock|Kp 7|Kp 8|Kp 9|Kp Subtract|Kp 4|Kp 5|Kp 6|Kp Add|Kp 1|Kp 2|Kp 3|Kp 0|Kp Period",
    ),
    (0x56, "Section|F11|F12"),
    (0x5b, "Meta|Meta|Menu"),
    (0x64, "F13|F14|F15|F16|F17|F18|F19|F20|F21|F22|F23"),
    (0x76, "F24"),
];
/// Those of the keys that the first keyboards didn't have.
const EXTENDED: Table = &[
    (0x09, "Menu"),
    (0x10, "MediaPrevious"),
    (0x19, "MediaNext"),
    (0x1c, "Kp Enter"),
    (0x20, "VolumeMute|Launch1|MediaPlay||MediaStop"),
    (0x2e, "VolumeDown||VolumeUp||HomePage|||Kp Divide||Print"),
    (0x3a, "Kp Add"),
    (
        0x45,
        "NumLock||Home|Up|PageUp|Kp Subtract|Left|Kp 5|Right|Kp Add|End|Down|PageDown|Insert|Delete",
    ),
    (0x5d, "Menu||StandBy"),
    (
        0x65,
        "Search|Favorites|Refresh|Stop|Forward|Back|Launch0|LaunchMail|LaunchMedia",
    ),
    (0x78, "MediaRecord"),
];
/// The scancodes of SDL, which are those of USB keyboards.
const USB: Table = &[
    (
        4,
        "A|B|C|D|E|F|G|H|I|J|K|L|M|N|O|P|Q|R|S|T|U|V|W|X|Y|Z|1|2|3|4|5|6|7|8|9|0|Enter|Escape|Backspace|Tab|Space|Minus|Equal|BracketLeft|BracketRight|BackSlash|BackSlash|Semicolon|Apostrophe|QuoteLeft|Comma|Period|Slash|CapsLock|F1|F2|F3|F4|F5|F6|F7|F8|F9|F10|F11|F12|Print|ScrollLock|Pause|Insert|Home|PageUp|Delete|End|PageDown|Right|Left|Down|Up|NumLock|Kp Divide|Kp Multiply|Kp Subtract|Kp Add|Kp Enter|Kp 1|Kp 2|Kp 3|Kp 4|Kp 5|Kp 6|Kp 7|Kp 8|Kp 9|Kp 0|Kp Period|Section|Menu||Equal|F13|F14|F15|F16|F17|F18|F19|F20|F21|F22|F23|F24",
    ),
    (127, "VolumeMute|VolumeUp|VolumeDown|||Comma||||Yen"),
    (224, "Ctrl|Shift|Alt|Meta|Ctrl|Shift|Alt|Meta"),
    (270, "Back|Forward||Refresh"),
];

fn find(table: Table, code: u32) -> Option<i64> {
    let (first, names) = table.iter().rev().find(|(first, _)| *first <= code)?;
    let name = names.split('|').nth((code - first) as usize)?;
    (!name.is_empty()).then(|| keys::find(name))
}

/// The key of a virtual key of Windows, or zero.
pub fn of_virtual(code: u32) -> i64 {
    find(VIRTUAL, code).unwrap_or(0)
}
/// The key at a place of a PC keyboard, or zero.
pub fn at_place(scan: u32, is_extended: bool) -> i64 {
    let extended = is_extended.then(|| find(EXTENDED, scan)).flatten();
    extended.or_else(|| find(PLACES, scan)).unwrap_or(0)
}
/// The key at a place of a keyboard, or zero, with the scancode of SDL.
pub fn at_usb(scan: u32) -> i64 {
    find(USB, scan).unwrap_or(0)
}

/// `fix_unicode`: no control characters.
pub fn written(character: u32) -> i64 {
    match character {
        0x7f => 0,
        0x20.. => character.into(),
        _ => 0,
    }
}
/// `fix_key_label`: what the key writes, as a capital.
pub fn label(character: u32, key: i64) -> i64 {
    match written(character) {
        0 => key,
        _ => char::from_u32(character).map_or(character.into(), |c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(one), None) => i64::from(u32::from(one)),
                _ => character.into(),
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_of_the_tables_is_a_key() {
        for (first, names) in [VIRTUAL, PLACES, EXTENDED, USB].concat() {
            for name in names.split('|').filter(|name| !name.is_empty()) {
                assert_ne!(keys::find(name), 0, "{name} after {first}");
            }
        }
    }

    #[test]
    fn keys_are_where_the_system_has_them() {
        let key = keys::find;
        for (code, name) in [
            (0x0d, "Enter"),
            (0x28, "Down"),
            (0x2e, "Delete"),
            (0x39, "9"),
            (0x5a, "Z"),
            (0x5d, "Menu"),
            (0x69, "Kp 9"),
            (0x6f, "Kp Divide"),
            (0x87, "F24"),
            (0xb7, "Launch1"),
            (0xc0, "QuoteLeft"),
            (0xfe, "Clear"),
        ] {
            assert_eq!(of_virtual(code), key(name), "{name}");
        }
        for (code, extended, name) in [
            (0x39, false, "Space"),
            (0x53, false, "Kp Period"),
            (0x53, true, "Delete"),
            (0x1c, true, "Kp Enter"),
            (0x1d, true, "Ctrl"),
            (0x37, true, "Print"),
            (0x6d, true, "LaunchMedia"),
            (0x6e, false, "F23"),
        ] {
            assert_eq!(at_place(code, extended), key(name), "{name}");
        }
        for (code, name) in [
            (29, "Z"),
            (57, "CapsLock"),
            (82, "Up"),
            (99, "Kp Period"),
            (100, "Section"),
            (115, "F24"),
            (231, "Meta"),
        ] {
            assert_eq!(at_usb(code), key(name), "{name}");
        }
        assert_eq!([of_virtual(0x07), at_place(0x55, false), at_usb(0)], [0; 3]);
    }

    #[test]
    fn labels_are_capitals() {
        assert_eq!(label('é'.into(), 1), i64::from(u32::from('É')));
        assert_eq!(label('ß'.into(), 1), i64::from(u32::from('ß')));
        assert_eq!(label(8, 1), 1);
        assert_eq!(written(0x7f), 0);
    }
}
