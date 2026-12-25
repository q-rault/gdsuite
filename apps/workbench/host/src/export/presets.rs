//! `export_presets.cfg` as text: whole presets come and go here, and one
//! entry at a time with [`text::apply`]. Godot numbers the sections of the
//! presets, here and in the secrets of `.godot/export_credentials.cfg`.

use crate::project::text::{self, Change};

const RUNNABLE: &str = "runnable_presets";

/// The number of the preset a section belongs to: `preset.2` and `preset.2.options`.
fn number(section: &str) -> Option<(usize, &str)> {
    let rest = section.strip_prefix("preset.")?;
    let (index, suffix) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
    Some((index.parse().ok()?, suffix))
}

/// The text after some changes. Godot writes the runnable presets first.
pub fn apply(text: &str, changes: &[Change], order: &[String]) -> Result<String, String> {
    let mut text = text.to_owned();
    for change in changes {
        let first = change.name.starts_with(&format!("{RUNNABLE}/")) && !text::sections(&text).iter().any(|(name, _)| name == RUNNABLE);
        text = match &change.after {
            Some(entry) if first => format!("[{RUNNABLE}]\n\n{entry}\n{}{text}", if text.trim().is_empty() { "" } else { "\n" }),
            _ => text::apply(&text, std::slice::from_ref(change), order)?,
        };
    }
    Ok(text)
}

pub fn append(text: &str, preset: &str) -> String {
    let before = text.trim_end();
    if before.is_empty() { preset.to_owned() } else { format!("{before}\n\n{preset}") }
}

/// Takes a preset off, and gives the next ones their new number.
pub fn remove(text: &str, index: usize) -> String {
    let sections = text::sections(text);
    let mut out = text[..sections.first().map_or(text.len(), |(_, place)| place.start)].to_owned();
    for (name, place) in sections {
        match number(&name) {
            Some((found, _)) if found == index => {}
            Some((found, suffix)) if found > index => {
                out += &text[place].replacen(&format!("[{name}]"), &format!("[preset.{}{suffix}]", found - 1), 1);
            }
            _ => out += &text[place],
        }
    }
    let kept = out.trim_end();
    if kept.is_empty() { String::new() } else { format!("{kept}\n") }
}

/// A copy of a preset has its secrets too.
pub fn copy(text: &str, from: usize, to: usize) -> String {
    let mut out = text.to_owned();
    for (name, place) in text::sections(text) {
        if let Some((found, suffix)) = number(&name)
            && found == from
        {
            out = append(&out, text[place].replacen(&format!("[{name}]"), &format!("[preset.{to}{suffix}]"), 1).trim_end());
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "[runnable_presets]\n\nLinux=\"A\"\n\n[preset.0]\n\nname=\"A\"\n\n[preset.0.options]\n\nx/y=\"[preset.1]\"\n\n[preset.1]\n\nname=\"B\"\n\n[preset.1.options]\n\nx=1\n\n[preset.10]\n\nname=\"C\"\n";

    fn change(name: &str, after: Option<&str>) -> Change {
        Change { name: name.into(), after: after.map(Into::into), ..Default::default() }
    }

    #[test]
    fn takes_a_preset_off_and_numbers_the_next_ones() {
        assert_eq!(
            remove(FILE, 0),
            "[runnable_presets]\n\nLinux=\"A\"\n\n[preset.0]\n\nname=\"B\"\n\n[preset.0.options]\n\nx=1\n\n[preset.9]\n\nname=\"C\"\n"
        );
        assert_eq!(remove(FILE, 10), FILE.replace("\n[preset.10]\n\nname=\"C\"\n", ""));
        assert_eq!(remove("[preset.0]\n\nname=\"A\"\n", 0), "");
    }

    #[test]
    fn adds_a_preset_at_the_end_and_the_runnable_one_first() {
        let added = append("", "[preset.0]\n\nname=\"A\"\n");
        let written = apply(&added, &[change("runnable_presets/Windows Desktop", Some("\"Windows Desktop\"=\"A\""))], &[]).unwrap();
        assert_eq!(written, "[runnable_presets]\n\n\"Windows Desktop\"=\"A\"\n\n[preset.0]\n\nname=\"A\"\n");
        assert_eq!(apply(&written, &[change("runnable_presets/Windows Desktop", None)], &[]).unwrap(), added);
        assert_eq!(append(&added, "[preset.1]\n\nname=\"B\"\n"), format!("{added}\n[preset.1]\n\nname=\"B\"\n"));
        let edited = apply(FILE, &[change("preset.0.options/x/y", Some("x/y=\"z\""))], &[]).unwrap();
        assert_eq!(edited, FILE.replace("[preset.1]\"", "z\""));
    }

    #[test]
    fn a_copy_keeps_its_secrets() {
        let secrets = "[preset.0]\n\nscript_encryption_key=\"k\"\n\n[preset.0.options]\n\nkeystore/release=\"r\"\n\n[preset.1]\n\nscript_encryption_key=\"\"\n";
        let copied = copy(secrets, 0, 2);
        assert_eq!(copied, format!("{secrets}\n[preset.2]\n\nscript_encryption_key=\"k\"\n\n[preset.2.options]\n\nkeystore/release=\"r\"\n"));
        assert_eq!(remove(&copied, 2), secrets);
        assert_eq!(copy("", 0, 1), "");
    }
}
