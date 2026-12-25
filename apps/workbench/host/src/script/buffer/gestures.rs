//! What the menus of Godot's shader editor do to the text: each gesture is one
//! undo step, on the selected lines or on the cursor's.

use super::{Buffer, Kind, Pos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    DuplicateSelection,
    DuplicateLines,
    MoveUp,
    MoveDown,
    Indent,
    Unindent,
    DeleteLines,
    JoinLines,
    TrimSpaces,
    TrimEnd,
    ToSpaces,
    ToTabs,
    Uppercase,
    Lowercase,
    Capitalize,
    /// Puts the selected lines in a region that folds.
    Region,
}

const TAB: usize = 4;

/// The indentation of a line, and the rest of it.
fn split_indent(line: &str) -> (&str, &str) {
    line.split_at(line.len() - line.trim_start_matches([' ', '\t']).len())
}

/// The columns an indentation covers.
fn width(indent: &str) -> usize {
    indent.chars().fold(0, |at, c| if c == '\t' { (at / TAB + 1) * TAB } else { at + 1 })
}

/// Each word with a capital, as Godot's Capitalize does.
fn capitalize(text: &str) -> String {
    let mut start = true;
    text.chars()
        .flat_map(|c| {
            let first = std::mem::replace(&mut start, !c.is_alphanumeric() && c != '_');
            if first { c.to_uppercase().collect::<Vec<_>>() } else { c.to_lowercase().collect() }
        })
        .collect()
}

/// Changes a line; each end of the selection keeps its place in the text of its line.
fn rewrite(lines: &mut [String], at: usize, line: String, cursor: &mut Pos, anchor: &mut Option<Pos>) {
    let grown = line.len() as isize - lines[at].len() as isize;
    for pos in [Some(cursor), anchor.as_mut()].into_iter().flatten() {
        if pos.line == at && pos.col > 0 {
            pos.col = pos.col.saturating_add_signed(grown);
        }
    }
    lines[at] = line;
}

impl Buffer {
    /// Whether the text is indented with spaces, after its first indented line.
    pub fn spaces(&self) -> bool {
        self.lines.iter().find(|line| line.starts_with([' ', '\t']) && !line.trim().is_empty()).is_some_and(|line| line.starts_with(' '))
    }

    /// False when it changed nothing.
    pub fn gesture(&mut self, gesture: Gesture) -> bool {
        let mut lines = self.lines.clone();
        let (mut cursor, mut anchor) = (self.cursor, self.anchor.filter(|anchor| *anchor != self.cursor));
        let selected = self.selected_lines();
        let (first, last) = (*selected.start(), *selected.end());
        let shift = |cursor: &mut Pos, anchor: &mut Option<Pos>, by: isize| {
            for pos in [Some(cursor), anchor.as_mut()].into_iter().flatten() {
                pos.line = pos.line.saturating_add_signed(by);
            }
        };
        match gesture {
            Gesture::DuplicateSelection => match self.selection() {
                Some((_, end)) => {
                    let text = self.selected_text().unwrap_or_default();
                    self.set_cursor(end, false);
                    self.insert(&text);
                    let to = self.cursor;
                    self.select(end, to);
                    return true;
                }
                None => return self.gesture(Gesture::DuplicateLines),
            },
            Gesture::DuplicateLines => {
                let copy = lines[first..=last].to_vec();
                lines.splice(last + 1..last + 1, copy);
                shift(&mut cursor, &mut anchor, (last - first + 1) as isize);
            }
            Gesture::MoveUp if first > 0 => {
                lines[first - 1..=last].rotate_left(1);
                shift(&mut cursor, &mut anchor, -1);
            }
            Gesture::MoveDown if last + 1 < lines.len() => {
                lines[first..=last + 1].rotate_right(1);
                shift(&mut cursor, &mut anchor, 1);
            }
            Gesture::MoveUp | Gesture::MoveDown => return false,
            Gesture::Indent => {
                let unit = if self.spaces() { " ".repeat(TAB) } else { "\t".into() };
                for at in first..=last {
                    if !lines[at].is_empty() || first == last {
                        let line = format!("{unit}{}", lines[at]);
                        if first == last && cursor.col == 0 && anchor.is_none() {
                            cursor.col = unit.len();
                            lines[at] = line;
                            break;
                        }
                        rewrite(&mut lines, at, line, &mut cursor, &mut anchor);
                    }
                }
            }
            Gesture::Unindent => {
                for at in first..=last {
                    let line = &lines[at];
                    let spaces = line.bytes().take(TAB).take_while(|byte| *byte == b' ').count();
                    let line = line[if line.starts_with('\t') { 1 } else { spaces }..].to_owned();
                    rewrite(&mut lines, at, line, &mut cursor, &mut anchor);
                }
            }
            Gesture::DeleteLines => {
                lines.drain(first..=last);
                if lines.is_empty() {
                    lines.push(String::new());
                }
                (cursor, anchor) = (Pos::new(first, cursor.col), None);
            }
            Gesture::JoinLines => {
                // Without a selection, the next line comes at the end of this one.
                let last = last.max(first + 1);
                if last >= lines.len() {
                    return false;
                }
                let joined = lines[first..=last].iter().enumerate().fold(String::new(), |joined, (index, line)| match (index, line.trim()) {
                    (0, _) => line.trim_end().to_owned(),
                    (_, "") => joined,
                    (_, line) if joined.trim().is_empty() => joined + line,
                    (_, line) => format!("{joined} {line}"),
                });
                (cursor, anchor) = (Pos::new(first, lines[first].trim_end().len()), None);
                lines.splice(first..=last, [joined]);
            }
            Gesture::Region => {
                if self.selection().is_none() {
                    return false;
                }
                let indent = split_indent(&lines[first]).0.to_owned();
                lines.insert(last + 1, format!("{indent}#endregion"));
                lines.insert(first, format!("{indent}#region Nouvelle région"));
                // The name is ready to be typed.
                let start = indent.len() + "#region ".len();
                (cursor, anchor) = (Pos::new(first, start + "Nouvelle région".len()), Some(Pos::new(first, start)));
            }
            Gesture::TrimSpaces => lines.iter_mut().for_each(|line| line.truncate(line.trim_end_matches([' ', '\t']).len())),
            Gesture::TrimEnd => {
                // One line break stays at the end.
                while lines.len() > 1 && lines[lines.len() - 1].is_empty() && lines[lines.len() - 2].is_empty() {
                    lines.pop();
                }
            }
            Gesture::ToSpaces | Gesture::ToTabs => {
                for at in 0..lines.len() {
                    let (indent, rest) = split_indent(&lines[at]);
                    let columns = width(indent);
                    let indent = if gesture == Gesture::ToSpaces { " ".repeat(columns) } else { "\t".repeat(columns / TAB) + &" ".repeat(columns % TAB) };
                    let line = indent + rest;
                    rewrite(&mut lines, at, line, &mut cursor, &mut anchor);
                }
            }
            Gesture::Uppercase | Gesture::Lowercase | Gesture::Capitalize => {
                let Some((start, end)) = self.selection() else { return false };
                let text = self.selected_text().unwrap_or_default();
                let changed = match gesture {
                    Gesture::Uppercase => text.to_uppercase(),
                    Gesture::Lowercase => text.to_lowercase(),
                    _ => capitalize(&text),
                };
                if changed == text {
                    return false;
                }
                self.select(start, end);
                self.insert(&changed);
                let end = self.cursor;
                self.select(start, end);
                return true;
            }
        }
        if lines == self.lines {
            // A line that passes one like it: only the cursor moves.
            (self.cursor, self.anchor) = (self.clamp(cursor), anchor.map(|anchor| self.clamp(anchor)));
            return false;
        }
        self.begin(Kind::Other);
        self.lines = lines;
        self.cursor = self.clamp(cursor);
        self.anchor = anchor.map(|anchor| self.clamp(anchor));
        true
    }
}

/// The lines after an edit, for what stays on its line, such as a bookmark:
/// those before the change stay, those after it move with the text.
pub fn follow_lines(rows: &mut Vec<usize>, before: &[String], after: &[String]) {
    let same = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let room = before.len().min(after.len()) - same;
    let end = before.iter().rev().zip(after.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    rows.retain_mut(|row| {
        if *row >= before.len() - end {
            *row = *row + after.len() - before.len();
            return true;
        }
        // A changed line keeps its mark while its place exists.
        *row < same || *row < after.len() - end || (after.len() == before.len())
    });
    rows.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(text: &str, from: (usize, usize), to: (usize, usize), gesture: Gesture) -> (String, Pos, Option<Pos>) {
        let mut b = Buffer::new(text);
        b.set_cursor(Pos::new(from.0, from.1), false);
        if from != to {
            b.set_cursor(Pos::new(to.0, to.1), true);
        }
        let changed = b.gesture(gesture);
        let result = (b.text(), b.cursor, b.anchor);
        assert_eq!(changed, b.text() != text);
        if changed {
            assert!(b.undo());
            while b.undo() {}
            assert_eq!(b.text(), text, "{gesture:?} comes back");
        }
        result
    }

    #[test]
    fn lines_move_copy_and_go() {
        use Gesture::*;
        assert_eq!(after("a\nb\nc", (1, 1), (1, 1), MoveUp), ("b\na\nc".into(), Pos::new(0, 1), None));
        assert_eq!(after("a\nb\nc", (0, 0), (1, 1), MoveDown), ("c\na\nb".into(), Pos::new(2, 1), Some(Pos::new(1, 0))));
        assert_eq!(after("a\nb", (0, 0), (0, 0), MoveUp).0, "a\nb");
        assert_eq!(after("a\na", (1, 1), (1, 1), MoveUp), ("a\na".into(), Pos::new(0, 1), None));
        assert_eq!(after("a\nb", (0, 1), (0, 1), DuplicateLines), ("a\na\nb".into(), Pos::new(1, 1), None));
        assert_eq!(after("ab\nc", (0, 0), (0, 1), DuplicateSelection), ("aab\nc".into(), Pos::new(0, 2), Some(Pos::new(0, 1))));
        assert_eq!(after("ab\nc", (0, 1), (0, 1), DeleteLines), ("c".into(), Pos::new(0, 1), None));
        assert_eq!(after("ab", (0, 1), (0, 1), DeleteLines), (String::new(), Pos::new(0, 0), None));
        assert_eq!(after("\tab \n\n\tc\nd", (0, 0), (2, 1), JoinLines).0, "\tab c\nd");
        assert_eq!(after("a\nb", (0, 0), (0, 0), JoinLines), ("a b".into(), Pos::new(0, 1), None));
        assert_eq!(after("a\nb", (1, 0), (1, 0), JoinLines).0, "a\nb", "nothing after the last line");
    }

    #[test]
    fn indentation_and_ends_of_lines() {
        use Gesture::*;
        assert_eq!(after("a\n\nb", (0, 0), (2, 1), Indent), ("\ta\n\n\tb".into(), Pos::new(2, 2), Some(Pos::new(0, 0))));
        assert_eq!(after("\ta\n  b", (0, 2), (1, 3), Unindent), ("a\nb".into(), Pos::new(1, 1), Some(Pos::new(0, 1))));
        assert_eq!(after("    a\nb", (1, 0), (1, 0), Indent).0, "    a\n    b", "as the rest of the text");
        assert_eq!(after("\ta\n\t\tb", (1, 3), (1, 3), ToSpaces), ("    a\n        b".into(), Pos::new(1, 9), None));
        assert_eq!(after("    a\n      b", (0, 0), (0, 0), ToTabs).0, "\ta\n\t  b");
        assert_eq!(after("a \t\nb", (0, 3), (0, 3), TrimSpaces), ("a\nb".into(), Pos::new(0, 1), None));
        assert_eq!(after("a\n\n\n", (3, 0), (3, 0), TrimEnd), ("a\n".into(), Pos::new(1, 0), None));
    }

    #[test]
    fn a_region_holds_the_selected_lines() {
        assert_eq!(after("a\n\tb\nc", (1, 0), (1, 2), Gesture::Region), ("a\n\t#region Nouvelle région\n\tb\n\t#endregion\nc".into(), Pos::new(1, 25), Some(Pos::new(1, 9))));
    }

    #[test]
    fn the_case_of_the_selection_changes() {
        use Gesture::*;
        assert_eq!(after("vec été", (0, 0), (0, 9), Uppercase).0, "VEC ÉTÉ");
        assert_eq!(after("a big_one", (0, 0), (0, 9), Capitalize).0, "A Big_one");
        assert_eq!(after("ABC", (0, 0), (0, 0), Lowercase).0, "ABC", "without a selection, nothing");
    }

    #[test]
    fn marks_follow_their_lines() {
        let lines = |text: &str| text.split('\n').map(str::to_owned).collect::<Vec<_>>();
        let follow = |before: &str, after: &str, rows: &[usize]| {
            let mut rows = rows.to_vec();
            follow_lines(&mut rows, &lines(before), &lines(after));
            rows
        };
        assert_eq!(follow("a\nb\nc", "a\nnew\nb\nc", &[0, 1, 2]), [0, 2, 3]);
        assert_eq!(follow("a\nb\nc", "a\nc", &[0, 1, 2]), [0, 1], "a line that goes takes its mark");
        assert_eq!(follow("a\nb\nc", "a\nbb\nc", &[1]), [1]);
    }
}
