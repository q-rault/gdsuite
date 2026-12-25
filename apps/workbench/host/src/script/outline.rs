//! What each text file is made of: its language, its parts, and which of their
//! first lines stay over the text while it scrolls. One editor shows every
//! file, so a scene, a shader or a JSON file has the same path and the same
//! sticky lines as a script.

use super::highlight::Role;
use std::ops::Range;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Language {
    #[default]
    Script,
    Shader,
    /// Godot's scenes, resources and settings, and other files with `[sections]`.
    Config,
    Json,
    Markdown,
    Plain,
}

impl Language {
    pub fn of(path: &Path) -> Self {
        let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
        match extension.as_str() {
            "gd" => Self::Script,
            "gdshader" | "gdshaderinc" => Self::Shader,
            "godot" | "tscn" | "tres" | "cfg" | "ini" | "import" | "toml" | "gdextension" | "theme" => Self::Config,
            "json" | "gltf" => Self::Json,
            "md" => Self::Markdown,
            _ => Self::Plain,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Script => "gdscript",
            Self::Shader => "gdshader",
            Self::Config | Self::Json | Self::Markdown | Self::Plain => "text",
        }
    }

    /// What starts a comment line, for ⌘K. None when the format has none.
    pub fn comment(self) -> Option<&'static str> {
        match self {
            Self::Script => Some("#"),
            Self::Shader => Some("//"),
            Self::Config => Some(";"),
            Self::Json | Self::Markdown | Self::Plain => None,
        }
    }
}

/// A part of a file: the line that opens it, and the line after its last one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Scope {
    pub start: usize,
    pub end: usize,
}

/// A place the path over the text can go to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Symbol {
    pub label: String,
    pub line: usize,
    pub depth: usize,
}

#[derive(Default)]
pub struct Outline {
    /// In the order of their first lines; a part comes before those inside it.
    pub scopes: Vec<Scope>,
    pub symbols: Vec<Symbol>,
}

/// The most lines that stay over the text.
const STICKY: usize = 5;

impl Outline {
    pub fn read(text: &str, language: Language) -> Self {
        let lines: Vec<&str> = text.split('\n').collect();
        match language {
            Language::Script => Self::script(text, &lines),
            Language::Shader => Self::shader(text, &lines),
            Language::Config => Self::config(&lines),
            Language::Json => Self::json(&lines),
            Language::Markdown => Self::markdown(&lines),
            Language::Plain => Self::default(),
        }
    }

    fn script(text: &str, lines: &[&str]) -> Self {
        let scopes: Vec<Scope> = super::godot_panel::script_blocks(text)
            .into_iter()
            // A call on several lines is no block.
            .filter(|(start, _)| opens_block(lines[*start]))
            .map(|(start, end)| Scope { start, end })
            .collect();
        let owned: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
        let mut symbols: Vec<Symbol> = super::navigate::functions(&owned)
            .into_iter()
            .map(|function| Symbol { label: format!("{}()", function.name), line: function.line, depth: usize::from(lines[function.line].starts_with([' ', '\t'])) })
            .collect();
        symbols.extend(lines.iter().enumerate().filter_map(|(line, text)| {
            let name = text.trim_start().strip_prefix("class ")?.split([':', ' ']).next()?;
            Some(Symbol { label: name.to_owned(), line, depth: 0 })
        }));
        symbols.sort_by_key(|symbol| symbol.line);
        Self { scopes, symbols }
    }

    fn shader(text: &str, lines: &[&str]) -> Self {
        let scopes: Vec<Scope> = super::godot_panel::blocks(text)
            .into_iter()
            .map(|(brace, end)| {
                // The name is on the line before a brace alone.
                let start = if brace > 0 && lines[brace].trim() == "{" { brace - 1 } else { brace };
                Scope { start, end }
            })
            .collect();
        let symbols = scopes
            .iter()
            .filter(|scope| !lines[scope.start].starts_with([' ', '\t']))
            .filter_map(|scope| {
                let before = lines[scope.start].split(['(', '{']).next()?.trim();
                let name = before.rsplit(' ').next().filter(|name| !name.is_empty())?;
                let call = if lines[scope.start].contains('(') { "()" } else { "" };
                Some(Symbol { label: format!("{name}{call}"), line: scope.start, depth: 0 })
            })
            .collect();
        Self { scopes, symbols }
    }

    fn config(lines: &[&str]) -> Self {
        let mut found = Self::default();
        let mut string = false;
        for (line, text) in lines.iter().enumerate() {
            if !string && text.starts_with('[') {
                if let Some(last) = found.scopes.last_mut() {
                    last.end = line;
                }
                found.scopes.push(Scope { start: line, end: lines.len() });
                found.symbols.push(Symbol { label: section(text), line, depth: 0 });
            }
            string = ends_in_string(text, string);
        }
        found
    }

    fn json(lines: &[&str]) -> Self {
        let mut found = Self::default();
        let mut opened: Vec<usize> = Vec::new();
        for (row, line) in lines.iter().enumerate() {
            let (mut string, mut escaped) = (false, false);
            for c in line.chars() {
                match c {
                    _ if escaped => escaped = false,
                    '\\' if string => escaped = true,
                    '"' => string = !string,
                    _ if string => {}
                    '{' | '[' => opened.push(row),
                    '}' | ']' => {
                        if let Some(start) = opened.pop().filter(|start| row > *start) {
                            found.scopes.push(Scope { start, end: row });
                            if let Some((key, _)) = lines[start].trim().split_once(':') {
                                found.symbols.push(Symbol { label: key.trim_matches('"').to_owned(), line: start, depth: opened.len().saturating_sub(1) });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        found.scopes.sort_by_key(|scope| (scope.start, std::cmp::Reverse(scope.end)));
        found.scopes.dedup_by_key(|scope| scope.start);
        found.symbols.sort_by_key(|symbol| symbol.line);
        found
    }

    fn markdown(lines: &[&str]) -> Self {
        let mut found = Self::default();
        let mut levels: Vec<usize> = Vec::new();
        let mut fence = false;
        for (line, text) in lines.iter().enumerate() {
            fence ^= text.trim_start().starts_with("```");
            let level = text.bytes().take_while(|byte| *byte == b'#').count();
            if fence || !(1..=6).contains(&level) || !text[level..].starts_with(' ') {
                continue;
            }
            for (scope, other) in found.scopes.iter_mut().zip(&levels) {
                if *other >= level && scope.end == lines.len() {
                    scope.end = line;
                }
            }
            found.scopes.push(Scope { start: line, end: lines.len() });
            found.symbols.push(Symbol { label: text[level..].trim().to_owned(), line, depth: level - 1 });
            levels.push(level);
        }
        found
    }

    /// The part the line is in: the last symbol that has not ended.
    pub fn symbol_at(&self, line: usize) -> Option<&Symbol> {
        self.symbols.iter().rev().find(|symbol| {
            symbol.line == line || symbol.line < line && self.scopes.iter().any(|scope| scope.start == symbol.line && line < scope.end)
        })
    }

    /// The lines that stay over the text, when `rows` are the ones seen, from
    /// the top. Each one covers a row, so the next one is looked for under it.
    pub fn sticky(&self, rows: &[usize]) -> Vec<usize> {
        let mut shown: Vec<usize> = Vec::new();
        while shown.len() < STICKY
            && let Some(&row) = rows.get(shown.len())
        {
            let after = shown.last().map_or(0, |last| last + 1);
            let Some(next) = self.scopes.iter().find(|scope| scope.start >= after && scope.start < row && row < scope.end) else { break };
            shown.push(next.start);
        }
        shown
    }
}

fn opens_block(line: &str) -> bool {
    let code = line.trim();
    let starts = |word: &str| code.strip_prefix(word).is_some_and(|rest| rest.starts_with(' '));
    !code.starts_with('#') && (code.split(" #").next().is_some_and(|code| code.trim_end().ends_with(':')) || ["func", "static", "class"].into_iter().any(starts))
}

/// `[node name="Player" type="…"]` is `node Player`.
fn section(line: &str) -> String {
    let inside = line.trim().trim_start_matches('[').trim_end_matches(']');
    let word = inside.split(' ').next().unwrap_or_default();
    let name = ["name=\"", "path=\"", "signal=\"", "type=\""].iter().find_map(|key| inside.split_once(&format!(" {key}"))?.1.split('"').next());
    name.map_or_else(|| inside.to_owned(), |name| format!("{word} {name}"))
}

/// Whether a string is still open at the end of a line of Godot's text format.
fn ends_in_string(line: &str, mut string: bool) -> bool {
    let mut escaped = false;
    if !string && line.starts_with(';') {
        return false;
    }
    for c in line.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if string => escaped = true,
            '"' => string = !string,
            _ => {}
        }
    }
    string
}

/// The colors of a file that is neither a script nor a shader, by line.
pub fn highlight(text: &str, language: Language) -> Vec<Vec<(Range<usize>, Role)>> {
    let mut string = false;
    let mut fence = false;
    text.split('\n')
        .map(|line| match language {
            Language::Config | Language::Json => values(line, language, &mut string),
            Language::Markdown => {
                let mark = line.trim_start().starts_with("```");
                let role = if fence || mark {
                    Some(Role::String)
                } else if line.starts_with('#') {
                    Some(Role::Keyword)
                } else if line.starts_with('>') {
                    Some(Role::Comment)
                } else {
                    None
                };
                fence ^= mark;
                role.filter(|_| !line.is_empty()).map(|role| (0..line.len(), role)).into_iter().collect()
            }
            _ => Vec::new(),
        })
        .collect()
}

fn values(line: &str, language: Language, string: &mut bool) -> Vec<(Range<usize>, Role)> {
    let mut found = Vec::new();
    let config = language == Language::Config;
    if config && !*string && line.starts_with([';', '#']) {
        return vec![(0..line.len(), Role::Comment)];
    }
    let header = config && !*string && line.starts_with('[');
    let key_end = if config && !*string && !header { line.find('=').unwrap_or(0) } else { 0 };
    if key_end > 0 && !line[..key_end].contains('"') {
        found.push((0..key_end, Role::Member));
    }
    let bytes = line.as_bytes();
    let mut at = found.last().map_or(0, |(range, _)| range.end);
    while at < bytes.len() {
        let start = at;
        if *string || bytes[at] == b'"' {
            at += usize::from(!*string);
            *string = true;
            while at < bytes.len() {
                match bytes[at] {
                    b'\\' => at += 1,
                    b'"' => {
                        *string = false;
                        at += 1;
                        break;
                    }
                    _ => {}
                }
                at += 1;
            }
            at = at.min(bytes.len());
            let key = language == Language::Json && line[at..].trim_start().starts_with(':');
            found.push((start..at, if key { Role::Member } else { Role::String }));
        } else if bytes[at].is_ascii_digit() {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'.') {
                at += 1;
            }
            found.push((start..at, Role::Number));
        } else if bytes[at].is_ascii_alphabetic() || bytes[at] == b'_' {
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let role = match &line[start..at] {
                "true" | "false" | "null" => Some(Role::Keyword),
                _ if bytes.get(at) == Some(&b'(') => Some(Role::BaseType),
                _ if header && start == 1 => Some(Role::Keyword),
                _ if header => Some(Role::Member),
                _ => None,
            };
            found.extend(role.map(|role| (start..at, role)));
        } else {
            at += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(outline: &Outline) -> Vec<(&str, usize)> {
        outline.symbols.iter().map(|symbol| (symbol.label.as_str(), symbol.line)).collect()
    }

    #[test]
    fn a_script_keeps_the_lines_around_the_first_one_seen() {
        let text = "extends Node\n\nfunc a():\n\tif b: # why\n\t\tc(\n\t\t\td)\n\te()\n\nfunc f():\n\tg()\n\th()";
        let outline = Outline::read(text, Language::Script);
        assert_eq!(labels(&outline), [("a()", 2), ("f()", 8)]);
        assert!(outline.sticky(&[0, 1, 2]).is_empty(), "nothing is hidden yet");
        assert!(outline.sticky(&[2, 3, 4]).is_empty(), "the first line of a part is seen");
        assert_eq!(outline.sticky(&[3, 4, 5]), [2, 3], "the line it covers stays too");
        assert_eq!(outline.sticky(&[6, 7, 8]), [2]);
        assert!(outline.sticky(&[8, 9, 10]).is_empty());
        // Folded lines are not seen: the rows need not follow each other.
        assert_eq!(outline.sticky(&[3, 6, 7]), [2]);
        assert_eq!(outline.symbol_at(5).map(|symbol| symbol.line), Some(2));
        assert_eq!(outline.symbol_at(0), None);
    }

    #[test]
    fn every_kind_of_file_has_its_parts() {
        let shader = Outline::read("shader_type spatial;\nvoid vertex()\n{\n\ta;\n\tb;\n}\nvoid fragment() {\n\tc;\n\td;\n}", Language::Shader);
        assert_eq!(labels(&shader), [("vertex()", 1), ("fragment()", 6)]);
        let scene = Outline::read("[gd_scene format=3]\n\n[node name=\"A b\" type=\"Node\"]\ntext = \"x\n[no]\n\"\n[display]\nw=1", Language::Config);
        assert_eq!(labels(&scene), [("gd_scene format=3", 0), ("node A b", 2), ("display", 6)]);
        assert_eq!(scene.sticky(&[4, 5]), [2]);
        let json = Outline::read("{\n\t\"a\": {\n\t\t\"b}\": 1\n\t},\n\t\"c\": [\n\t\t2\n\t]\n}", Language::Json);
        assert_eq!(labels(&json), [("a", 1), ("c", 4)]);
        assert_eq!(json.sticky(&[2, 3, 4]), [0]);
        let notes = Outline::read("# A\ntext\n## B\ntext\n```\n# no\n```\n# C\nend", Language::Markdown);
        assert_eq!(labels(&notes), [("A", 0), ("B", 2), ("C", 7)]);
        assert_eq!(notes.sticky(&[3, 4, 5]), [0, 2]);
        assert!(Outline::read("a\n\tb", Language::Plain).scopes.is_empty());
    }

    #[test]
    fn values_strings_and_sections_have_colors() {
        let text = "[node name=\"é\"]\nsize = Vector2(1, 2.5)\ntext = \"a\nb\"\n; note";
        let roles: Vec<Vec<(&str, Role)>> = highlight(text, Language::Config).into_iter().zip(text.split('\n')).map(|(spans, line)| spans.into_iter().map(|(range, role)| (&line[range], role)).collect()).collect();
        assert_eq!(roles[0], [("node", Role::Keyword), ("name", Role::Member), ("\"é\"", Role::String)]);
        assert_eq!(roles[1], [("size ", Role::Member), ("Vector2", Role::BaseType), ("1", Role::Number), ("2.5", Role::Number)]);
        assert_eq!((roles[2][1], roles[3][0]), (("\"a", Role::String), ("b\"", Role::String)));
        assert_eq!(roles[4], [("; note", Role::Comment)]);
        assert_eq!(highlight("{\"a\": \"b\\\"\"}", Language::Json)[0], [(1..4, Role::Member), (6..11, Role::String)]);
        assert_eq!(Language::of(Path::new("a/project.godot")), Language::Config);
        assert_eq!(Language::of(Path::new("LICENSE")), Language::Plain);
    }
}
