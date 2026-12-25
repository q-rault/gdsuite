//! The text of an open script: lines, cursor, selection and undo history.
//! Positions count bytes within a line, always on a character boundary.

pub mod gestures;

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

/// What the last edit was, to merge typing into one undo step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Other,
    Word,
    Space,
}

#[derive(Clone)]
struct Snapshot {
    lines: Vec<String>,
    revision: u64,
    cursor: Pos,
    anchor: Option<Pos>,
}

pub struct Buffer {
    lines: Vec<String>,
    crlf: bool,
    pub cursor: Pos,
    /// The other end of the selection, when there is one.
    pub anchor: Option<Pos>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last: Kind,
    /// The undo step the text is at, and the one when it was saved.
    revision: u64,
    saved: Option<u64>,
    /// The last undo step given out.
    steps: u64,
    /// Counts every change of the text, undo included.
    version: u64,
}

const HISTORY: usize = 500;

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The bytes of every place of `query` in a line, without overlaps; letters in
/// any case unless `case`.
pub fn matches_in(line: &str, query: &str, case: bool) -> Vec<std::ops::Range<usize>> {
    let same = |a: char, b: char| a == b || !case && a.to_lowercase().eq(b.to_lowercase());
    let mut found = Vec::new();
    let mut at = 0;
    while at < line.len() && !query.is_empty() {
        let mut end = at;
        let mut rest = line[at..].chars();
        let matched = query.chars().all(|wanted| {
            rest.next().is_some_and(|ch| {
                end += ch.len_utf8();
                same(ch, wanted)
            })
        });
        if matched {
            found.push(at..end);
            at = end;
        } else {
            at += line[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    found
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        let crlf = text.contains("\r\n");
        let text = if crlf { text.replace("\r\n", "\n") } else { text.to_owned() };
        Self {
            lines: text.split('\n').map(str::to_owned).collect(),
            crlf,
            cursor: Pos::default(),
            anchor: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last: Kind::Other,
            revision: 0,
            saved: Some(0),
            steps: 0,
            version: 0,
        }
    }

    pub fn text(&self) -> String {
        self.lines.join(if self.crlf { "\r\n" } else { "\n" })
    }

    /// The text with `\n` line breaks, whatever the file uses.
    pub fn text_lf(&self) -> String {
        self.lines.join("\n")
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn line(&self, index: usize) -> &str {
        &self.lines[index]
    }

    pub fn dirty(&self) -> bool {
        self.saved != Some(self.revision)
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.revision);
        self.last = Kind::Other;
    }

    /// The selection, start first, when it is not empty.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let anchor = self.anchor.filter(|anchor| *anchor != self.cursor)?;
        Some((anchor.min(self.cursor), anchor.max(self.cursor)))
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection()?;
        Some(self.range_text(start, end))
    }

    fn range_text(&self, start: Pos, end: Pos) -> String {
        if start.line == end.line {
            return self.lines[start.line][start.col..end.col].to_owned();
        }
        let mut text = self.lines[start.line][start.col..].to_owned();
        for line in &self.lines[start.line + 1..end.line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&self.lines[end.line][..end.col]);
        text
    }

    /// The nearest valid position.
    pub fn clamp(&self, pos: Pos) -> Pos {
        let line = pos.line.min(self.lines.len() - 1);
        let text = &self.lines[line];
        let mut col = pos.col.min(text.len());
        while !text.is_char_boundary(col) {
            col -= 1;
        }
        Pos { line, col }
    }

    pub fn set_cursor(&mut self, pos: Pos, select: bool) {
        let pos = self.clamp(pos);
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = pos;
        self.last = Kind::Other;
    }

    /// One character to the left, or to the start of the selection.
    pub fn move_left(&mut self) {
        if let Some((start, _)) = self.selection() {
            return self.set_cursor(start, false);
        }
        let Pos { line, col } = self.cursor;
        let pos = match self.lines[line][..col].chars().next_back() {
            Some(c) => Pos::new(line, col - c.len_utf8()),
            None if line > 0 => Pos::new(line - 1, self.lines[line - 1].len()),
            None => self.cursor,
        };
        self.set_cursor(pos, false);
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            lines: self.lines.clone(),
            revision: self.revision,
            cursor: self.cursor,
            anchor: self.anchor,
        }
    }

    /// Records the text before an edit, unless it continues the last one.
    fn begin(&mut self, kind: Kind) {
        let merge = kind != Kind::Other && kind == self.last && self.saved != Some(self.revision);
        if !merge {
            self.undo.push(self.snapshot());
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
            self.steps += 1;
            self.revision = self.steps;
        }
        self.redo.clear();
        self.last = kind;
        self.version += 1;
    }

    fn delete_range(&mut self, start: Pos, end: Pos) {
        let tail = self.lines[end.line][end.col..].to_owned();
        self.lines.drain(start.line + 1..=end.line);
        let line = &mut self.lines[start.line];
        line.truncate(start.col);
        line.push_str(&tail);
        self.cursor = start;
        self.anchor = None;
    }

    fn insert_raw(&mut self, text: &str) {
        let Pos { line, col } = self.cursor;
        let tail = self.lines[line].split_off(col);
        let mut parts = text.split('\n');
        self.lines[line].push_str(parts.next().unwrap_or_default());
        let mut row = line;
        for part in parts {
            row += 1;
            self.lines.insert(row, part.to_owned());
        }
        let col = self.lines[row].len();
        self.lines[row].push_str(&tail);
        self.cursor = Pos::new(row, col);
    }

    /// Types or pastes `text` over the selection.
    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let kind = match text.chars().next() {
            _ if self.selection().is_some() || text.chars().count() != 1 => Kind::Other,
            Some(c) if word_char(c) => Kind::Word,
            Some(c) if c == ' ' || c == '\t' => Kind::Space,
            _ => Kind::Other,
        };
        self.begin(kind);
        if let Some((start, end)) = self.selection() {
            self.delete_range(start, end);
        }
        self.anchor = None;
        self.insert_raw(&text);
    }

    fn selected_lines(&self) -> std::ops::RangeInclusive<usize> {
        match self.selection() {
            // A selection ending at the start of a line leaves that line out.
            Some((start, end)) if end.col == 0 && end.line > start.line => start.line..=end.line - 1,
            Some((start, end)) => start.line..=end.line,
            None => self.cursor.line..=self.cursor.line,
        }
    }

    /// ⌘K: comments the selected lines out with `mark`, or back in.
    pub fn toggle_comment(&mut self, mark: &str) {
        let lines = self.selected_lines();
        let commented = lines
            .clone()
            .filter(|line| !self.lines[*line].trim().is_empty())
            .all(|line| self.lines[line].starts_with(mark));
        self.begin(Kind::Other);
        for line in lines.clone() {
            if commented {
                if self.lines[line].starts_with(mark) {
                    self.lines[line].drain(..mark.len());
                }
            } else if !self.lines[line].trim().is_empty() {
                self.lines[line].insert_str(0, mark);
            }
        }
        for pos in [Some(&mut self.cursor), self.anchor.as_mut()].into_iter().flatten() {
            if lines.contains(&pos.line) {
                pos.col = if commented { pos.col.saturating_sub(mark.len()) } else if pos.col > 0 { pos.col + mark.len() } else { 0 };
            }
        }
        self.cursor = self.clamp(self.cursor);
    }

    /// Every place of `query` in the text, start first, without overlaps;
    /// letters in any case unless `case`. A query spans one line at most.
    pub fn find_all(&self, query: &str, case: bool) -> Vec<(Pos, Pos)> {
        if query.is_empty() || query.contains('\n') {
            return Vec::new();
        }
        let place = |(index, line)| matches_in(line, query, case).into_iter().map(move |range| (Pos::new(index, range.start), Pos::new(index, range.end)));
        self.lines.iter().map(String::as_str).enumerate().flat_map(place).collect()
    }

    /// Selects from `start` to `end`, the cursor at `end`.
    pub fn select(&mut self, start: Pos, end: Pos) {
        self.set_cursor(start, false);
        self.set_cursor(end, true);
    }

    /// Replaces the whole text in one undo step, as formatting does. The
    /// cursor keeps its line. False when the text is already this one.
    pub fn replace_all(&mut self, text: &str) -> bool {
        let lines: Vec<String> = text.replace("\r\n", "\n").split('\n').map(str::to_owned).collect();
        if lines == self.lines {
            return false;
        }
        self.begin(Kind::Other);
        self.lines = lines;
        self.anchor = None;
        self.cursor = self.clamp(self.cursor);
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else { return false };
        self.redo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else { return false };
        self.undo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.version += 1;
        self.revision = snapshot.revision;
        self.lines = snapshot.lines;
        self.cursor = snapshot.cursor;
        self.anchor = snapshot.anchor;
        self.last = Kind::Other;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(text: &str, cursor: Pos) -> Buffer {
        let mut buffer = Buffer::new(text);
        buffer.set_cursor(cursor, false);
        buffer
    }

    #[test]
    fn typing_merges_into_one_undo_step_per_word() {
        let mut b = buffer("extends Node\n", Pos::new(1, 0));
        for c in "var speed".chars() {
            b.insert(&c.to_string());
        }
        assert_eq!(b.text(), "extends Node\nvar speed");
        assert!(b.dirty());
        b.undo();
        assert_eq!(b.text(), "extends Node\nvar ");
        b.undo();
        b.undo();
        assert_eq!(b.text(), "extends Node\n");
        assert!(!b.dirty());
        b.redo();
        assert_eq!(b.text(), "extends Node\nvar");
    }

    #[test]
    fn comments_and_keeps_line_endings() {
        let mut b = buffer("a\nb\nc", Pos::new(0, 0));
        b.set_cursor(Pos::new(2, 0), true);
        b.toggle_comment("#");
        assert_eq!(b.text(), "#a\n#b\nc");
        b.toggle_comment("#");
        assert_eq!(b.text(), "a\nb\nc");
        b.toggle_comment("//");
        assert_eq!(b.text(), "//a\n//b\nc");
        let b = Buffer::new("a\r\nb\r\n");
        assert_eq!(b.lines().len(), 3);
        assert_eq!(b.text(), "a\r\nb\r\n");
    }

    #[test]
    fn finds_in_any_case_without_overlaps() {
        let b = buffer("Été été\naaa", Pos::new(0, 0));
        assert_eq!(b.find_all("été", false), vec![(Pos::new(0, 0), Pos::new(0, 5)), (Pos::new(0, 6), Pos::new(0, 11))]);
        assert_eq!(b.find_all("été", true), vec![(Pos::new(0, 6), Pos::new(0, 11))]);
        assert_eq!(b.find_all("aa", false), vec![(Pos::new(1, 0), Pos::new(1, 2))]);
        assert!(b.find_all("", false).is_empty() && b.find_all("x", false).is_empty());
    }

    #[test]
    fn replace_all_is_one_undo_step() {
        let mut b = buffer("var x=1\r\nvar y=2", Pos::new(1, 7));
        assert!(b.replace_all("var x = 1\nvar y = 2\n"));
        assert_eq!(b.text(), "var x = 1\r\nvar y = 2\r\n");
        assert_eq!(b.cursor, Pos::new(1, 7));
        assert!(!b.replace_all("var x = 1\nvar y = 2\n"));
        assert!(b.undo());
        assert_eq!(b.text(), "var x=1\r\nvar y=2");
        assert!(!b.dirty());
    }
}
