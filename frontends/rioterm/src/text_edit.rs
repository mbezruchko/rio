// Caret editing for single-line text fields (the search overlay),
// following macOS text field conventions: arrows move a char, Option
// a word, Cmd to the line's edge; Backspace and Delete erase the same
// spans backward and forward.
//
// The caret is a char index (not a byte index), so multi-byte text
// such as Cyrillic moves and erases one letter at a time.

/// How far a caret motion or an erase reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Char,
    /// Spaces next to the caret, then one run of word chars, or of
    /// punctuation (the command palette's Option+Backspace rule).
    Word,
    /// To the start or end of the text.
    Line,
}

#[inline]
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The caret position `reach` away from `caret`, backward or forward.
pub fn target(text: &str, caret: usize, reach: Reach, forward: bool) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    match (reach, forward) {
        (Reach::Char, false) => caret.saturating_sub(1),
        (Reach::Char, true) => (caret + 1).min(chars.len()),
        (Reach::Line, false) => 0,
        (Reach::Line, true) => chars.len(),
        (Reach::Word, false) => {
            let mut i = caret;
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            if i > 0 {
                let word = is_word(chars[i - 1]);
                while i > 0
                    && !chars[i - 1].is_whitespace()
                    && is_word(chars[i - 1]) == word
                {
                    i -= 1;
                }
            }
            i
        }
        (Reach::Word, true) => {
            let mut i = caret;
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i < chars.len() {
                let word = is_word(chars[i]);
                while i < chars.len()
                    && !chars[i].is_whitespace()
                    && is_word(chars[i]) == word
                {
                    i += 1;
                }
            }
            i
        }
    }
}

#[inline]
fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(i, _)| i)
}

/// Insert `c` at the caret; returns the new caret.
pub fn insert(text: &mut String, caret: usize, c: char) -> usize {
    let caret = caret.min(text.chars().count());
    text.insert(byte_index(text, caret), c);
    caret + 1
}

/// Erase from the caret to `reach` away from it; returns the new caret.
pub fn erase(text: &mut String, caret: usize, reach: Reach, forward: bool) -> usize {
    let caret = caret.min(text.chars().count());
    let other = target(text, caret, reach, forward);
    let (from, to) = (caret.min(other), caret.max(other));
    text.replace_range(byte_index(text, from)..byte_index(text, to), "");
    from
}

#[cfg(test)]
mod tests {
    use super::*;

    fn erased(text: &str, caret: usize, reach: Reach, forward: bool) -> (String, usize) {
        let mut text = text.to_string();
        let caret = erase(&mut text, caret, reach, forward);
        (text, caret)
    }

    #[test]
    fn moves_by_char_and_stops_at_the_edges() {
        assert_eq!(target("abc", 3, Reach::Char, false), 2);
        assert_eq!(target("abc", 0, Reach::Char, false), 0);
        assert_eq!(target("abc", 3, Reach::Char, true), 3);
        assert_eq!(target("abc", 99, Reach::Char, false), 2);
    }

    #[test]
    fn moves_by_word_over_spaces_then_one_run() {
        let text = "my work  api-v2";
        assert_eq!(target(text, 15, Reach::Word, false), 13); // before "v2"
        assert_eq!(target(text, 13, Reach::Word, false), 12); // before "-"
        assert_eq!(target(text, 12, Reach::Word, false), 9); // before "api"
        assert_eq!(target(text, 9, Reach::Word, false), 3); // before "work"
        assert_eq!(target(text, 0, Reach::Word, true), 2); // after "my"
        assert_eq!(target(text, 2, Reach::Word, true), 7); // after "work"
        assert_eq!(target(text, 7, Reach::Word, true), 12); // after "api"
    }

    #[test]
    fn moves_to_the_line_edges() {
        assert_eq!(target("hello", 2, Reach::Line, false), 0);
        assert_eq!(target("hello", 2, Reach::Line, true), 5);
    }

    #[test]
    fn inserts_at_the_caret() {
        let mut text = "tst".to_string();
        let caret = insert(&mut text, 1, 'e');
        assert_eq!((text.as_str(), caret), ("test", 2));
        let mut text = "прект".to_string();
        let caret = insert(&mut text, 2, 'о');
        assert_eq!((text.as_str(), caret), ("проект", 3));
    }

    #[test]
    fn erases_backward_like_backspace() {
        assert_eq!(erased("test", 4, Reach::Char, false), ("tes".into(), 3));
        assert_eq!(erased("test", 2, Reach::Char, false), ("tst".into(), 1));
        assert_eq!(erased("test", 0, Reach::Char, false), ("test".into(), 0));
        assert_eq!(erased("my work", 7, Reach::Word, false), ("my ".into(), 3));
        assert_eq!(erased("api-v2", 6, Reach::Word, false), ("api-".into(), 4));
        assert_eq!(
            erased("foo.*bar", 8, Reach::Word, false),
            ("foo.*".into(), 5)
        );
        assert_eq!(
            erased("hello world", 5, Reach::Line, false),
            (" world".into(), 0)
        );
        assert_eq!(erased("проект", 6, Reach::Char, false), ("проек".into(), 5));
    }

    #[test]
    fn erases_forward_like_delete() {
        assert_eq!(erased("test", 0, Reach::Char, true), ("est".into(), 0));
        assert_eq!(erased("test", 4, Reach::Char, true), ("test".into(), 4));
        assert_eq!(erased("my work", 2, Reach::Word, true), ("my".into(), 2));
        assert_eq!(
            erased("hello world", 5, Reach::Line, true),
            ("hello".into(), 5)
        );
    }
}
