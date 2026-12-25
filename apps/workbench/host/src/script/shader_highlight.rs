//! Colors of a Godot shader (`.gdshader`), with the roles of Godot 4.8's
//! shader editor: keywords and types, control flow, built-in variables,
//! function calls, numbers, comments and preprocessor lines.

use super::highlight::Role;
use std::ops::Range;

/// Keywords, types, qualifiers and uniform hints: Godot's keyword color.
const KEYWORDS: &[&str] = &[
    "shader_type", "render_mode", "stencil_mode", "uniform", "global", "instance", "varying", "const", "struct",
    "in", "out", "inout", "flat", "smooth", "lowp", "mediump", "highp", "true", "false", "void", "bool", "bvec2",
    "bvec3", "bvec4", "int", "ivec2", "ivec3", "ivec4", "uint", "uvec2", "uvec3", "uvec4", "float", "vec2", "vec3",
    "vec4", "mat2", "mat3", "mat4", "sampler2D", "isampler2D", "usampler2D", "sampler2DArray", "isampler2DArray",
    "usampler2DArray", "sampler3D", "isampler3D", "usampler3D", "samplerCube", "samplerCubeArray",
    "samplerExternalOES", "group_uniforms", "source_color", "hint_range", "hint_enum", "hint_normal",
    "hint_default_white", "hint_default_black", "hint_default_transparent", "hint_anisotropy", "hint_roughness_r",
    "hint_roughness_g", "hint_roughness_b", "hint_roughness_a", "hint_roughness_normal", "hint_roughness_gray",
    "hint_screen_texture", "hint_normal_roughness_texture", "hint_depth_texture", "filter_nearest",
    "filter_linear", "filter_nearest_mipmap", "filter_linear_mipmap", "filter_nearest_mipmap_anisotropic",
    "filter_linear_mipmap_anisotropic", "repeat_enable", "repeat_disable", "instance_index",
];

const CONTROL_FLOW: &[&str] = &["if", "else", "for", "while", "do", "switch", "case", "default", "break", "continue", "return", "discard"];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The colored spans of each line of `text`, as byte ranges in the line.
pub fn highlight(text: &str) -> Vec<Vec<(Range<usize>, Role)>> {
    let mut in_comment = false;
    text.split('\n')
        .map(|line| {
            let mut spans = Vec::new();
            let mut at = 0;
            if in_comment {
                let close = line.find("*/");
                in_comment = close.is_none();
                let end = close.map_or(line.len(), |end| end + 2);
                spans.push((0..end, Role::Comment));
                at = end;
            }
            if at == 0 && line.trim_start().starts_with('#') {
                let start = line.len() - line.trim_start().len();
                return vec![(start..line.trim_end().len(), Role::Annotation)];
            }
            while at < line.len() {
                let rest = &line[at..];
                let c = rest.chars().next().unwrap();
                if rest.starts_with("//") {
                    spans.push((at..line.len(), Role::Comment));
                    break;
                }
                if let Some(inside) = rest.strip_prefix("/*") {
                    let end = inside.find("*/").map(|end| at + end + 4);
                    in_comment = end.is_none();
                    let end = end.unwrap_or(line.len());
                    spans.push((at..end, Role::Comment));
                    at = end;
                    continue;
                }
                if c == '"' {
                    let end = rest[1..].find('"').map_or(line.len(), |end| at + end + 2);
                    spans.push((at..end, Role::String));
                    at = end;
                    continue;
                }
                if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|n: char| n.is_ascii_digit())) {
                    let end = rest.find(|n: char| !(n.is_ascii_alphanumeric() || n == '.')).map_or(line.len(), |end| at + end);
                    spans.push((at..end, Role::Number));
                    at = end;
                    continue;
                }
                if is_word(c) {
                    let end = rest.find(|n: char| !is_word(n)).map_or(line.len(), |end| at + end);
                    let word = &line[at..end];
                    let called = line[end..].trim_start().starts_with('(');
                    let role = if CONTROL_FLOW.contains(&word) {
                        Some(Role::ControlFlow)
                    } else if KEYWORDS.contains(&word) {
                        Some(Role::Keyword)
                    } else if called {
                        Some(Role::Function)
                    } else if word.len() > 1 && word.chars().all(|n| n.is_ascii_uppercase() || n.is_ascii_digit() || n == '_') {
                        Some(Role::Member)
                    } else {
                        None
                    };
                    if let Some(role) = role {
                        spans.push((at..end, role));
                    }
                    at = end;
                    continue;
                }
                if !c.is_whitespace() {
                    spans.push((at..at + c.len_utf8(), Role::Symbol));
                }
                at += c.len_utf8();
            }
            spans
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(text: &str, line: usize) -> Vec<(&str, Role)> {
        let lines: Vec<&str> = text.split('\n').collect();
        highlight(text)[line].iter().map(|(range, role)| (&lines[line][range.clone()], *role)).collect()
    }

    #[test]
    fn keywords_built_ins_calls_and_numbers() {
        let text = "shader_type spatial;\nuniform vec4 tint : source_color = vec4(1.0, 0.5, 0.0, 1.0);\nvoid fragment() {\n\tif (true) { ALBEDO = tint.rgb * 2.0; }\n}";
        let first = roles(text, 0);
        assert_eq!(first[0], ("shader_type", Role::Keyword));
        let second = roles(text, 1);
        assert!(second.contains(&("uniform", Role::Keyword)) && second.contains(&("source_color", Role::Keyword)));
        assert!(second.contains(&("vec4", Role::Keyword)) && second.contains(&("0.5", Role::Number)));
        assert!(roles(text, 2).contains(&("fragment", Role::Function)));
        let fourth = roles(text, 3);
        assert!(fourth.contains(&("if", Role::ControlFlow)) && fourth.contains(&("ALBEDO", Role::Member)));
        assert!(!fourth.iter().any(|(word, _)| *word == "tint"), "a uniform keeps the text color");
    }

    #[test]
    fn comments_strings_and_preprocessor() {
        let text = "#include \"res://a.gdshaderinc\"\nfloat a; // note\n/* one\ntwo */ float b;";
        assert_eq!(roles(text, 0), [("#include \"res://a.gdshaderinc\"", Role::Annotation)]);
        assert!(roles(text, 1).contains(&("// note", Role::Comment)));
        assert_eq!(roles(text, 2), [("/* one", Role::Comment)]);
        let last = roles(text, 3);
        assert_eq!(last[0], ("two */", Role::Comment));
        assert!(last.contains(&("float", Role::Keyword)));
    }
}
