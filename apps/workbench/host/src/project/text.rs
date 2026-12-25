//! `project.godot`, a `.import` or `export_presets.cfg`, as text. Godot writes the whole file again when it saves a
//! setting; here an edit changes one entry and leaves every other byte, the
//! user's comments included.

use serde::Deserialize;
use std::ops::Range;

/// One entry to write, as `project_settings.gd` answers it.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Change {
    /// `section/key`; a key may hold other slashes.
    pub name: String,
    /// The new key, when the entry is renamed in place.
    #[serde(default)]
    pub to: Option<String>,
    /// The entry as Godot writes it, `key=value`, or nothing to take it off.
    #[serde(default)]
    pub after: Option<String>,
    /// The key the entry moves in front of.
    #[serde(default)]
    pub before: Option<String>,
}

struct Entry {
    key: String,
    /// Its lines, with the last line break.
    lines: Range<usize>,
}

struct Section {
    name: String,
    /// The start of its `[name]` line.
    start: usize,
    /// After its `[name]` line.
    body: usize,
    entries: Vec<Entry>,
    comments: bool,
}

/// The end of a value: the line break outside its strings and brackets.
fn value_end(text: &str, from: usize) -> usize {
    let (mut depth, mut quoted, mut escaped) = (0i32, false, false);
    for (at, byte) in text.bytes().enumerate().skip(from) {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            _ if quoted => {}
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'\n' if depth <= 0 => return at + 1,
            _ => {}
        }
    }
    text.len()
}

/// Godot quotes a key with a space or an accent.
fn unquoted(key: &str) -> String {
    match key.strip_prefix('"').and_then(|key| key.strip_suffix('"')) {
        Some(key) => key.replace("\\\"", "\"").replace("\\\\", "\\"),
        None => key.to_owned(),
    }
}

fn scan(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |length| at + length + 1);
        let line = text[at..end].trim();
        let mut next = end;
        if line.starts_with('[') && line.ends_with(']') {
            sections.push(Section { name: line[1..line.len() - 1].to_owned(), start: at, body: end, entries: Vec::new(), comments: false });
        } else if line.starts_with(';') {
            if let Some(section) = sections.last_mut() {
                section.comments = true;
            }
        } else if let Some(equals) = text[at..end].find('=') {
            next = value_end(text, at + equals + 1);
            if let Some(section) = sections.last_mut() {
                section.entries.push(Entry { key: unquoted(text[at..at + equals].trim()), lines: at..next });
            }
        }
        at = next;
    }
    sections
}

/// The name and the place of every section, its empty last lines included.
pub fn sections(text: &str) -> Vec<(String, Range<usize>)> {
    let found = scan(text);
    let ends: Vec<usize> = found.iter().skip(1).map(|section| section.start).chain([text.len()]).collect();
    found.into_iter().zip(ends).map(|(section, end)| (section.name, section.start..end)).collect()
}

/// The keys and the values of a section, as the file writes them.
pub fn entries(text: &str, section: &str) -> Vec<(String, String)> {
    let found = scan(text).into_iter().filter(|found| found.name == section).flat_map(|found| found.entries);
    found.filter_map(|entry| Some((entry.key, text[entry.lines].split_once('=')?.1.trim().to_owned()))).collect()
}

/// The first setting that differs between two versions of the file.
pub fn changed_key(before: &str, after: &str) -> Option<String> {
    let entries = |text: &str| -> Vec<(String, String)> {
        scan(text).into_iter().flat_map(|found| found.entries).map(|entry| (entry.key, text[entry.lines].trim().to_owned())).collect()
    };
    let (old, new) = (entries(before), entries(after));
    let missing = |from: &[(String, String)], other: &[(String, String)]| from.iter().find(|entry| !other.contains(entry)).map(|(key, _)| key.clone());
    missing(&new, &old).or_else(|| missing(&old, &new))
}

fn lines(entry: &str, text: &str) -> String {
    let entry = format!("{entry}\n");
    if text.contains("\r\n") { entry.replace("\r\n", "\n").replace('\n', "\r\n") } else { entry }
}

fn insert(text: &str, section: &str, entry: &str, place: impl Fn(&Section) -> Option<usize>) -> String {
    let sections = scan(text);
    let entry = lines(entry, text);
    let line = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if let Some(found) = sections.iter().find(|found| found.name == section) {
        let last = found.entries.last().map(|entry| entry.lines.end);
        let at = place(found).or(last).unwrap_or(found.body);
        let (before, after) = text.split_at(at);
        // The last line of the file may miss its break, and a bare section its empty line.
        let gap = if !before.ends_with('\n') || (last.is_none() && !after.starts_with(line)) { line } else { "" };
        return format!("{before}{gap}{entry}{after}");
    }
    match sections.iter().find(|other| other.name.as_str() > section) {
        Some(next) => format!("{}[{section}]{line}{line}{entry}{line}{}", &text[..next.start], &text[next.start..]),
        None => format!("{}{line}{line}[{section}]{line}{line}{entry}", text.trim_end()),
    }
}

fn remove(text: &str, section: &str, key: &str) -> String {
    let sections = scan(text);
    let Some(index) = sections.iter().position(|found| found.name == section) else { return text.to_owned() };
    let found = &sections[index];
    let Some(entry) = found.entries.iter().find(|entry| entry.key == key) else { return text.to_owned() };
    if found.entries.len() > 1 || found.comments {
        return format!("{}{}", &text[..entry.lines.start], &text[entry.lines.end..]);
    }
    // Godot writes no empty section.
    match sections.get(index + 1) {
        Some(next) => format!("{}{}", &text[..found.start], &text[next.start..]),
        None => format!("{}\n", text[..found.start].trim_end()),
    }
}

/// The value of an entry as the file writes it, `"res://game.tscn"` with its quotes.
pub fn value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (section, key) = name.split_once('/')?;
    let found = scan(text).into_iter().find(|found| found.name == section)?;
    let entry = found.entries.into_iter().find(|entry| entry.key == key)?;
    Some(text[entry.lines].split_once('=')?.1.trim())
}

/// Keep startup selectors and their feature overrides in file order. Godot
/// resolves them itself when the preview starts.
pub(crate) fn renderer_entries(text: &str) -> Vec<(String, &str)> {
    scan(text).into_iter().filter(|section| section.name == "rendering")
        .flat_map(|section| section.entries)
        .filter(|entry| ["renderer/rendering_method", "rendering_device/driver", "gl_compatibility/driver"]
            .iter().any(|key| entry.key == *key || entry.key.strip_prefix(*key).is_some_and(|suffix| suffix.starts_with('.'))))
        .map(|entry| (format!("rendering/{}", entry.key), text[entry.lines].trim()))
        .collect()
}

/// The text after some changes. `order` holds the keys of the section in Godot's order.
pub fn apply(text: &str, changes: &[Change], order: &[String]) -> Result<String, String> {
    let mut text = text.to_owned();
    for change in changes {
        let (section, key) = change.name.split_once('/').ok_or("Ce réglage n’a pas de section.")?;
        let current = |text: &str| {
            let sections = scan(text);
            sections.into_iter().find(|found| found.name == section)?.entries.into_iter().find(|entry| entry.key == key)
        };
        let Some(after) = &change.after else {
            text = remove(&text, section, key);
            continue;
        };
        if let Some(before) = &change.before {
            // Never the last of its section: the entry it moves in front of stays.
            text = remove(&text, section, key);
            text = insert(&text, section, after, |found| found.entries.iter().find(|entry| &entry.key == before).map(|entry| entry.lines.start));
        } else if let Some(entry) = current(&text) {
            text.replace_range(entry.lines, &lines(after, &text));
        } else {
            let later: Vec<&String> = order.iter().skip_while(|other| *other != key).skip(1).collect();
            text = insert(&text, section, after, |found| {
                found.entries.iter().find(|entry| later.contains(&&entry.key)).map(|entry| entry.lines.start)
            });
        }
        let written = change.to.as_deref().unwrap_or(key);
        if !scan(&text).iter().any(|found| found.name == section && found.entries.iter().any(|entry| entry.key == written)) {
            return Err("Le réglage n’a pas pu être écrit dans le fichier.".into());
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "; A comment\n\nconfig_version=5\n\n[application]\n\nconfig/name=\"A [game]\nof = two\"\nrun/main_scene=\"res://a.tscn\"\n\n[input]\n\njump={\n\"deadzone\": 0.2,\n\"events\": []\n}\n\"mon action\"={\n\"deadzone\": 0.5\n}\n\n[physics]\n\n3d/default_gravity=22.0\n";

    fn set(name: &str, after: Option<&str>, order: &[&str]) -> String {
        let order: Vec<String> = order.iter().map(ToString::to_string).collect();
        apply(FILE, &[Change { name: name.into(), after: after.map(Into::into), ..Default::default() }], &order).unwrap()
    }

    #[test]
    fn replaces_one_entry_and_nothing_else() {
        assert_eq!(set("application/config/name", Some("config/name=\"B\""), &[]), FILE.replace("\"A [game]\nof = two\"", "\"B\""));
        assert_eq!(set("input/mon action", Some("\"mon action\"={}"), &[]), FILE.replace("{\n\"deadzone\": 0.5\n}", "{}"));
    }

    #[test]
    fn puts_a_new_entry_where_godot_does() {
        let order = ["config/name", "config/version", "run/main_scene", "boot_splash/image"];
        assert_eq!(
            set("application/config/version", Some("config/version=\"1\""), &order),
            FILE.replace("run/main_scene", "config/version=\"1\"\nrun/main_scene")
        );
        assert_eq!(
            set("application/boot_splash/image", Some("boot_splash/image=\"\""), &order),
            FILE.replace("a.tscn\"\n", "a.tscn\"\nboot_splash/image=\"\"\n")
        );
    }

    #[test]
    fn names_the_setting_that_changed() {
        let added = set("global_group/walls", Some("walls=\"\""), &[]);
        assert_eq!(changed_key(FILE, &added).as_deref(), Some("walls"));
        assert_eq!(changed_key(&added, FILE).as_deref(), Some("walls"));
        assert_eq!(changed_key(FILE, FILE), None);
    }

    #[test]
    fn adds_and_removes_sections_in_order() {
        let added = set("autoload/Game", Some("Game=\"*res://game.gd\""), &["Game"]);
        assert_eq!(added, FILE.replace("[input]", "[autoload]\n\nGame=\"*res://game.gd\"\n\n[input]"));
        let gone = |name: &str| Change { name: name.into(), ..Default::default() };
        assert_eq!(apply(&added, &[gone("autoload/Game")], &[]).unwrap(), FILE);
        let last = set("xr/openxr/enabled", Some("openxr/enabled=true"), &[]);
        assert_eq!(last, format!("{FILE}\n[xr]\n\nopenxr/enabled=true\n"));
        assert_eq!(apply(&last, &[gone("xr/openxr/enabled")], &[]).unwrap(), FILE);
        // A comment of the user keeps its section.
        let noted = FILE.replace("[physics]\n", "[physics]\n; heavy\n");
        assert!(apply(&noted, &[gone("physics/3d/default_gravity")], &[]).unwrap().ends_with("[physics]\n; heavy\n\n"));
    }

    #[test]
    fn renames_in_place_and_moves() {
        let rename = Change { name: "input/jump".into(), to: Some("hop".into()), after: Some("hop={}".into()), before: None };
        assert_eq!(apply(FILE, &[rename], &[]).unwrap(), FILE.replace("jump={\n\"deadzone\": 0.2,\n\"events\": []\n}", "hop={}"));
        let text = "[autoload]\n\nA=\"1\"\nB=\"2\"\nC=\"3\"\n";
        let up = Change { name: "autoload/C".into(), after: Some("C=\"3\"".into()), before: Some("B".into()), to: None };
        assert_eq!(apply(text, &[up], &[]).unwrap(), "[autoload]\n\nA=\"1\"\nC=\"3\"\nB=\"2\"\n");
    }

    #[test]
    fn keeps_windows_line_ends_and_a_missing_last_break() {
        let text = "[a]\r\n\r\nx=1";
        let change = Change { name: "a/y".into(), after: Some("y={\n}".into()), ..Default::default() };
        assert_eq!(apply(text, &[change], &[]).unwrap(), "[a]\r\n\r\nx=1\r\ny={\r\n}\r\n");
    }
}
