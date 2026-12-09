//! A record's new text as the one text change of an `edit` step: the lines that differ, grown by
//! whole lines until the old text occurs exactly once, as the `edit` step requires.

use crate::propose::TextChange;

/// The change that turns `old` into `new`: the whole lines around the bytes that differ, with
/// more lines around them until the old part occurs exactly once in `old`. Both texts have LF
/// line ends, as the `edit` step reads a record.
pub(super) fn text_change(old: &str, new: &str) -> TextChange {
    if old.is_empty() {
        return TextChange {
            old: String::new(),
            new: new.to_owned(),
        };
    }
    let (prefix, suffix) = common_ends(old, new);
    let mut start = line_start(old, prefix);
    let mut end = line_end(old, old.len() - suffix);
    // Each round widens the part by a line on each side; the whole text occurs once.
    while !occurs_once(old, &old[start..end]) {
        start = line_start(old, start.saturating_sub(1));
        let next = old[end..]
            .chars()
            .next()
            .map_or(end, |c| end + c.len_utf8());
        end = line_end(old, next);
    }
    let tail = old.len() - end;
    TextChange {
        old: old[start..end].to_owned(),
        new: new[start..new.len() - tail].to_owned(),
    }
}

/// The lengths of the longest common prefix and of the longest common suffix that does not
/// overlap it, both on character boundaries.
fn common_ends(old: &str, new: &str) -> (usize, usize) {
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let room = old.len().min(new.len()) - prefix;
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - suffix) {
        suffix -= 1;
    }
    (prefix, suffix)
}

/// The start of the line that holds byte `at`.
fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |newline| newline + 1)
}

/// The end of the line that holds byte `at`, after its line end; `at` itself when it starts a
/// line or ends the text.
fn line_end(text: &str, at: usize) -> usize {
    if at == 0 || text[..at].ends_with('\n') {
        return at;
    }
    text[at..]
        .find('\n')
        .map_or(text.len(), |newline| at + newline + 1)
}

/// Whether `part` is not empty and occurs exactly once in `text`, overlapping occurrences
/// counted, as the `edit` step counts them.
fn occurs_once(text: &str, part: &str) -> bool {
    let Some(first) = part.chars().next() else {
        return false;
    };
    text.find(part)
        .is_some_and(|start| !text[start + first.len_utf8()..].contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Applies `change` to `old` as the `edit` step does.
    fn applied(old: &str, change: &TextChange) -> String {
        assert!(occurs_once(old, &change.old), "{change:?}");
        old.replacen(&change.old, &change.new, 1)
    }

    #[test]
    fn a_changed_word_takes_its_line() {
        let old = "a\nbé c\nd\n";
        let new = "a\nbé X\nd\n";
        let change = text_change(old, new);
        assert_eq!(change.old, "bé c\n");
        assert_eq!(change.new, "bé X\n");
        assert_eq!(applied(old, &change), new);
    }

    #[test]
    fn an_insertion_takes_a_neighbouring_line() {
        let old = "a\n\nb\n";
        let new = "a\n\nnew\nb\n";
        let change = text_change(old, new);
        assert_eq!(applied(old, &change), new);
        let at_end = text_change("a\nb\n", "a\nb\n\nc\n");
        assert_eq!(applied("a\nb\n", &at_end), "a\nb\n\nc\n");
    }

    #[test]
    fn repeated_lines_grow_until_unique() {
        let old = "x\n> one\n\nx\n> two\n\nx\n";
        let new = "x\n> one\n\nx\n> two\n\nx\n> three\n";
        let change = text_change(old, new);
        assert_eq!(applied(old, &change), new);
        let same = "same\nsame\nsame\n";
        let change = text_change(same, "same\nsame\nsame\nsame\n");
        assert_eq!(applied(same, &change), "same\nsame\nsame\nsame\n");
    }

    #[test]
    fn growth_steps_over_a_line_that_starts_with_a_wide_character() {
        let old = "x\né\nx\né\n";
        let new = "x\né\nX\né\n";
        let change = text_change(old, new);
        assert_eq!(applied(old, &change), new);
        let at_end = text_change("é\nx\né\nx\n", "é\nx\né\nx\ny\n");
        assert_eq!(applied("é\nx\né\nx\n", &at_end), "é\nx\né\nx\ny\n");
    }

    #[test]
    fn an_empty_text_becomes_the_whole_new_text() {
        let change = text_change("", "a\n");
        assert_eq!((change.old.as_str(), change.new.as_str()), ("", "a\n"));
    }

    #[test]
    fn a_text_without_a_final_line_end() {
        let change = text_change("a\nb", "a\nb\nc");
        assert_eq!(applied("a\nb", &change), "a\nb\nc");
    }
}
