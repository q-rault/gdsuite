//! The keys of each system. The editor writes its shortcuts as macOS has them,
//! such as `cmd-shift-z` or « ⌘⇧Z ». On the other systems, this turns ⌘ into
//! Ctrl, for the keys themselves and in what the interface says about them.

use gpui::{Keystroke, Modifiers, SharedString};
use std::borrow::Cow;

/// Whether the shortcuts use ⌘. Elsewhere, they use Ctrl.
pub(crate) const MAC: bool = cfg!(target_os = "macos");

/// The shortcuts whose ⌘ cannot just become Ctrl: they also hold ⌃, or another
/// one would then have the same keys. These are the keys that Godot 4.8 has
/// outside macOS, but for ⌃⌘B, which Godot does not have.
const ELSEWHERE: &[(&str, &str)] = &[
    ("ctrl-cmd-o", "alt-shift-o"),
    ("ctrl-cmd-1", "ctrl-f1"),
    ("ctrl-cmd-2", "ctrl-f2"),
    ("ctrl-cmd-3", "ctrl-f3"),
    ("ctrl-cmd-4", "ctrl-f4"),
    ("ctrl-cmd-b", "ctrl-b"),
    ("ctrl-cmd-f", "shift-f11"),
    ("cmd-shift-d", "ctrl-shift-f11"),
    ("ctrl-cmd-j", "ctrl-alt-f"),
    ("ctrl-cmd-left", "alt-left"),
    ("alt-cmd-left", "alt-left"),
    ("ctrl-cmd-y", "f7"),
    ("ctrl-alt-cmd-q", "ctrl-shift-q"),
    // Go to a function has its keys, then a particle system and the left panels.
    ("cmd-alt-f", "ctrl-r"),
    ("cmd-r", "f6"),
    ("cmd-b", "f5"),
    // The next breakpoint has Ctrl+. in the scripts.
    ("cmd-.", "f8"),
];

/// The same for a code editor in hand, before `ELSEWHERE`: some keys of macOS
/// mean something else there, such as ⌘G, which also groups nodes.
const CODE: &[(&str, &str)] = &[
    ("cmd-l", "ctrl-g"),
    ("cmd-g", "f3"),
    ("cmd-shift-g", "shift-f3"),
    ("cmd-shift-c", "ctrl-shift-d"),
    ("cmd-shift-down", "ctrl-alt-down"),
    ("cmd-alt-shift-b", "ctrl-b"),
    ("cmd-ctrl-f", "alt-f"),
    ("cmd-ctrl-j", "ctrl-alt-f"),
    ("cmd-ctrl-s", "alt-shift-s"),
    ("alt-shift-space", "alt-f1"),
];

/// Whether the key of the shortcuts is held: ⌘, or Ctrl.
pub(crate) fn command(held: Modifiers) -> bool {
    if MAC { held.platform } else { held.control }
}

/// The key of the shortcuts, held alone, for the tests.
pub(crate) const COMMAND: Modifiers = Modifiers { control: !MAC, alt: false, shift: false, platform: MAC, function: false };

/// A shortcut of macOS as this system has it.
pub(crate) fn local(keys: &str) -> Cow<'_, str> {
    if MAC { keys.into() } else { elsewhere(keys) }
}

/// The same in a code editor.
pub(crate) fn code(keys: &str) -> Cow<'_, str> {
    if MAC { keys.into() } else { code_elsewhere(keys) }
}

pub(crate) fn code_elsewhere(keys: &str) -> Cow<'_, str> {
    CODE.iter().find(|(mac, _)| *mac == keys).map_or_else(|| elsewhere(keys), |(_, other)| (*other).into())
}

pub(crate) fn elsewhere(keys: &str) -> Cow<'_, str> {
    match ELSEWHERE.iter().find(|(mac, _)| *mac == keys) {
        Some((_, other)) => (*other).into(),
        None if keys.contains("cmd-") => keys.replace("cmd-", "ctrl-").into(),
        None => keys.into(),
    }
}

/// A key just pressed in a code editor, as it would be on macOS, for the code
/// that reads keys itself. None for the Windows key, which is not ⌘.
pub(crate) fn as_mac(key: &Keystroke) -> Option<Cow<'_, Keystroke>> {
    if MAC { Some(Cow::Borrowed(key)) } else { from_elsewhere(key).map(Cow::Owned) }
}

fn from_elsewhere(key: &Keystroke) -> Option<Keystroke> {
    let held = key.modifiers;
    if held.platform {
        return None;
    }
    let mut key = key.clone();
    let same = |keys: &'static str| Keystroke::parse(keys).is_ok_and(|other| other.modifiers == held && other.key == key.key);
    // The keys in the other order are only for the menus of Godot's code editors. Full
    // screen stays as it is: with ⌘F in them, its keys of macOS open the find bar.
    let read = |mac: &str| !mac.starts_with("cmd-ctrl-") && mac != "ctrl-cmd-f";
    if let Some((mac, _)) = CODE.iter().chain(ELSEWHERE).find(|(mac, other)| read(mac) && same(other)) {
        let mac = Keystroke::parse(mac).expect("a shortcut of the list");
        (key.modifiers, key.key) = (mac.modifiers, mac.key);
    } else if held.control && key.key != "space" {
        // ⌃Space completes on every system.
        (key.modifiers.control, key.modifiers.platform) = (false, true);
    }
    Some(key)
}

/// The character that AltGr types, as a key pressed alone. Windows says that Ctrl and
/// Alt are held, as for a shortcut. None for any other key.
pub(crate) fn alt_gr(key: &Keystroke) -> Option<Keystroke> {
    if cfg!(windows) { typed_with_both(key) } else { None }
}

fn typed_with_both(key: &Keystroke) -> Option<Keystroke> {
    let held = key.modifiers;
    // Without AltGr on the layout, Ctrl and Alt type nothing, or the key itself.
    let text = key.key_char.as_ref().filter(|text| **text != key.key && !text.is_empty() && !text.chars().any(char::is_control))?;
    (held.control && held.alt && !held.platform).then(|| Keystroke { modifiers: Modifiers::default(), key: text.clone(), key_char: Some(text.clone()) })
}

/// What a key types with AltGr in a field of the editor, which has to take the key:
/// a character, or `Some(None)` for an accent, which waits for the next key as Windows
/// does. None for any other key, which goes on with the accent already in its text.
pub(crate) fn in_field(key: &Keystroke) -> Option<Option<Keystroke>> {
    let character = alt_gr(key);
    #[cfg(windows)]
    if let Some(pressed) = key.key_char.as_deref().and_then(crate::system::keyboard::Pressed::typing) {
        let accent = pressed.is_accent();
        // Without AltGr, Windows gets the accent by itself if the field leaves it.
        if character.is_some() || !accent {
            pressed.take();
        }
        if character.is_some() && accent {
            return Some(None);
        }
    }
    character.map(Some)
}

/// A shortcut of this system as its menus write it: ⌘⇧Z, or Ctrl+Maj+Z.
pub(crate) fn display(keys: &str) -> String {
    display_on(MAC, keys)
}

pub(crate) fn display_on(mac: bool, keys: &str) -> String {
    // The key may be the minus sign itself.
    let (held, key) = match keys.strip_suffix("--") {
        Some(held) => (held, "-"),
        None => keys.rsplit_once('-').filter(|(held, _)| !held.is_empty()).unwrap_or(("", keys)),
    };
    let mut text = String::new();
    if mac {
        for modifier in held.split('-') {
            text.push_str(match modifier {
                "cmd" => "⌘",
                "shift" => "⇧",
                "alt" => "⌥",
                "ctrl" => "⌃",
                other => other,
            });
        }
    } else {
        for (modifier, name) in [("ctrl", "Ctrl+"), ("alt", "Alt+"), ("shift", "Maj+")] {
            if held.split('-').any(|held| held == modifier) {
                text.push_str(name);
            }
        }
    }
    text.push_str(match (key, mac) {
        ("backspace", true) => "⌫",
        ("backspace", false) => "Retour",
        ("delete", true) => "⌦",
        ("delete", false) => "Suppr",
        ("enter", true) => "↩",
        ("enter", false) => "Entrée",
        ("escape", _) => "Échap",
        ("tab", true) => "⇥",
        ("tab", false) => "Tab",
        ("up", _) => "↑",
        ("down", _) => "↓",
        ("left", false) => "←",
        ("right", false) => "→",
        ("space", false) => "Espace",
        ("pageup", true) => "⇞",
        ("pageup", false) => "Page préc.",
        ("pagedown", true) => "⇟",
        ("pagedown", false) => "Page suiv.",
        _ => return text + &key.to_uppercase(),
    });
    text
}

/// A sentence of the interface with the names of this system's keys.
pub(crate) fn label(text: impl Into<SharedString>) -> SharedString {
    let text = text.into();
    if MAC || !text.contains(['⌘', '⌃', '⌥', '⇧']) { text } else { spelled(&text).into() }
}

fn spelled(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(['⌘', '⌃', '⌥', '⇧']) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(|c| !matches!(c, '⌘' | '⌃' | '⌥' | '⇧')).unwrap_or(rest.len());
        let (held, after) = rest.split_at(end);
        let names: Vec<_> = [("⌘⌃", "Ctrl"), ("⌥", "Alt"), ("⇧", "Maj")].into_iter().filter(|(signs, _)| held.contains(|c| signs.contains(c))).map(|(_, name)| name).collect();
        out.push_str(&names.join("+"));
        // A key follows, and not a word.
        if after.starts_with(|c: char| !c.is_whitespace() && !matches!(c, ',' | '.' | ')')) {
            out.push('+');
        }
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_becomes_control_outside_macos() {
        for (mac, other) in [("cmd-z", "ctrl-z"), ("cmd-shift-z", "ctrl-shift-z"), ("cmd--", "ctrl--"), ("ctrl-tab", "ctrl-tab"), ("f3", "f3"), ("ctrl-cmd-j", "ctrl-alt-f")] {
            assert_eq!(elsewhere(mac), other);
        }
        if MAC {
            assert_eq!(local("ctrl-cmd-j"), "ctrl-cmd-j");
            assert!(command(Modifiers { platform: true, ..Default::default() }) && !command(Modifiers { control: true, ..Default::default() }));
        }
        assert!(command(COMMAND));
    }

    #[test]
    fn the_keys_read_by_hand_are_those_of_macos() {
        let read = |keys| from_elsewhere(&Keystroke::parse(keys).unwrap());
        for (other, mac) in [("ctrl-s", "cmd-s"), ("ctrl-alt-f", "ctrl-cmd-j"), ("ctrl-r", "cmd-alt-f"), ("alt-left", "ctrl-cmd-left"), ("ctrl-g", "cmd-l"), ("f3", "cmd-g"), ("ctrl-space", "ctrl-space"), ("alt-f", "alt-f"), ("a", "a")] {
            assert_eq!(read(other), Some(Keystroke::parse(mac).unwrap()), "{other}");
        }
        assert_eq!(read("cmd-s"), None, "the Windows key is not ⌘");
        assert_eq!(read("shift-f11"), Some(Keystroke::parse("shift-f11").unwrap()), "full screen, and not the find bar");
    }

    #[test]
    fn alt_gr_types_a_character() {
        let typed = |keys| typed_with_both(&Keystroke::parse(keys).unwrap());
        for (keys, text) in [("ctrl-alt-0->@", "@"), ("ctrl-alt-z->ż", "ż"), ("ctrl-alt-shift-l->Ł", "Ł")] {
            let key = typed(keys).unwrap();
            assert_eq!((key.modifiers, key.key.as_str(), key.key_char.as_deref()), (Modifiers::default(), text, Some(text)));
        }
        for keys in ["ctrl-alt-f", "ctrl-alt-f->f", "ctrl-z->ż", "alt-z->ż", "z->z"] {
            assert_eq!(typed(keys), None, "{keys}");
        }
    }

    /// What a field has after these keys of a French keyboard. `+` before a key is AltGr.
    /// The field takes each key, or leaves it to Windows after reading it.
    #[cfg(windows)]
    fn french(keys: &str, takes: bool) -> String {
        let keyboard = crate::system::keyboard::french::French::plug();
        let mut field = String::new();
        for key in keys.split(' ') {
            let (name, with_alt_gr) = key.strip_prefix('+').map_or((key, false), |name| (name, true));
            keyboard.press(name, with_alt_gr, |key| {
                let typed = in_field(&key);
                let left = typed.is_none() && !takes;
                if let Some(text) = typed.unwrap_or(Some(key)).and_then(|key| key.key_char) {
                    field.push_str(&text);
                }
                left
            });
        }
        field
    }

    #[cfg(windows)]
    #[test]
    fn an_accent_of_alt_gr_waits_for_the_next_key() {
        for takes in [false, true] {
            for (keys, text) in [
                ("+2", ""),
                ("+2 n", "ñ"),
                ("+2 space", "~"),
                ("+2 x", "~x"),
                // The accent serves once.
                ("+2 n a", "ña"),
                ("+2 space n", "~n"),
                ("+2 x n", "~xn"),
                ("+2 +2 n", "~~n"),
                ("+7 e", "è"),
                // The other characters come at once.
                ("+0 +3 +4 +e a", "@#{€a"),
                ("+2 +0 a", "~@a"),
            ] {
                assert_eq!(french(keys, takes), text, "{keys}, the field takes its keys: {takes}");
            }
        }
    }

    #[test]
    fn shortcuts_are_written_as_each_system_does() {
        for (keys, mac, other) in [
            ("cmd-shift-z", "⌘⇧Z", "Ctrl+Maj+Z"),
            ("backspace", "⌫", "Retour"),
            ("f3", "F3", "F3"),
            ("shift-a", "⇧A", "Maj+A"),
            ("cmd-shift-down", "⌘⇧↓", "Ctrl+Maj+↓"),
            ("alt-shift-o", "⌥⇧O", "Alt+Maj+O"),
            ("cmd--", "⌘-", "Ctrl+-"),
            ("-", "-", "-"),
        ] {
            assert_eq!(display_on(true, keys), mac);
            assert_eq!(display_on(false, &elsewhere(keys)), other);
        }
    }

    #[test]
    fn sentences_name_the_keys_of_the_system() {
        for (mac, other) in [
            ("Enregistrez-le avec ⌘S.", "Enregistrez-le avec Ctrl+S."),
            ("⌘ maintenu le suspend, ⇧ l’affine.", "Ctrl maintenu le suspend, Maj l’affine."),
            ("Ligne     ⌘⇧  Rectangle     ⌘  Pipette", "Ligne     Ctrl+Maj  Rectangle     Ctrl  Pipette"),
            ("Insérer une image vide avant (⌥←)", "Insérer une image vide avant (Alt+←)"),
            ("Avec ⌘, une planche se découpe.", "Avec Ctrl, une planche se découpe."),
            ("Rien à changer", "Rien à changer"),
        ] {
            assert_eq!(spelled(mac), other);
        }
    }
}
