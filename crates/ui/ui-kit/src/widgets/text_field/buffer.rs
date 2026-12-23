//! The text and selection of a field, without anything about drawing it.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

const UNDO_LIMIT: usize = 100;

#[derive(Clone, Default)]
struct Snapshot {
    text: String,
    /// Where the selection was started, then the caret.
    anchor: usize,
    caret: usize,
}

#[derive(Default)]
pub struct Buffer {
    current: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Characters typed one after the other are undone together.
    typing: bool,
    /// Text being composed by an input method.
    pub marked: Option<Range<usize>>,
    /// Passwords leave no copies behind.
    pub keep_history: bool,
}

impl Buffer {
    pub fn new() -> Self {
        Self {
            keep_history: true,
            ..Self::default()
        }
    }

    pub fn text(&self) -> &str {
        &self.current.text
    }

    pub fn caret(&self) -> usize {
        self.current.caret
    }

    pub fn is_reversed(&self) -> bool {
        self.current.caret < self.current.anchor
    }

    pub fn selection(&self) -> Range<usize> {
        self.current.anchor.min(self.current.caret)..self.current.anchor.max(self.current.caret)
    }

    pub fn selected_text(&self) -> &str {
        &self.current.text[self.selection()]
    }

    /// Replaces everything and forgets the past.
    pub fn reset(&mut self, text: String) {
        let end = text.len();
        self.current = Snapshot {
            text,
            anchor: end,
            caret: end,
        };
        self.undo.clear();
        self.redo.clear();
        self.typing = false;
        self.marked = None;
    }

    /// `extend` keeps the other end of the selection.
    pub fn move_to(&mut self, offset: usize, extend: bool) {
        self.current.caret = offset;
        if !extend {
            self.current.anchor = offset;
        }
        self.typing = false;
    }

    pub fn select(&mut self, range: Range<usize>) {
        self.current.anchor = range.start;
        self.current.caret = range.end;
        self.typing = false;
    }

    pub fn select_all(&mut self) {
        self.select(0..self.current.text.len());
    }

    /// Replaces `range`, or else the text being composed, or else the selection.
    pub fn replace(&mut self, range: Option<Range<usize>>, new_text: &str) {
        let composing = self.marked.is_some();
        let range = range.or_else(|| self.marked.take()).unwrap_or_else(|| self.selection());
        let typed = new_text.chars().count() == 1 && range.is_empty();
        if !(composing || typed && self.typing) {
            self.remember();
        }
        self.current.text.replace_range(range.clone(), new_text);
        self.move_to(range.start + new_text.len(), false);
        self.marked = None;
        self.typing = typed;
    }

    /// Like [`Self::replace`], for text the input method may still change. `selection` is relative to it.
    pub fn compose(&mut self, range: Option<Range<usize>>, new_text: &str, selection: Option<Range<usize>>) {
        let start = range
            .clone()
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection())
            .start;
        self.replace(range, new_text);
        self.marked = (!new_text.is_empty()).then(|| start..start + new_text.len());
        if let Some(selection) = selection {
            self.select(start + selection.start..start + selection.end);
        }
    }

    fn remember(&mut self) {
        self.redo.clear();
        if self.keep_history {
            if self.undo.len() == UNDO_LIMIT {
                self.undo.remove(0);
            }
            self.undo.push(self.current.clone());
        }
    }

    /// Returns whether there was something to undo.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.current, previous));
        self.typing = false;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.current, next));
        self.typing = false;
        true
    }

    pub fn previous_character(&self) -> usize {
        self.text()[..self.caret()]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    pub fn next_character(&self) -> usize {
        self.caret() + self.text()[self.caret()..].graphemes(true).next().map_or(0, str::len)
    }

    pub fn previous_word(&self) -> usize {
        word_starts(self.text())
            .take_while(|start| *start < self.caret())
            .last()
            .unwrap_or(0)
    }

    pub fn next_word(&self) -> usize {
        word_starts(self.text())
            .find(|start| *start > self.caret())
            .unwrap_or(self.text().len())
    }

    /// The word around `offset`, with its trailing spaces, as a double click selects it.
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let start = word_starts(self.text())
            .take_while(|start| *start <= offset)
            .last()
            .unwrap_or(0);
        start
            ..word_starts(self.text())
                .find(|next| *next > start)
                .unwrap_or(self.text().len())
    }

    pub fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut units = 0;
        self.text()
            .char_indices()
            .find(|(_, character)| {
                let found = units >= offset;
                units += character.len_utf16();
                found
            })
            .map_or(self.text().len(), |(index, _)| index)
    }

    pub fn offset_to_utf16(&self, offset: usize) -> usize {
        self.text()[..offset].encode_utf16().count()
    }
}

/// A word starts after a space.
fn word_starts(text: &str) -> impl Iterator<Item = usize> {
    let mut after_space = true;
    text.char_indices().filter_map(move |(index, character)| {
        let starts = after_space && !character.is_whitespace();
        after_space = character.is_whitespace();
        starts.then_some(index)
    })
}

#[cfg(test)]
mod tests {
    use super::Buffer;

    fn buffer(text: &str) -> Buffer {
        let mut buffer = Buffer::new();
        buffer.reset(text.into());
        buffer
    }

    #[test]
    fn typing_replaces_the_selection_and_is_undone_in_one_step() {
        let mut buffer = buffer("ancien");
        buffer.select_all();
        for letter in ["s", "r", "v"] {
            buffer.replace(None, letter);
        }
        assert_eq!(buffer.text(), "srv");
        assert!(buffer.undo());
        assert_eq!(buffer.text(), "s", "the first letter also deleted the selection");
        assert!(buffer.undo());
        assert_eq!((buffer.text(), buffer.selected_text()), ("ancien", "ancien"));
        assert!(!buffer.undo());
        assert!(buffer.redo());
        assert_eq!(buffer.text(), "s");
    }

    #[test]
    fn moves_by_whole_characters_and_words() {
        let mut buffer = buffer("été e\u{301}t");
        buffer.move_to(buffer.previous_character(), false);
        buffer.move_to(buffer.previous_character(), false);
        assert_eq!(
            buffer.caret(),
            "été ".len(),
            "a letter and its combining accent are one step"
        );
        buffer.move_to(buffer.previous_word(), true);
        assert_eq!(buffer.selected_text(), "été ");
        assert!(buffer.is_reversed());
        assert_eq!(buffer.word_at(2), 0.."été ".len());
    }

    #[test]
    fn composition_replaces_itself_until_it_is_committed() {
        let mut buffer = buffer("a");
        buffer.compose(None, "に", None);
        buffer.compose(None, "日本", Some(0..3));
        assert_eq!((buffer.text(), buffer.selected_text()), ("a日本", "日"));
        buffer.replace(None, "日本");
        assert_eq!(buffer.text(), "a日本");
        assert!(buffer.marked.is_none());
    }

    #[test]
    fn converts_utf16_offsets() {
        let buffer = buffer("é😀b");
        assert_eq!(buffer.offset_from_utf16(3), "é😀".len());
        assert_eq!(buffer.offset_to_utf16("é😀".len()), 3);
        assert_eq!(buffer.offset_from_utf16(99), buffer.text().len());
    }

    #[test]
    fn a_password_field_keeps_no_past() {
        let mut buffer = buffer("");
        buffer.keep_history = false;
        buffer.replace(None, "secret");
        assert!(!buffer.undo());
    }
}
