//! Colors of a GDScript text, from gdsyntax's tokens, with the roles and
//! default colors of Godot 4.8's script editor.

use super::outline::Language;
use gdsyntax::SyntaxKind::{self, *};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Text,
    Keyword,
    ControlFlow,
    Comment,
    DocComment,
    String,
    StringName,
    NodePath,
    NodeReference,
    Number,
    Annotation,
    Symbol,
    Function,
    FunctionDefinition,
    Member,
    BaseType,
    EngineType,
}

impl Role {
    /// Its color on the background of a file, opaque: the text editor would
    /// draw what shows through as the color of the text.
    pub fn color(self) -> u32 {
        let dark = crate::theme::dark();
        let own = self.of(crate::theme::current(), dark).map(|color| color << 8 | 0xff);
        crate::theme::get().solid(own.unwrap_or_else(|| if dark { self.on_dark() } else { self.on_light() }))
    }

    /// The colors that a set brings for the code. The others have Godot's.
    fn of(self, colors: crate::theme::ColorsId, dark: bool) -> Option<u32> {
        use crate::theme::ColorsId::*;
        let pick = |of: [u32; 9]| {
            let [text, keyword, comment, string, number, special, symbol, function, kind] = of;
            match self {
                Self::Text => text,
                Self::Keyword | Self::ControlFlow => keyword,
                Self::Comment | Self::DocComment => comment,
                Self::String | Self::StringName | Self::NodePath => string,
                Self::Number => number,
                Self::Annotation | Self::NodeReference => special,
                Self::Symbol | Self::Member => symbol,
                Self::Function | Self::FunctionDefinition => function,
                Self::BaseType | Self::EngineType => kind,
            }
        };
        // Text, keywords, comments, strings, numbers, annotations, symbols, functions, types.
        Some(pick(match (colors, dark) {
            // `space_text` in `userdef_default_theme.c`. Its light theme keeps
            // a dark text editor: here those hues are darker, on a light one.
            (Blender, true) => [0xe6e6e6, 0xff4d80, 0x939393, 0xe6d573, 0x48d9e6, 0xa985ea, 0xff734d, 0xe6e6e6, 0x8fc41e],
            (Blender, false) => [0x1a1a1a, 0xa80f45, 0x5a5a5a, 0x6b5a00, 0x00646e, 0x5b32a8, 0xa03210, 0x1a1a1a, 0x3f6000],
            // The `--token-*` variables of linear.app.
            (Linear, true) => [0xd0d6e0, 0xe391cf, 0x7c818a, 0xffdf9f, 0x8fa6ff, 0xf7bf8b, 0xd0d6e0, 0x83dcdc, 0x83dcdc],
            (Linear, false) => [0x3c4149, 0xa8328a, 0x6f6e77, 0x8a5a00, 0x3f55c4, 0xa85310, 0x3c4149, 0x087474, 0x087474],
            // Catppuccin's style guide: mauve, overlay, green, peach, sky, blue and yellow.
            (Catppuccin, true) => [0xcdd6f4, 0xcba6f7, 0x9399b2, 0xa6e3a1, 0xfab387, 0xfab387, 0x89dceb, 0x89b4fa, 0xf9e2af],
            (Catppuccin, false) => [0x4c4f69, 0x8839ef, 0x6c6f85, 0x2f7a1f, 0xb34700, 0xb34700, 0x036f9c, 0x1e58d8, 0x8a5a10],
            _ => return None,
        }))
    }

    /// Godot 4.8's `text_editor/theme/highlighting/*` defaults, as RGBA.
    fn on_dark(self) -> u32 {
        match self {
            Self::Text => 0xffffffbf,
            Self::Keyword => 0xff7085ff,
            Self::ControlFlow => 0xff8cccff,
            Self::Comment => 0xffffff80,
            Self::DocComment => 0x99b3cccc,
            Self::String => 0xffeda1ff,
            Self::StringName => 0xffc2a6ff,
            Self::NodePath => 0xb8c47dff,
            Self::NodeReference => 0x63c259ff,
            Self::Number => 0xa1ffe0ff,
            Self::Annotation => 0xffb373ff,
            Self::Symbol => 0xabc9ffff,
            Self::Function => 0x57b3ffff,
            Self::FunctionDefinition => 0x66e6ffff,
            Self::Member => 0xbce0ffff,
            Self::BaseType => 0x42ffc2ff,
            Self::EngineType => 0x8fffdbff,
        }
    }

    /// The same roles on Godot's light presets, from `editor_theme_manager.cpp`.
    fn on_light(self) -> u32 {
        match self {
            Self::Text => 0x000000bf,
            Self::Keyword => 0xe62282ff,
            Self::ControlFlow => 0xbd1fccff,
            Self::Comment => 0x14141499,
            Self::DocComment => 0x262666b3,
            Self::String => 0x8a6000ff,
            Self::StringName => 0xa35200ff,
            Self::NodePath => 0x2e8c00ff,
            Self::NodeReference => 0x008000ff,
            Self::Number => 0x00803fff,
            Self::Annotation => 0xb35900ff,
            Self::Symbol => 0x00009cff,
            Self::Function => 0x0039e6ff,
            Self::FunctionDefinition => 0x008585ff,
            Self::Member => 0x0066adff,
            Self::BaseType => 0x008a2eff,
            Self::EngineType => 0x1c8066ff,
        }
    }
}

/// Godot's built-in types, which its editor colors as base types.
const BASE_TYPES: &[&str] = &[
    "bool", "int", "float", "String", "StringName", "NodePath", "Vector2", "Vector2i", "Vector3", "Vector3i",
    "Vector4", "Vector4i", "Rect2", "Rect2i", "Transform2D", "Transform3D", "Plane", "Quaternion", "AABB", "Basis",
    "Projection", "Color", "RID", "Callable", "Signal", "Dictionary", "Array", "PackedByteArray",
    "PackedInt32Array", "PackedInt64Array", "PackedFloat32Array", "PackedFloat64Array", "PackedStringArray",
    "PackedVector2Array", "PackedVector3Array", "PackedVector4Array", "PackedColorArray", "Variant",
];

fn keyword_role(kind: SyntaxKind) -> Option<Role> {
    if (IF_KW..=WHEN_KW).contains(&kind) {
        return Some(Role::ControlFlow);
    }
    let keyword = (AS_KW..=YIELD_KW).contains(&kind)
        || matches!(kind, AND_KW | OR_KW | NOT_KW | TRUE_KW | FALSE_KW | NULL_KW)
        || (CONST_PI..=CONST_NAN).contains(&kind);
    keyword.then_some(Role::Keyword)
}

/// The colored ranges of each line, in bytes within the line. Ranges not
/// listed are [`Role::Text`].
pub fn highlight(text: &str) -> Vec<Vec<(Range<usize>, Role)>> {
    let tokens = gdsyntax::lexer::tokenize(text).tokens;
    let mut spans: Vec<(Range<usize>, Role)> = Vec::new();
    let mut offset = 0;
    // The tokens that are not trivia, with their ranges, to look around.
    let significant: Vec<(SyntaxKind, Range<usize>)> = tokens
        .iter()
        .filter_map(|token| {
            let range = offset..offset + token.len as usize;
            offset = range.end;
            (!token.kind.is_trivia() && token.len > 0).then_some((token.kind, range))
        })
        .collect();
    offset = 0;
    let mut index: usize = 0;
    let mut node_reference_end = 0;
    for token in &tokens {
        let range = offset..offset + token.len as usize;
        offset = range.end;
        if token.len == 0 {
            continue;
        }
        let at: Option<usize> = if token.kind.is_trivia() {
            None
        } else {
            index += 1;
            Some(index - 1)
        };
        // As in Godot's editor, only the token's own line counts.
        let neighbor = |delta: isize| {
            let (kind, other) = at.and_then(|at| significant.get(at.checked_add_signed(delta)?))?;
            let between = if delta < 0 { other.end..range.start } else { range.end..other.start };
            (!text[between].contains('\n')).then_some(*kind)
        };
        let role = match token.kind {
            COMMENT => Role::Comment,
            DOC_COMMENT => Role::DocComment,
            STRING => Role::String,
            STRING_NAME => Role::StringName,
            NODE_PATH => Role::NodePath,
            INT | FLOAT => Role::Number,
            ANNOTATION => Role::Annotation,
            _ if range.start < node_reference_end => Role::NodeReference,
            DOLLAR => {
                // `$Path/To/Node`: the path runs to the next space or symbol other than `/`.
                let rest = &text[range.end..];
                let length = rest
                    .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '/'))
                    .unwrap_or(rest.len());
                node_reference_end = range.end + length;
                Role::NodeReference
            }
            IDENTIFIER => {
                let name = &text[range.clone()];
                if neighbor(-1) == Some(FUNC_KW) {
                    Role::FunctionDefinition
                } else if neighbor(1) == Some(PARENTHESIS_OPEN) {
                    Role::Function
                } else if BASE_TYPES.contains(&name) {
                    Role::BaseType
                } else if neighbor(-1) == Some(PERIOD) {
                    Role::Member
                } else if name.starts_with(|c: char| c.is_ascii_uppercase())
                    && name.chars().any(|c| c.is_ascii_lowercase())
                {
                    Role::EngineType
                } else {
                    Role::Text
                }
            }
            kind => match keyword_role(kind) {
                Some(role) => role,
                // Godot colors a bracket that closes nothing as any other.
                None if kind == ERROR_TOKEN && matches!(&text[range.clone()], ")" | "]" | "}") => Role::Symbol,
                None if kind.is_trivia() || matches!(kind, NEWLINE | INDENT | DEDENT | ERROR_TOKEN) => Role::Text,
                None => Role::Symbol,
            },
        };
        if role != Role::Text {
            spans.push((range, role));
        }
    }
    // Split the spans by line.
    let mut lines = vec![Vec::new()];
    let mut line_start = 0;
    let mut starts = vec![0];
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }
    let mut line = 0;
    for (range, role) in spans {
        let mut start = range.start;
        while start < range.end {
            while line + 1 < starts.len() && starts[line + 1] <= start {
                line += 1;
                line_start = starts[line];
                lines.push(Vec::new());
            }
            let line_end = starts.get(line + 1).map_or(text.len(), |next| next - 1);
            let end = range.end.min(line_end.max(start));
            if end > start {
                lines[line].push((start - line_start..end - line_start, role));
            }
            start = if end >= line_end { line_end + 1 } else { end };
        }
    }
    lines.resize(starts.len(), Vec::new());
    lines
}

/// The colors of a text of any language, by line.
pub fn lines(text: &str, language: Language) -> Vec<Vec<(Range<usize>, Role)>> {
    match language {
        Language::Script => highlight(text),
        Language::Shader => super::shader_highlight::highlight(text),
        other => super::outline::highlight(text, other),
    }
}

/// The colored ranges of a whole text, kept up to date as it changes.
#[derive(Default)]
pub struct Colors {
    language: Language,
    /// In order, in bytes of the text; none crosses a line break.
    pub spans: Vec<(Range<usize>, Role)>,
    /// The length of the text they are for.
    len: usize,
}

impl Colors {
    pub fn new(language: Language) -> Self {
        Self { language, ..Self::default() }
    }

    fn read(&self, text: &str, at: usize) -> Vec<(Range<usize>, Role)> {
        let lines = lines(text, self.language);
        let mut start = at;
        let mut spans = Vec::new();
        for (line, found) in text.split('\n').zip(lines) {
            spans.extend(found.into_iter().map(|(range, role)| (start + range.start..start + range.end, role)));
            start += line.len() + 1;
        }
        spans
    }

    pub fn read_all(&mut self, text: &str) {
        self.spans = self.read(text, 0);
        self.len = text.len();
    }

    /// Follows an edit that put `text[start..new_end]` in place of the bytes
    /// `start..old_end`. Only the declarations it touches are read again.
    pub fn edit(&mut self, text: &str, start: usize, old_end: usize, new_end: usize) {
        // The other files have no declarations to stop at.
        let declared = matches!(self.language, Language::Script | Language::Shader);
        if !declared || self.len + new_end != text.len() + old_end || !self.edit_declarations(text, start, old_end, new_end) {
            self.read_all(text);
        }
    }

    fn edit_declarations(&mut self, text: &str, start: usize, old_end: usize, new_end: usize) -> bool {
        // A keyword at the start of a line is in no string and no comment:
        // what comes before it does not change how the rest is read.
        let declares = |role: Role| matches!(role, Role::Keyword | Role::Annotation);
        let bytes = text.as_bytes();
        let line_start = |at: usize| at == 0 || bytes.get(at - 1) == Some(&b'\n');
        let before = self.spans.partition_point(|(span, _)| span.start <= start);
        let first = self.spans[..before].iter().rposition(|(span, role)| declares(*role) && line_start(span.start)).unwrap_or(0);
        let from = if first == 0 { 0 } else { self.spans[first].0.start };
        let after = self.spans.partition_point(|(span, _)| span.start < old_end);
        let last = self.spans[after..]
            .iter()
            .position(|(span, role)| declares(*role) && span.start - old_end + new_end > from && line_start(span.start - old_end + new_end))
            .map_or(self.spans.len(), |at| after + at);
        let to = self.spans.get(last).map_or(text.len(), |(span, _)| span.start - old_end + new_end);
        let mut read = if last == self.spans.len() {
            self.read(&text[from..to], from)
        } else {
            // The keyword that follows must still be one, not the inside of a string.
            let keyword = text[to..].find(|c: char| c.is_whitespace()).map_or(text.len(), |length| to + length);
            let mut read = self.read(&text[from..keyword], from);
            let rest = read.partition_point(|(span, _)| span.start < to);
            let same = read.get(rest).is_some_and(|(span, role)| (span.start, *role) == (to, self.spans[last].1));
            if !same {
                return false;
            }
            read.truncate(rest);
            read
        };
        for (span, _) in &mut self.spans[last..] {
            *span = span.start - old_end + new_end..span.end - old_end + new_end;
        }
        self.spans.splice(first..last, read.drain(..));
        self.len = text.len();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every edit must give what reading the whole text gives.
    fn follow(shader: bool, text: &str, pieces: &[&str]) {
        let mut text = text.to_owned();
        let language = if shader { Language::Shader } else { Language::Script };
        let mut colors = Colors::new(language);
        colors.read_all(&text);
        let mut random = 7usize;
        let mut next = |below: usize| {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (random >> 33) % below.max(1)
        };
        for step in 0..4000 {
            let start = text.floor_char_boundary(next(text.len() + 1));
            let old_end = text.floor_char_boundary((start + [0, 0, 1, 3, 40][next(5)]).min(text.len())).max(start);
            let piece = if text.len() > 1500 { "" } else { pieces[next(pieces.len())] };
            text.replace_range(start..old_end, piece);
            colors.edit(&text, start, old_end, start + piece.len());
            let mut whole = Colors::new(language);
            whole.read_all(&text);
            assert_eq!(colors.spans, whole.spans, "step {step}: {piece:?} at {start}\n{text}");
        }
    }

    #[test]
    fn an_edit_colors_as_the_whole_text() {
        let script = "extends Node\n\n@export var a := 1\nvar text := \"\"\"one\nvar two\n\"\"\"\n\nfunc _ready() -> void:\n\tprint($A/B.c, 'é')\n\nfunc b():\n\tpass\n";
        follow(false, script, &["\"", "\"\"\"", "'", "\n", "\\", "#", "(", ")", "$", "a", " ", ".", "\nfunc x", "\nvar y = 2\n", "é", "@"]);
        let shader = "shader_type spatial;\nuniform vec3 a;\n/* one\nuniform two */\nvoid fragment() {\n\tALBEDO = a;\n}\n";
        follow(true, shader, &["/*", "*/", "/", "*", "\n", "\"", "#", "a", "\nuniform", "\nvoid x() {}\n", "1", " "]);
    }

    fn roles(text: &str) -> Vec<Vec<(&str, Role)>> {
        let lines: Vec<&str> = text.split('\n').collect();
        highlight(text)
            .into_iter()
            .enumerate()
            .map(|(line, spans)| spans.into_iter().map(|(range, role)| (&lines[line][range], role)).collect())
            .collect()
    }

    #[test]
    fn colors_follow_godot_roles() {
        let text = "extends Node3D\n## Doc\n@export var speed: float = 2.5 # fast\nfunc _ready() -> void:\n\tif $Body/Mesh.visible:\n\t\tprint(&\"a\", ^\"b\", \"c\")";
        let lines = roles(text);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0], [("extends", Role::Keyword), ("Node3D", Role::EngineType)]);
        assert_eq!(lines[1], [("## Doc", Role::DocComment)]);
        assert!(lines[2].contains(&("@export", Role::Annotation)));
        assert!(lines[2].contains(&("float", Role::BaseType)));
        assert!(lines[2].contains(&("2.5", Role::Number)));
        assert!(lines[2].contains(&("# fast", Role::Comment)));
        assert!(lines[2].contains(&(":", Role::Symbol)));
        assert!(lines[3].contains(&("_ready", Role::FunctionDefinition)));
        assert!(lines[3].contains(&("void", Role::Keyword)));
        assert!(lines[4].contains(&("if", Role::ControlFlow)));
        assert!(lines[4].contains(&("$", Role::NodeReference)));
        assert!(lines[4].contains(&("Body", Role::NodeReference)));
        assert!(lines[4].contains(&("visible", Role::Member)));
        assert!(lines[5].contains(&("print", Role::Function)));
        assert!(lines[5].contains(&("&\"a\"", Role::StringName)));
        assert!(lines[5].contains(&("^\"b\"", Role::NodePath)));
        assert!(lines[5].contains(&("\"c\"", Role::String)));
    }

    #[test]
    fn multiline_strings_are_split_by_line() {
        let lines = roles("var a = \"\"\"one\ntwo\"\"\"\n");
        assert_eq!(lines[0].last(), Some(&("\"\"\"one", Role::String)));
        assert_eq!(lines[1], [("two\"\"\"", Role::String)]);
        assert_eq!(lines.len(), 3);
    }
}
