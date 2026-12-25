//! What Godot would report on a script, from GDSuite's gdanalyzer: errors
//! and warnings with Godot's messages, found while the text is typed.

use gdanalyzer::project::Project;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    /// Godot's editor colors, read from its theme.
    pub fn color(self) -> u32 {
        match self {
            Severity::Error if !crate::theme::dark() => crate::theme::get().error << 8 | 0xff,
            Severity::Warning if !crate::theme::dark() => crate::theme::get().warning << 8 | 0xff,
            Severity::Error => 0xff786bff,
            Severity::Warning => 0xd4c79eff,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    /// The line, from 0.
    pub line: usize,
    /// The column Godot gives, from 1, in characters.
    pub column: usize,
    /// The bytes of the line to underline: the word at the column, or the
    /// line's code when there is no word there.
    pub range: Range<usize>,
    pub severity: Severity,
    pub message: String,
}

/// The errors and warnings Godot reports for `text`, the script at
/// `resource` in `project`, as GDSuite's language server finds them.
pub fn analyze(project: &Project, text: &str, resource: &str) -> Vec<Diagnostic> {
    let (mut script, parsed) = project.analyze_source(text, resource);
    // Godot reports no warning for a script that doesn't parse; with the
    // project's settings, some are errors and some are ignored.
    if parsed {
        script.apply_warning_settings(project.warning_settings());
    } else {
        script.warnings.clear();
    }
    // As Godot's loader: the first syntax error only, or every error of the analysis.
    let errors = if parsed { &script.errors[..] } else { &script.errors[..script.errors.len().min(1)] };
    let lines: Vec<&str> = text.split('\n').collect();
    let mut found: Vec<Diagnostic> = Vec::new();
    let mut add = |line: i32, column: i32, severity, message| {
        let line = (line.max(1) - 1) as usize;
        // Godot often explains one mistake twice on a line: the first one is kept.
        if found.iter().any(|diagnostic| diagnostic.line == line) {
            return;
        }
        let range = word(lines.get(line).copied().unwrap_or(""), column);
        found.push(Diagnostic { line, column: column.max(1) as usize, range, severity, message });
    };
    for error in errors {
        add(error.start_line, error.start_column, Severity::Error, error.message.clone());
    }
    for warning in &script.warnings {
        let message = gdanalyzer::warning::message(warning.code, &warning.symbols);
        add(warning.start_line, warning.start_column, Severity::Warning, format!("{message} ({})", warning.code));
    }
    found.sort_by_key(|diagnostic| (diagnostic.line, diagnostic.severity == Severity::Warning));
    found
}

/// The bytes of the word at `column` (from 1, in characters), or of the
/// line's code when the column is past its end or not on a word.
pub(crate) fn word(line: &str, column: i32) -> Range<usize> {
    let line = line.trim_end_matches('\r');
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let byte = |index: usize| chars.get(index).map_or(line.len(), |(byte, _)| *byte);
    let code = || {
        let start = line.len() - line.trim_start().len();
        start..line.trim_end().len().max(start)
    };
    let start = (column.max(1) - 1) as usize;
    if start >= chars.len() {
        return code();
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let end = (start..chars.len()).find(|&index| !is_word(chars[index].1)).unwrap_or(chars.len());
    if end == start {
        return byte(start)..code().end.max(byte(start));
    }
    byte(start)..byte(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_and_warnings_come_with_godot_messages() {
        let project = Project::new();
        let text = "extends Node\n\nvar speed: int = \"fast\"\n\nfunc _process(delta: float) -> void:\n\tpass\n";
        let found = analyze(&project, text, "res://player.gd");
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].line, found[0].severity), (2, Severity::Error));
        assert_eq!(found[0].message, "Cannot assign a value of type \"String\" as \"int\".");
        assert_eq!((found[1].line, found[1].severity), (4, Severity::Warning));
        assert!(found[1].message.contains("\"delta\"") && found[1].message.ends_with("(UNUSED_PARAMETER)"));
        assert_eq!(&text.split('\n').nth(4).unwrap()[found[1].range.clone()], "delta");
    }

    #[test]
    fn a_syntax_error_alone() {
        let found = analyze(&Project::new(), "extends Node\nfunc (\nvar x: int = \"a\"\n", "res://a.gd");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].severity, Severity::Error);
    }

    #[test]
    fn words_and_line_code() {
        assert_eq!(word("\tvar éa_b = 1", 6), 5..10);
        assert_eq!(word("\tx = \"s\"", 6), 5..8);
        assert_eq!(word("\tpass  ", 40), 1..5);
    }
}
